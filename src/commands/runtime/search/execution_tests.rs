#![expect(clippy::unwrap_used)]

use clap::Parser;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{persist_saved_query, SearchSaveAction};
use crate::test_helpers::{load_config_at, setup_isolated_env, CapturedIo};
use crate::types::query::SavedQuery;
use crate::types::OutputFormat;

#[tokio::test]
async fn saved_url_query_replays_with_the_destination_hostname_mapping() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(2)
        .mount(&mock)
        .await;

    for (hostname, expected) in [("127.0.0.1", Some("test")), ("unknown.invalid", None)] {
        let action = SearchSaveAction {
            name: "replay".into(),
            source_hostname: hostname.into(),
            query: SavedQuery {
                server: Some("previous-name".into()),
                source_url: Some(format!("https://{hostname}/buglist.cgi")),
                ..SavedQuery::default()
            },
        };
        persist_saved_query(
            Some(action),
            Some(&config_path),
            OutputFormat::Json,
            &mut Vec::new(),
        )
        .unwrap();

        let saved = load_config_at(&config_path);
        assert_eq!(saved.queries["replay"].server.as_deref(), expected);
        let cli = crate::cli::Cli::try_parse_from([
            "bzr",
            "--config",
            config_path.to_str().unwrap(),
            "query",
            "run",
            "replay",
        ])
        .unwrap();
        let mut io = CapturedIo::new();
        crate::test_helpers::dispatch(&cli, OutputFormat::Json, &mut io.writers())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn saved_query_confirmation_policy() {
    let (_mock, tmp, config_path) = setup_isolated_env().await;
    for format in [
        OutputFormat::Table,
        OutputFormat::Json,
        OutputFormat::Ndjson,
    ] {
        for verb in ["Saved", "Updated"] {
            let name = format!("policy-{format:?}");
            let save = SearchSaveAction {
                name: name.clone(),
                source_hostname: "127.0.0.1".into(),
                query: SavedQuery::default(),
            };
            let mut out = Vec::new();
            persist_saved_query(Some(save), Some(&config_path), format, &mut out).unwrap();
            if format == OutputFormat::Table {
                assert_eq!(
                    String::from_utf8(out).unwrap(),
                    format!("{verb} query '{name}'\n")
                );
            } else {
                assert!(out.is_empty());
            }
            assert!(load_config_at(&config_path).queries.contains_key(&name));
        }
        let mut out = Vec::new();
        persist_saved_query(None, Some(&config_path), format, &mut out).unwrap();
        assert!(out.is_empty());
        let bad_path = tmp.path().join("directory");
        std::fs::create_dir_all(&bad_path).unwrap();
        let save = SearchSaveAction {
            name: "failed".into(),
            source_hostname: "127.0.0.1".into(),
            query: SavedQuery::default(),
        };
        assert!(persist_saved_query(Some(save), Some(&bad_path), format, &mut out).is_err());
        assert!(out.is_empty());
    }
}

#[tokio::test]
async fn failed_save_has_no_done_after_successful_paginated_fetch() {
    use super::{execute, FieldPreflight, SearchColumns, SearchExecutionPlan};
    use crate::commands::runtime::invocation::CommandContext;
    use crate::types::{ProgressFormat, SearchParams};
    use wiremock::matchers::query_param;
    let (mock, tmp, _config_path) = setup_isolated_env().await;
    let bad_path = tmp.path().join("directory");
    std::fs::create_dir(&bad_path).unwrap();
    for (offset, bugs) in [
        ("0", serde_json::json!([{"id":1}])),
        ("1", serde_json::json!([])),
    ] {
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("offset", offset))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs":bugs})),
            )
            .mount(&mock)
            .await;
    }
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let params = SearchParams {
        limit: Some(1),
        ..Default::default()
    };
    let columns = SearchColumns::from_params(&params);
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(bad_path))
        .with_progress(Some(ProgressFormat::Ndjson));
    let plan = SearchExecutionPlan {
        client: &client,
        params,
        columns,
        count: false,
        paginate: true,
        field_preflight: FieldPreflight::AlreadyDone,
        save: Some(SearchSaveAction {
            name: "failed".into(),
            source_hostname: "127.0.0.1".into(),
            query: SavedQuery::default(),
        }),
    };
    let mut io = CapturedIo::new();
    assert!(execute(plan, &ctx, OutputFormat::Json, &mut io.writers())
        .await
        .is_err());
    let value: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
    assert_eq!(value["data"][0]["id"], 1);
    let events: Vec<serde_json::Value> = io
        .err_str()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|event| event["event"] == "page"));
}

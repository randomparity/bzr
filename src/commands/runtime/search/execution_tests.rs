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

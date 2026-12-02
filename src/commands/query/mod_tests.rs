use crate::cli::SortArgs;
use crate::types::SortDirection;

#[test]
fn explicit_sort_order_is_none_without_sort() {
    let args = SortArgs::default();
    assert_eq!(super::explicit_sort_order(&args), None);
}

#[test]
fn explicit_sort_order_builds_clause_with_tiebreaker() {
    let args = SortArgs {
        sort: Some("priority".into()),
        order: SortDirection::Asc,
    };
    assert_eq!(
        super::explicit_sort_order(&args).as_deref(),
        Some("priority ASC, bug_id")
    );
}

#[test]
fn explicit_sort_order_honors_direction() {
    let args = SortArgs {
        sort: Some("last_change_time".into()),
        order: SortDirection::Desc,
    };
    assert_eq!(
        super::explicit_sort_order(&args).as_deref(),
        Some("last_change_time DESC, bug_id")
    );
}

#[test]
fn explicit_sort_order_omits_redundant_bug_id_tiebreaker() {
    let args = SortArgs {
        sort: Some("bug_id".into()),
        order: SortDirection::Asc,
    };
    assert_eq!(
        super::explicit_sort_order(&args).as_deref(),
        Some("bug_id ASC")
    );
}

/// This exercises the shared mapper inside a transaction. Replay below and the separate
/// config lock tests leave the combined real CLI writer/rename interleaving unverified.
#[test]
#[expect(clippy::unwrap_used)]
fn url_import_persists_the_server_name_visible_inside_the_transaction() {
    use crate::test_helpers::{load_config_at, setup_empty_isolated_env, write_config_to};

    let (tmp, _) = setup_empty_isolated_env();
    let path = write_config_to(&tmp, "[servers.previous]\nurl = 'https://bugs.example'\n");
    super::Config::update_locked_at(Some(&path), |config| {
        let server = config.servers.remove("previous").unwrap();
        config.servers.insert("renamed".into(), server);
        let query = super::saved_query_from_url(
            "https://bugs.example/buglist.cgi?product=Tools",
            super::UrlQueryOverrides {
                limit: None,
                fields: None,
                exclude_fields: None,
                creation_time: None,
                last_change_time: None,
                sort_args: &SortArgs::default(),
            },
            config,
        )?;
        config.queries.insert("import".into(), query);
        Ok(())
    })
    .unwrap();

    let saved = load_config_at(&path);
    assert_eq!(saved.queries["import"].server.as_deref(), Some("renamed"));
}

#[tokio::test]
#[expect(clippy::unwrap_used)]
async fn standalone_url_imports_replay_with_current_server_names() {
    use crate::test_helpers::{load_config_at, setup_isolated_env, CapturedIo};
    use crate::types::OutputFormat;
    use clap::Parser;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, ResponseTemplate};

    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let mut previous = "test";
    let mut saved_names = Vec::new();
    for (writer, current) in [("save", "first"), ("update", "second")] {
        super::Config::update_locked_at(Some(&config_path), |config| {
            let server = config.servers.remove(previous).unwrap();
            config.servers.insert(current.into(), server);
            config.default_server = Some(current.into());
            Ok(())
        })
        .unwrap();
        previous = current;

        let url = format!("{}/buglist.cgi?product={current}", mock.uri());
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("product", current))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
            .expect(1)
            .mount(&mock)
            .await;
        let config = config_path.to_str().unwrap();
        for args in [
            vec![
                "bzr",
                "--config",
                config,
                "query",
                writer,
                "import",
                "--from-url",
                &url,
            ],
            vec!["bzr", "--config", config, "query", "run", "import"],
        ] {
            let cli = crate::cli::Cli::try_parse_from(args).unwrap();
            let mut io = CapturedIo::new();
            crate::dispatch(&cli, OutputFormat::Json, &mut io.writers())
                .await
                .unwrap();
        }
        let saved = load_config_at(&config_path);
        saved_names.push(saved.queries["import"].server.clone());
    }
    assert_eq!(saved_names, [Some("first".into()), Some("second".into())]);
}

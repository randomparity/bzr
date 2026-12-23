#![expect(clippy::unwrap_used, clippy::expect_used)]

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::BugAction;
use crate::test_helpers::{load_config_at, setup_isolated_env};
use crate::types::OutputFormat;

#[tokio::test]
async fn qa_contact_projection_from_url_search_requests_and_renders_contact() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("include_fields", "id,qa_contact"))
        .and(query_param("product", "TestProduct"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "qa_contact": "qa@example.com"}]
        })))
        .expect(3)
        .mount(&mock)
        .await;
    let mut action = from_url_action(
        format!("{}/buglist.cgi?product=TestProduct", mock.uri()),
        None,
    );
    if let BugAction::Search(args) = &mut action {
        args.field_args.fields = Some("qa_contact".into());
    }
    for format in [
        OutputFormat::Table,
        OutputFormat::Json,
        OutputFormat::Ndjson,
    ] {
        let mut io = crate::test_helpers::CapturedIo::new();
        let result = crate::commands::bug::execute(
            &action,
            &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
                .with_config_path_override(Some(config_path.clone())),
            &mut io.writers(),
        )
        .await;
        assert!(result.is_ok(), "QA-contact search failed: {result:?}");
        assert!(io.err_str().is_empty());
        match format {
            OutputFormat::Table => {
                assert!(io.out_str().contains("QA_CONTACT"));
                assert!(io.out_str().contains("qa"));
            }
            OutputFormat::Json => assert_eq!(
                crate::test_helpers::json_envelope_data(io.out_str()),
                serde_json::json!([{"qa_contact": "qa@example.com"}])
            ),
            OutputFormat::Ndjson => assert_eq!(
                serde_json::from_str::<serde_json::Value>(io.out_str()).unwrap(),
                serde_json::json!({"qa_contact": "qa@example.com"})
            ),
        }
    }
}

fn from_url_action(url: String, save_as: Option<String>) -> BugAction {
    BugAction::Search(crate::cli::SearchArgs {
        page_args: crate::cli::PageArgs::default(),
        query: None,
        from_url: Some(url),
        save_as,
        saved_search: None,
        sharer: None,
        limit: None,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
        sort_args: crate::cli::SortArgs::default(),
        count: false,
    })
}

#[tokio::test]
async fn handle_search_from_url_executes() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "TestProduct"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Test bug", "status": "NEW",
                      "product": "TestProduct", "component": "General"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let server_url = mock.uri();
    let url = format!("{server_url}/buglist.cgi?product=TestProduct&limit=10");
    let action = from_url_action(url, None);

    let mut __io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;

    let output = __io.out_str().to_string();
    assert!(result.is_ok(), "from-url search failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["id"], 1);
}

#[tokio::test]
async fn from_url_inline_mismatch_warns_routes_inline_and_saves_configured_server() {
    let configured_mock = wiremock::MockServer::start().await;
    let inline_mock = wiremock::MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // This localhost URL is only compared/imported, never connected to: requests use the
    // numeric inline mock below. Connecting here would race DNS with environment mutation.
    let configured_url = configured_mock.uri().replace("127.0.0.1", "localhost");
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        &format!(
            r#"
default_server = "configured"

[servers.configured]
url = "{configured_url}"
api_key = "test-key"
auth_method = "header"
api_mode = "rest"
"#
        ),
    );

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&inline_mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Inline result", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&inline_mock)
        .await;

    let inline = crate::commands::runtime::invocation::InlineServer {
        url: inline_mock.uri(),
        api_key_env: None,
        email: None,
        tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
    };
    let imported_url = format!("{configured_url}/buglist.cgi?bug_id=1");
    let action = from_url_action(imported_url, Some("inline-precedence".into()));
    let ctx =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone()))
            .with_inline_server(Some(inline));
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    let mut io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::bug::execute(&action, &ctx, &mut io.writers()).await;

    assert!(result.is_ok(), "inline search failed: {result:?}");
    assert!(
        configured_mock
            .received_requests()
            .await
            .unwrap()
            .is_empty(),
        "configured server must not receive the inline request"
    );
    let saved = crate::config::Config::load_at(Some(&config_path)).unwrap();
    assert_eq!(
        saved.queries["inline-precedence"].server.as_deref(),
        Some("configured")
    );
    let log = capture.output();
    assert!(log.contains("localhost"), "warning: {log}");
    assert!(log.contains("127.0.0.1"), "warning: {log}");
    assert!(log.contains("using inline server"), "warning: {log}");
}

#[tokio::test]
async fn from_url_matching_inline_server_works_without_config() {
    let inline_mock = wiremock::MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = tmp.path().join("missing-config.toml");

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&inline_mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Inline result", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&inline_mock)
        .await;

    let inline = crate::commands::runtime::invocation::InlineServer {
        url: inline_mock.uri(),
        api_key_env: None,
        email: None,
        tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
    };
    let action = from_url_action(format!("{}/buglist.cgi?bug_id=1", inline_mock.uri()), None);
    let ctx =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone()))
            .with_inline_server(Some(inline));
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    let mut io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::bug::execute(&action, &ctx, &mut io.writers()).await;

    assert!(result.is_ok(), "inline search failed: {result:?}");
    assert!(
        !config_path.exists(),
        "inline search must not create config"
    );
    assert!(capture.output().is_empty(), "warning: {}", capture.output());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed[0]["id"], 1);
}

#[tokio::test]
async fn handle_search_from_url_with_custom_fields_emits_custom_field() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "TestProduct"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Test bug", "cf_release": "9.6"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let server_url = mock.uri();
    let url = format!("{server_url}/buglist.cgi?product=TestProduct");
    let mut action = from_url_action(url, None);
    let BugAction::Search(crate::cli::SearchArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("id,cf_release".into());

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;

    assert!(result.is_ok(), "from-url custom search failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[0]["cf_release"], "9.6");
    assert!(parsed[0].get("summary").is_none());
}

#[tokio::test]
async fn handle_search_from_url_fields_drive_output_projection() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "TestProduct"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Hidden by fields", "cf_release": "9.6"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let server_url = mock.uri();
    let url = format!("{server_url}/buglist.cgi?product=TestProduct&include_fields=id,cf_release");
    let action = from_url_action(url, None);

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "from-url fields search failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[0]["cf_release"], "9.6");
    assert!(parsed[0].get("summary").is_none());
}

#[tokio::test]
async fn handle_search_from_url_does_not_infer_custom_fields_from_columnlist() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let default_fields = concat!(
        "id,summary,status,resolution,dupe_of,product,component,version,",
        "assigned_to,qa_contact,priority,severity,creation_time,last_change_time,creator,",
        "url,whiteboard,keywords,alias,see_also,blocks,depends_on,cc,op_sys,platform,deadline,",
        "target_milestone,flags"
    );

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "TestProduct"))
        .and(query_param("include_fields", default_fields))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Test bug", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let server_url = mock.uri();
    let url = format!(
        "{server_url}/buglist.cgi?product=TestProduct&columnlist=bug_id,short_desc,cf_release"
    );
    let action = from_url_action(url, None);

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;

    assert!(
        result.is_ok(),
        "from-url columnlist search failed: {result:?}"
    );
}

#[tokio::test]
async fn handle_search_from_url_preserves_url_limit_when_cli_unset() {
    // URL specifies limit=10 and CLI passes nothing — the URL limit
    // must reach the server unchanged, not be overwritten by the
    // 50-default.
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "TestProduct"))
        .and(query_param("limit", "11"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let url = format!("{}/buglist.cgi?product=TestProduct&limit=10", mock.uri());
    let action = from_url_action(url, None);

    let mut __io2 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io2.writers(),
    )
    .await;

    let _ = __io2.out_str().to_string();
    assert!(
        result.is_ok(),
        "from-url with explicit limit failed: {result:?}"
    );
}

#[tokio::test]
async fn handle_search_quicksearch_passes_limit_and_field_filters() {
    // Non-from-url path: limit / fields / exclude_fields from the
    // CLI must reach the server.
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("quicksearch", "crash"))
        .and(query_param("limit", "6"))
        .and(query_param("include_fields", "id,summary"))
        .and(query_param("exclude_fields", "comments"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let action = BugAction::Search(crate::cli::SearchArgs {
        page_args: crate::cli::PageArgs::default(),
        query: Some("crash".into()),
        from_url: None,
        save_as: None,
        saved_search: None,
        sharer: None,
        limit: Some(5),
        field_args: crate::cli::FieldArgs {
            fields: Some("id,summary".into()),
            exclude_fields: Some("comments".into()),
        },
        sort_args: crate::cli::SortArgs::default(),
        count: false,
    });
    let mut __io3 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io3.writers(),
    )
    .await;
    let _ = __io3.out_str().to_string();
    assert!(
        result.is_ok(),
        "quicksearch with filters failed: {result:?}"
    );
}

#[tokio::test]
async fn handle_search_from_url_passes_raw_params() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    // Wiremock matcher verifying raw params appear in the request
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "TestProduct"))
        .and(query_param("f1", "qa_contact"))
        .and(query_param("o1", "changedfrom"))
        .and(query_param("v1", "user@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let server_url = mock.uri();
    let url = format!(
        "{server_url}/buglist.cgi?product=TestProduct&f1=qa_contact&o1=changedfrom&v1=user%40example.com"
    );
    let action = from_url_action(url, None);

    let mut __io4 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io4.writers(),
    )
    .await;

    let _ = __io4.out_str().to_string();
    assert!(
        result.is_ok(),
        "from-url with raw params failed: {result:?}"
    );
}

#[tokio::test]
async fn handle_search_from_url_saves_query() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let server_url = mock.uri();
    let url = format!("{server_url}/buglist.cgi?product=TestProduct&known_name=my-query");
    let action = from_url_action(url, Some("my-query".into()));

    let mut __io5 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io5.writers(),
    )
    .await;

    let _output = __io5.out_str().to_string();
    assert!(result.is_ok(), "from-url save failed: {result:?}");

    let config = load_config_at(&config_path);
    let saved = config.queries.get("my-query").unwrap();
    assert_eq!(saved.kind(), crate::types::QueryKind::Url);
    assert_eq!(saved.product, vec!["TestProduct"]);
    assert!(saved.source_url.is_some());
}

#[tokio::test]
async fn handle_search_from_url_auto_names_from_known_name() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let server_url = mock.uri();
    let url =
        format!("{server_url}/buglist.cgi?product=TestProduct&known_name=my%20saved%20search");
    let action = from_url_action(url, Some(String::new()));
    let mut __io6 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io6.writers(),
    )
    .await;
    let _output = __io6.out_str().to_string();
    assert!(
        result.is_ok(),
        "auto-name from known_name failed: {result:?}"
    );

    let config = load_config_at(&config_path);
    assert!(
        config.queries.contains_key("my saved search"),
        "query should be saved as 'my saved search'"
    );
}

#[tokio::test]
async fn handle_search_save_as_no_name_no_known_name_errors() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = from_url_action(
        "https://bugzilla.example.com/buglist.cgi?product=Firefox".into(),
        Some(String::new()),
    );
    let mut __io7 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io7.writers(),
    )
    .await;
    let _output = __io7.out_str().to_string();
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("no name provided for --save-as"),
        "unexpected error: {err}"
    );
}

#[tokio::test]
async fn bug_search_quicksearch_sends_default_order() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("order", "bug_id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "bugs": [] })))
        .expect(1)
        .mount(&mock)
        .await;

    let action = BugAction::Search(crate::cli::SearchArgs {
        page_args: crate::cli::PageArgs::default(),
        query: Some("crash".to_string()),
        from_url: None,
        save_as: None,
        saved_search: None,
        sharer: None,
        limit: None,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
        sort_args: crate::cli::SortArgs::default(),
        count: false,
    });
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "quicksearch should succeed: {result:?}");
}

#[tokio::test]
async fn bug_search_from_url_sort_overrides_url_order() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("order", "priority DESC, bug_id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "bugs": [] })))
        .expect(1)
        .mount(&mock)
        .await;

    let url = format!("{}/buglist.cgi?product=TestProduct", mock.uri());
    let mut action = from_url_action(url, None);
    if let BugAction::Search(crate::cli::SearchArgs { sort_args, .. }) = &mut action {
        sort_args.sort = Some("priority".to_string());
        sort_args.order = crate::types::SortDirection::Desc;
    }
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "from-url with --sort should succeed: {result:?}"
    );
}

#[tokio::test]
async fn handle_search_count_emits_count_object() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // Quicksearch + --count: requests id-only fields and limit=0, reports count.
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("quicksearch", "crash"))
        .and(query_param("include_fields", "id"))
        .and(query_param("limit", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1}, {"id": 2}, {"id": 3}, {"id": 4}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let action = BugAction::Search(crate::cli::SearchArgs {
        page_args: crate::cli::PageArgs::default(),
        query: Some("crash".to_string()),
        from_url: None,
        save_as: None,
        saved_search: None,
        sharer: None,
        limit: None,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
        sort_args: crate::cli::SortArgs::default(),
        count: true,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok(), "search --count failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["count"], 4);
}

#[tokio::test]
async fn from_url_offset_in_url_is_overridden_by_cli_offset_not_duplicated() {
    // A URL carrying its own offset=10 plus an explicit --offset 5 must send a
    // single offset=5 (CLI wins), never two conflicting offset params.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let url = format!("{}/buglist.cgi?product=P&offset=10", mock.uri());
    let mut action = from_url_action(url, None);
    if let BugAction::Search(crate::cli::SearchArgs {
        page_args, limit, ..
    }) = &mut action
    {
        *limit = Some(20);
        *page_args = crate::cli::PageArgs {
            offset: Some(5),
            paginate: false,
        };
    }

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok(), "{result:?}");

    let requests = mock.received_requests().await.unwrap();
    let req = requests
        .iter()
        .find(|r| r.url.path() == "/rest/bug")
        .expect("a GET to /rest/bug");
    let offsets: Vec<String> = req
        .url
        .query_pairs()
        .filter(|(k, _)| k == "offset")
        .map(|(_, v)| v.into_owned())
        .collect();
    assert_eq!(offsets.len(), 1, "exactly one offset param: {offsets:?}");
    assert_eq!(offsets[0], "5", "the CLI offset wins over the URL's");
}

// ---- delete field limit from Overrides in build_params_from_url ----
// Kill the `delete field limit` mutant at search.rs:66.
// When the URL has no limit and CLI passes --limit N, the outgoing request
// must carry limit=N+1 (the fetch_page probe: limit+1 to detect truncation).
// With the mutant, the limit field is missing from Overrides → apply_overrides
// ignores it → the default (50) is used from URL-to-params conversion, so
// the server sees limit=51 rather than the CLI-specified 3+1=4.
#[tokio::test]
async fn build_params_from_url_cli_limit_overrides_default() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    // URL has no limit; CLI passes --limit 3 → probe sends limit=4 (3+1)
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "Firefox"))
        .and(query_param("limit", "4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let url = format!("{}/buglist.cgi?product=Firefox", mock.uri());
    let mut action = from_url_action(url, None);
    if let BugAction::Search(crate::cli::SearchArgs { limit, .. }) = &mut action {
        *limit = Some(3);
    }

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "from-url cli limit override failed: {result:?}"
    );
}

// ---- delete field exclude_fields from Overrides in build_params_from_url ----
// Kill the `delete field exclude_fields` mutant at search.rs:68.
// When --exclude-fields is passed with --from-url, the param must reach the
// server. A dropped field → absent `exclude_fields` in Overrides →
// apply_overrides skips it → the outgoing request has no exclude_fields param
// → the wiremock matcher doesn't match → test fails.
#[tokio::test]
async fn build_params_from_url_exclude_fields_reaches_server() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "Firefox"))
        .and(query_param("exclude_fields", "comments"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let url = format!("{}/buglist.cgi?product=Firefox", mock.uri());
    let mut action = from_url_action(url, None);
    if let BugAction::Search(crate::cli::SearchArgs { field_args, .. }) = &mut action {
        field_args.exclude_fields = Some("comments".into());
    }

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok(), "from-url exclude_fields failed: {result:?}");
}

#[tokio::test]
async fn paginate_with_progress_streams_page_and_done_on_stderr() {
    // The search execution path (shared by `bug search` and `query run`) must
    // thread the context's --progress format into the pagination loop: a page
    // event per request and a terminal done on stderr, while stdout stays a
    // clean JSON document. Guards execution.rs's `ctx.progress()` wiring, which
    // functional tier 138a exercises only via `bug list` (a different caller).
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // Page size 2; a short page is followed by the empty terminal request.
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 7, "summary": "s", "status": "NEW",
                      "product": "P", "component": "General"}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("offset", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let url = format!("{}/buglist.cgi?product=P", mock.uri());
    let mut action = from_url_action(url, None);
    if let BugAction::Search(crate::cli::SearchArgs {
        page_args, limit, ..
    }) = &mut action
    {
        *limit = Some(2);
        *page_args = crate::cli::PageArgs {
            offset: None,
            paginate: true,
        };
    }

    let mut io = crate::test_helpers::CapturedIo::new();
    let ctx =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_progress(Some(crate::types::ProgressFormat::Ndjson))
            .with_config_path_override(Some(config_path));
    let result = crate::commands::bug::execute(&action, &ctx, &mut io.writers()).await;
    assert!(result.is_ok(), "{result:?}");

    let err = io.err_str().to_string();
    assert!(
        err.contains(r#"{"event":"page","n":1,"fetched":1}"#),
        "missing page event on stderr: {err:?}"
    );
    assert!(
        err.contains(r#"{"event":"done","fetched":1}"#),
        "missing terminal done event on stderr: {err:?}"
    );

    // stdout stays a clean, parseable JSON document — progress must not leak.
    let out = io.out_str().to_string();
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&out);
    assert_eq!(parsed[0]["id"], 7);
    assert!(
        !out.contains("\"event\""),
        "progress events must not leak to stdout: {out:?}"
    );
}

#[tokio::test]
async fn from_url_offset_with_paginate_sends_single_offset_per_page() {
    // `--from-url …&offset=10 --paginate` must not leave the URL's offset in
    // raw_params: every page request carries exactly one (loop-managed) offset.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // Page size 2: a short first page is followed by an empty request.
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("offset", "10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("offset", "11"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let url = format!("{}/buglist.cgi?product=P&offset=10", mock.uri());
    let mut action = from_url_action(url, None);
    if let BugAction::Search(crate::cli::SearchArgs {
        page_args, limit, ..
    }) = &mut action
    {
        *limit = Some(2);
        *page_args = crate::cli::PageArgs {
            offset: None,
            paginate: true,
        };
    }

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok(), "{result:?}");

    let envelope: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
    assert_eq!(
        envelope["meta"],
        serde_json::json!({"truncated":false,"limit":2,"offset":10})
    );

    let requests = mock.received_requests().await.unwrap();
    for req in requests.iter().filter(|r| r.url.path() == "/rest/bug") {
        let n = req.url.query_pairs().filter(|(k, _)| k == "offset").count();
        assert_eq!(n, 1, "each paginate request must send exactly one offset");
    }
}

/// Build a `bug search --saved-search` action, with an optional sharer.
fn saved_search_action(name: &str, sharer: Option<u64>) -> BugAction {
    BugAction::Search(crate::cli::SearchArgs {
        page_args: crate::cli::PageArgs::default(),
        query: None,
        from_url: None,
        save_as: None,
        saved_search: Some(name.to_string()),
        sharer,
        limit: None,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
        sort_args: crate::cli::SortArgs::default(),
        count: false,
    })
}

async fn mount_extensions(mock: &wiremock::MockServer, names: &[&str]) {
    let map: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .map(|n| ((*n).to_string(), serde_json::json!({ "version": "0.1" })))
        .collect();
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "extensions": map
        })))
        .mount(mock)
        .await;
}

async fn run_action(action: &BugAction, config_path: &std::path::Path) -> crate::error::Result<()> {
    let mut io = crate::test_helpers::CapturedIo::new();
    crate::commands::bug::execute(
        action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.to_path_buf())),
        &mut io.writers(),
    )
    .await
}

#[tokio::test]
async fn handle_search_saved_search_passes_saved_search_and_sharer() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_extensions(&mock, &["RedHat"]).await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("savedsearch", "team list"))
        .and(query_param("sharer_id", "112233"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let result = run_action(
        &saved_search_action("team list", Some(112_233)),
        &config_path,
    )
    .await;
    assert!(result.is_ok(), "{result:?}");
}

/// The refusal must precede dispatch: `.expect(0)` on `/rest/bug` is what
/// proves bzr never asked the server to run the search.
#[tokio::test]
async fn handle_search_saved_search_refuses_without_the_extension() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_extensions(&mock, &["Voting"]).await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(0)
        .mount(&mock)
        .await;

    let err = run_action(&saved_search_action("team list", None), &config_path)
        .await
        .expect_err("a server without the extension must be refused");
    assert_eq!(err.exit_code(), 15);
    assert!(err.to_string().contains("team list"), "{err}");
}

#[tokio::test]
async fn handle_search_without_a_query_source_names_all_three() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;
    let action = BugAction::Search(crate::cli::SearchArgs {
        page_args: crate::cli::PageArgs::default(),
        query: None,
        from_url: None,
        save_as: None,
        saved_search: None,
        sharer: None,
        limit: None,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
        sort_args: crate::cli::SortArgs::default(),
        count: false,
    });

    let err = run_action(&action, &config_path)
        .await
        .expect_err("no query source must fail input validation");
    let message = err.to_string();
    assert!(message.contains("--saved-search"), "{message}");
    assert!(message.contains("--from-url"), "{message}");
}

/// An empty name would pass the query-source guard and the capability gate,
/// then reach the server as `savedsearch=`, which Bugzilla discards — an
/// unfiltered search reported as a saved one. Rejected at the input boundary,
/// before any request: the `.expect(0)` mounts are what prove that.
#[tokio::test]
async fn handle_search_rejects_an_empty_saved_search_name() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "extensions": {"RedHat": {"version": "0.3"}}
        })))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(0)
        .mount(&mock)
        .await;

    for name in ["", "   "] {
        let err = run_action(&saved_search_action(name, None), &config_path)
            .await
            .expect_err("an empty saved-search name must be rejected");
        assert_eq!(err.exit_code(), 7, "name {name:?}");
        assert!(err.to_string().contains("non-empty"), "{err}");
    }
}

#[tokio::test]
async fn saved_search_machine_output() {
    for empty in [false, true] {
        let (mock, _tmp, config_path) = setup_isolated_env().await;
        let expected = usize::from(!empty);
        let mut bugs = vec![serde_json::json!({
            "id": 42, "summary": "Saved result", "status": "NEW"
        })];
        bugs.truncate(expected);
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": bugs})),
            )
            .expect(4)
            .mount(&mock)
            .await;
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            for count in [false, true] {
                let name = format!("machine-{format:?}-{count}-{empty}");
                let url = format!("{}/buglist.cgi?product=TestProduct", mock.uri());
                let mut action = from_url_action(url.clone(), Some(name.clone()));
                if let BugAction::Search(args) = &mut action {
                    args.count = count;
                }
                let mut io = crate::test_helpers::CapturedIo::new();
                let ctx =
                    crate::commands::runtime::invocation::CommandContext::new(None, format, None)
                        .with_config_path_override(Some(config_path.clone()));
                crate::commands::bug::execute(&action, &ctx, &mut io.writers())
                    .await
                    .unwrap();
                assert!(io.err_str().is_empty(), "{}", io.err_str());
                let records: Vec<serde_json::Value> = if format == OutputFormat::Json {
                    let document: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
                    assert_eq!(document["schema_version"], crate::output::SCHEMA_VERSION);
                    if count {
                        vec![document["data"].clone()]
                    } else {
                        document["data"].as_array().unwrap().clone()
                    }
                } else {
                    io.out_str()
                        .lines()
                        .map(|line| serde_json::from_str(line).unwrap())
                        .collect()
                };
                if count {
                    assert_eq!(records, vec![serde_json::json!({"count": expected})]);
                } else {
                    assert_eq!(records.len(), expected);
                    assert!(
                        records.iter().all(|record| record["id"] == 42),
                        "{records:?}"
                    );
                }
                let saved = load_config_at(&config_path);
                assert_eq!(
                    saved.queries[&name].source_url.as_deref(),
                    Some(url.as_str())
                );
            }
        }
    }
}

#[test]
fn environment_server_search_warning_preserves_hostname_rules() {
    use crate::commands::runtime::invocation::{CommandContext, InlineServer};
    for (url, warning) in [
        ("http://imported.example.test:9443", false),
        ("https://different.example.test", true),
    ] {
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
        let ctx = CommandContext::new(None, OutputFormat::Json, None).with_inline_server(Some(
            InlineServer {
                url: url.into(),
                api_key_env: None,
                email: None,
                tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
            },
        ));
        super::warn_search_destination("imported.example.test", url, "(inline)", &ctx).unwrap();
        assert_eq!(capture.output().contains("using inline server"), warning);
        assert!(!capture.output().contains("using default server"));
    }
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    let ctx = CommandContext::new(None, OutputFormat::Json, None);
    super::warn_search_destination(
        "unmatched.example.test",
        "https://work.example.test",
        "work",
        &ctx,
    )
    .unwrap();
    assert!(capture.output().contains("unmatched.example.test"));
    assert!(capture.output().contains("using default server"));
}

#[test]
fn search_warning_uses_resolved_target_after_profile_snapshot_changes() {
    use crate::commands::runtime::invocation::CommandContext;
    let config: crate::config::Config =
        toml::from_str("[servers.test]\nurl='https://original.example.test'\n").unwrap();
    for (hostname, warning) in [
        ("original.example.test", true),
        ("resolved.example.test", false),
    ] {
        let url = format!("https://{hostname}/buglist.cgi?product=A");
        let parsed =
            crate::commands::runtime::input::url_parser::parse_bugzilla_search_url(&url, &config)
                .unwrap();
        let ctx = CommandContext::new(Some("test"), OutputFormat::Json, None);
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
        super::warn_search_destination(
            &parsed.hostname,
            "https://resolved.example.test",
            "test",
            &ctx,
        )
        .unwrap();
        let output = capture.output();
        assert_eq!(
            output.contains("using selected server"),
            warning,
            "{output}"
        );
        assert_eq!(
            output.contains("selected server 'test'"),
            warning,
            "{output}"
        );
        assert!(!output.contains("using default server"), "{output}");
    }
}

#[tokio::test]
async fn from_url_mismatch_warning_survives_failed_connection_setup() {
    use crate::commands::runtime::invocation::{CommandContext, InlineServer, InlineTlsOptions};
    let mock = wiremock::MockServer::start().await;
    let root = tempfile::TempDir::new().unwrap();
    let ca_path = root.path().join("invalid-ca.pem");
    std::fs::create_dir(&ca_path).unwrap();
    let ca_value = toml::Value::String(ca_path.to_str().unwrap().to_owned());
    let config = crate::test_helpers::write_config_to(
        &root,
        &format!(
            "default_server='work'\n[servers.work]\nurl='{}'\ntls_ca_cert={ca_value}\n",
            mock.uri()
        ),
    );
    let ctx =
        CommandContext::new(None, OutputFormat::Json, None).with_config_path_override(Some(config));
    for (ctx, warning) in [
        (
            ctx.clone().with_inline_server(Some(InlineServer {
                url: mock.uri(),
                api_key_env: None,
                email: None,
                tls: InlineTlsOptions {
                    ca_cert_path: Some(ca_path),
                    ..InlineTlsOptions::default()
                },
            })),
            "using inline server",
        ),
        (ctx.clone(), "using default server"),
        (ctx.with_server(Some("work")), "selected server 'work'"),
        (
            ctx.with_environment_server(Some("work".into())),
            "selected server 'work'",
        ),
    ] {
        let action = from_url_action(
            "https://source.example.test/buglist.cgi?product=A".into(),
            None,
        );
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
        let mut io = crate::test_helpers::CapturedIo::new();
        let error = crate::commands::bug::execute(&action, &ctx, &mut io.writers())
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("failed to read CA certificate file"),
            "{error}"
        );
        let output = capture.output();
        assert!(output.contains("source.example.test"), "{output}");
        assert!(output.contains(warning), "{output}");
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn search_metadata_uses_imported_offset_and_cli_override() {
    for override_offset in [None, Some(5), Some(0)] {
        let (mock, _tmp, config_path) = setup_isolated_env().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"bugs":[{"id":1},{"id":2},{"id":3}]})),
            )
            .mount(&mock)
            .await;
        let mut action = from_url_action(
            format!("{}/buglist.cgi?product=P&offset=10&limit=2", mock.uri()),
            None,
        );
        if let BugAction::Search(args) = &mut action {
            args.page_args.offset = override_offset;
        }
        let mut io = crate::test_helpers::CapturedIo::new();
        crate::commands::bug::execute(
            &action,
            &crate::commands::runtime::invocation::CommandContext::new(
                None,
                OutputFormat::Json,
                None,
            )
            .with_config_path_override(Some(config_path)),
            &mut io.writers(),
        )
        .await
        .unwrap();
        let result: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
        assert_eq!(
            result["meta"],
            serde_json::json!({"truncated":true,"limit":2,"offset":override_offset.unwrap_or(10),"next_offset":override_offset.unwrap_or(10)+2})
        );
        assert!(io
            .err_str()
            .contains("remove --offset and any saved or URL offset"));
        if override_offset == Some(0) {
            assert!(io.err_str().contains("Showing first 2 result(s)"));
            assert!(io.err_str().contains("--offset 2 for the next page"));
        }
    }
}

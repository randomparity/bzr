#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::BugAction;
use crate::test_helpers::{setup_isolated_env, HasBooleanChartTriples};
use crate::types::OutputFormat;

fn empty_list_action() -> BugAction {
    BugAction::List(crate::cli::ListArgs {
        limit: 50,
        ..Default::default()
    })
}

#[tokio::test]
async fn bug_list_returns_bugs() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 1,
                "summary": "Test bug",
                "status": "NEW",
                "resolution": "",
                "assigned_to": "nobody@test.com",
                "priority": "P1",
                "severity": "normal",
                "product": "TestProduct",
                "component": "General",
                "creation_time": "2025-01-01T00:00:00Z",
                "last_change_time": "2025-01-01T00:00:00Z"
            }]
        })))
        .mount(&mock)
        .await;

    let action = empty_list_action();
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    let output = __io.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[0]["summary"], "Test bug");
    assert_eq!(parsed[0]["status"], "NEW");
    assert_eq!(parsed[0]["product"], "TestProduct");
}

#[tokio::test]
async fn bug_list_passes_every_field_through_to_search_params() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    // Every CLI field on `bug list` must round-trip into the search
    // query string.
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "Firefox"))
        .and(query_param("component", "General"))
        .and(query_param("status", "NEW"))
        .and(query_param("assigned_to", "dev@test.com"))
        .and(query_param("creator", "reporter@test.com"))
        .and(query_param("priority", "P1"))
        .and(query_param("severity", "major"))
        .and(query_param("id", "42"))
        .and(query_param("alias", "my-alias"))
        .and(query_param("summary", "kernel panic"))
        .and(query_param("limit", "6"))
        .and(query_param("include_fields", "id,summary"))
        .and(query_param("exclude_fields", "comments"))
        .and(query_param("creation_time", "2026-04-01T00:00:00Z"))
        .and(query_param("last_change_time", "2026-04-15T00:00:00Z"))
        .and(query_param("whiteboard", "needs-review"))
        .and(query_param("target_milestone", "5.0"))
        .and(query_param("version", "9.4"))
        .and(query_param("op_sys", "Linux"))
        .and(query_param("platform", "x86_64"))
        .and(query_param("resolution", "FIXED"))
        .and(query_param("qa_contact", "qa@test.com"))
        .and(query_param("url", "github.com/foo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let action = BugAction::List(crate::cli::ListArgs {
        filters: crate::cli::BugFilterArgs {
            product: vec!["Firefox".into()],
            component: vec!["General".into()],
            status: vec!["NEW".into()],
            priority: vec!["P1".into()],
            severity: vec!["major".into()],
            whiteboard: vec!["needs-review".into()],
            target_milestone: vec!["5.0".into()],
            version: vec!["9.4".into()],
            op_sys: vec!["Linux".into()],
            platform: vec!["x86_64".into()],
            resolution: vec!["FIXED".into()],
            qa_contact: vec!["qa@test.com".into()],
            url: vec!["github.com/foo".into()],
            tag: vec![],
        },
        actor_filters: crate::cli::BugActorFilterArgs {
            assignee: vec!["dev@test.com".into()],
            creator: vec!["reporter@test.com".into()],
        },
        id: vec![42],
        alias: Some("my-alias".into()),
        summary: Some("kernel panic".into()),
        limit: 5,
        field_args: crate::cli::FieldArgs {
            fields: Some("id,summary".into()),
            exclude_fields: Some("comments".into()),
        },
        created_since: Some("2026-04-01".into()),
        changed_since: Some("2026-04-15T00:00:00Z".into()),
        ..Default::default()
    });
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "bug list with all fields failed: {result:?}"
    );
}

#[tokio::test]
async fn bug_list_summary_only_sends_substring_filter() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    // `--summary` alone must be passed verbatim as the REST `summary`
    // query parameter and must not trigger an XML-RPC fallback even
    // when the result is empty (issue #152).
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("summary", "WARNING CPU default_machine_kexec"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let action = BugAction::List(crate::cli::ListArgs {
        summary: Some("WARNING CPU default_machine_kexec".into()),
        limit: 50,
        ..Default::default()
    });
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_ok(), "bug list --summary failed: {result:?}");
}

#[tokio::test]
async fn bug_list_http_500_returns_error() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(500).set_body_string("Internal Server Error"))
        .mount(&mock)
        .await;

    let action = empty_list_action();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("500") || err.contains("Internal Server Error"),
        "expected HTTP 500 error, got: {err}"
    );
}

#[tokio::test]
async fn bug_list_malformed_json_returns_error() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not valid json"))
        .mount(&mock)
        .await;

    let action = empty_list_action();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn bug_list_rejects_malformed_created_since_with_exit_code_7() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let mut action = empty_list_action();
    if let BugAction::List(crate::cli::ListArgs { created_since, .. }) = &mut action {
        *created_since = Some("not-a-date".into());
    }

    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    let err = result.unwrap_err();
    assert_eq!(
        err.exit_code(),
        7,
        "expected exit code 7 for input validation, got {err:?}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("--created-since"),
        "error should name the flag: {msg}"
    );
    assert!(
        msg.contains("not-a-date"),
        "error should echo the offending input: {msg}"
    );
}

#[tokio::test]
async fn bug_list_rejects_malformed_changed_since_with_exit_code_7() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let mut action = empty_list_action();
    if let BugAction::List(crate::cli::ListArgs { changed_since, .. }) = &mut action {
        *changed_since = Some("2026-13-99".into());
    }

    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7);
    assert!(err.to_string().contains("--changed-since"));
}

#[tokio::test]
async fn bug_list_mixed_positive_notequals_notsubstring() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    // End-to-end coverage: --product (positive), --resolution '!FIXED'
    // (notequals), --whiteboard '!wip' (notsubstring) all reach the
    // wire with the right operator.
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "P"))
        .and(HasBooleanChartTriples::new(&[
            ("status_whiteboard", "notsubstring", "wip"),
            ("resolution", "notequals", "FIXED"),
        ]))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = empty_list_action();
    if let BugAction::List(crate::cli::ListArgs {
        page_args: _,
        filters,
        ..
    }) = &mut action
    {
        filters.product = vec!["P".into()];
        filters.resolution = vec!["!FIXED".into()];
        filters.whiteboard = vec!["!wip".into()];
    }
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_ok(), "bug list failed: {result:?}");
}

#[tokio::test]
async fn bug_list_table_all_unknown_fields_exits_7_before_network() {
    // No /rest/bug mock is mounted: the field selection must be rejected
    // (exit 7) before any network I/O at all (F2). The validation is
    // hoisted ahead of `connect_and_configure`, so not even the auth/TLS
    // probe round-trip fires — the mock sees zero requests.
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    let mut action = empty_list_action();
    let BugAction::List(crate::cli::ListArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("not_a_field".into());

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7, "all-unknown --fields exits 7: {err}");
    assert!(
        mock.received_requests().await.unwrap().is_empty(),
        "validation must run before any network I/O"
    );
}

#[tokio::test]
async fn bug_list_json_fields_trims_output() {
    // --json with a field selection trims the output object to the selected
    // fields (gh-style): `--fields summary` yields `{"summary": ...}` only,
    // with id and every other unselected key dropped.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Test bug", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;

    let mut action = empty_list_action();
    let BugAction::List(crate::cli::ListArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("summary".into());

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "json path succeeds: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    let obj = parsed[0].as_object().unwrap();
    assert!(
        obj.contains_key("summary"),
        "summary present:\n{}",
        __io.out_str()
    );
    assert!(
        !obj.contains_key("status") && !obj.contains_key("id"),
        "unselected keys trimmed:\n{}",
        __io.out_str()
    );
}

#[tokio::test]
async fn bug_list_json_custom_field_is_requested_and_emitted() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Test bug", "cf_release": "9.6"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = empty_list_action();
    let BugAction::List(crate::cli::ListArgs { field_args, .. }) = &mut action else {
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

    assert!(
        result.is_ok(),
        "json custom field path succeeds: {result:?}"
    );
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[0]["cf_release"], "9.6");
    assert!(parsed[0].get("summary").is_none());
}

#[tokio::test]
async fn bug_list_json_custom_only_field_does_not_emit_forced_id() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "cf_release": "9.6"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = empty_list_action();
    let BugAction::List(crate::cli::ListArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("cf_release".into());

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;

    assert!(result.is_ok(), "json custom-only path succeeds: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    let obj = parsed[0].as_object().unwrap();
    assert_eq!(
        obj.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["cf_release"]
    );
    assert_eq!(obj["cf_release"], "9.6");
}

#[tokio::test]
async fn bug_list_table_renders_custom_field_column() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "cf_release": "9.6"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = empty_list_action();
    let BugAction::List(crate::cli::ListArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("id,cf_release".into());

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;

    assert!(
        result.is_ok(),
        "table custom field path succeeds: {result:?}"
    );
    assert!(
        __io.out_str().contains("CF_RELEASE") && __io.out_str().contains("9.6"),
        "custom field table output:\n{}",
        __io.out_str()
    );
}

#[tokio::test]
async fn bug_list_json_without_fields_does_not_warn() {
    // --json with no field selection: full object, no unknown-field warning.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Test bug", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;

    let action = empty_list_action();
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "json list succeeds: {result:?}");
    assert!(
        __io.err_str().is_empty(),
        "no warning without a field selection: {:?}",
        __io.err_str()
    );
}

#[tokio::test]
async fn bug_list_json_all_unknown_fields_exits_7() {
    // --json validation measures emptiness against the full field universe: an
    // all-unknown --fields value exits 7 before any network I/O, mirroring
    // table mode. (`bug view` stays exempt — covered in the integration suite.)
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    let mut action = empty_list_action();
    let BugAction::List(crate::cli::ListArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("not_a_field".into());

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    let err = result.unwrap_err();
    assert_eq!(
        err.exit_code(),
        7,
        "all-unknown --fields under --json exits 7: {err}"
    );
    assert!(
        mock.received_requests().await.unwrap().is_empty(),
        "validation must run before any network I/O"
    );
}

#[tokio::test]
async fn bug_list_sends_default_bug_id_order() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("order", "bug_id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "bugs": [] })))
        .expect(1)
        .mount(&mock)
        .await;

    let action = empty_list_action();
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
        "default-order list should succeed: {result:?}"
    );
}

#[tokio::test]
async fn bug_list_sends_explicit_sort_and_order() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("order", "last_change_time DESC, bug_id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "bugs": [] })))
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = empty_list_action();
    if let BugAction::List(crate::cli::ListArgs { sort_args, .. }) = &mut action {
        sort_args.sort = Some("last_change_time".to_string());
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
        "explicit-sort list should succeed: {result:?}"
    );
}

fn count_list_action() -> BugAction {
    let mut action = empty_list_action();
    if let BugAction::List(crate::cli::ListArgs { count, .. }) = &mut action {
        *count = true;
    }
    action
}

#[tokio::test]
async fn bug_list_count_json_emits_count_object() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // --count must request id-only fields and lift the limit (limit=0), then
    // report the number of returned ids.
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("include_fields", "id"))
        .and(query_param("limit", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1}, {"id": 2}, {"id": 3}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &count_list_action(),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "count list failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(parsed["count"], 3);
}

#[tokio::test]
async fn bug_list_count_table_prints_integer_only() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 10}, {"id": 11}]
        })))
        .mount(&mock)
        .await;

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &count_list_action(),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok());
    assert_eq!(__io.out_str().trim(), "2");
}

// ── Pagination (#302) ────────────────────────────────────────────────

fn list_action_paged(limit: u32, offset: Option<u32>, paginate: bool) -> BugAction {
    let mut action = empty_list_action();
    if let BugAction::List(crate::cli::ListArgs {
        limit: l,
        page_args,
        ..
    }) = &mut action
    {
        *l = limit;
        *page_args = crate::cli::PageArgs { offset, paginate };
    }
    action
}

#[tokio::test]
async fn list_offset_reaches_server_and_truncation_footer_prints() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // limit 2 + offset 10 → over-fetch sends limit=3 & offset=10; 3 returned ⇒
    // truncated, footer printed, surplus row trimmed.
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("limit", "3"))
        .and(query_param("offset", "10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1}, {"id": 2}, {"id": 3}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &list_action_paged(2, Some(10), false),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "{result:?}");
    assert!(
        io.out_str().contains("more available"),
        "expected truncation footer, got: {}",
        io.out_str()
    );
    assert!(io.out_str().contains("--offset 12"), "next offset = 10 + 2");
}

#[tokio::test]
async fn list_count_with_offset_is_rejected() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;
    let mut action = empty_list_action();
    if let BugAction::List(crate::cli::ListArgs {
        count, page_args, ..
    }) = &mut action
    {
        *count = true;
        *page_args = crate::cli::PageArgs {
            offset: Some(5),
            paginate: false,
        };
    }
    let mut io = crate::test_helpers::CapturedIo::new();
    let err = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert!(matches!(
        err,
        crate::error::BzrError::InputValidation { .. }
    ));
    assert_eq!(err.exit_code(), 7);
}

#[tokio::test]
async fn list_paginate_with_progress_emits_page_then_terminal_done() {
    // #462: `bug list --paginate --progress ndjson` emits a `page` per request
    // and a single terminal `done` (emitted by the command after the write
    // succeeds, not by the fetch loop), with stdout left a clean JSON document.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // Page size 2: a short page is followed by the empty terminal request.
    for (off, ids) in [("0", vec![1, 2]), ("2", vec![3]), ("3", vec![])] {
        let bugs: Vec<serde_json::Value> =
            ids.iter().map(|id| serde_json::json!({"id": id})).collect();
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("offset", off))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": bugs})),
            )
            .mount(&mock)
            .await;
    }

    let mut io = crate::test_helpers::CapturedIo::new();
    let ctx =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_progress(Some(crate::types::ProgressFormat::Ndjson))
            .with_config_path_override(Some(config_path));
    let result =
        crate::commands::bug::execute(&list_action_paged(2, None, true), &ctx, &mut io.writers())
            .await;
    assert!(result.is_ok(), "{result:?}");

    assert_eq!(
        io.err_str().lines().collect::<Vec<_>>(),
        vec![
            "{\"event\":\"page\",\"n\":1,\"fetched\":2}",
            "{\"event\":\"page\",\"n\":2,\"fetched\":3}",
            "{\"event\":\"page\",\"n\":3,\"fetched\":3}",
            "{\"event\":\"done\",\"fetched\":3}",
        ],
        "page events during the loop, then exactly one terminal done"
    );
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed.as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn list_metadata_reports_observed_windows() {
    for (limit, offset, ids, truncated) in [
        (2, None, vec![1], false),
        (2, Some(10), vec![1, 2, 3], true),
        (2, Some(10), vec![], false),
        (0, None, vec![1, 2, 3], false),
    ] {
        let (mock, _tmp, config_path) = setup_isolated_env().await;
        let bugs: Vec<_> = ids.iter().map(|id| serde_json::json!({"id": id})).collect();
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": bugs})),
            )
            .mount(&mock)
            .await;
        let mut io = crate::test_helpers::CapturedIo::new();
        crate::commands::bug::execute(
            &list_action_paged(limit, offset, false),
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
        let value: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
        let meta = &value["meta"];
        assert_eq!(meta["truncated"], truncated);
        assert_eq!(meta["limit"], limit);
        assert_eq!(meta["offset"], offset.unwrap_or(0));
        if truncated {
            assert_eq!(meta["next_offset"], offset.unwrap_or(0) + limit);
        } else {
            assert!(meta.get("next_offset").is_none());
        }
        assert_eq!(
            value["data"].as_array().unwrap().len(),
            ids.len().min(if limit == 0 {
                usize::MAX
            } else {
                limit as usize
            })
        );
    }
}

#[tokio::test]
async fn list_metadata_ndjson_notice_is_automatic_and_rows_stay_bare() {
    for truncated in [false, true] {
        let (mock, _tmp, config_path) = setup_isolated_env().await;
        let bugs = if truncated {
            serde_json::json!([{"id":1},{"id":2}])
        } else {
            serde_json::json!([{"id":1}])
        };
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs":bugs})),
            )
            .mount(&mock)
            .await;
        let mut io = crate::test_helpers::CapturedIo::new();
        crate::commands::bug::execute(
            &list_action_paged(1, Some(3), false),
            &crate::commands::runtime::invocation::CommandContext::new(
                None,
                OutputFormat::Ndjson,
                None,
            )
            .with_config_path_override(Some(config_path)),
            &mut io.writers(),
        )
        .await
        .unwrap();
        let row: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
        assert_eq!(row["id"], 1);
        assert!(row.get("meta").is_none() && row.get("data").is_none());
        if truncated {
            let event: serde_json::Value = serde_json::from_str(io.err_str()).unwrap();
            assert_eq!(
                event,
                serde_json::json!({"event":"truncated","truncated":true,"limit":1,"offset":3,"next_offset":4})
            );
        } else {
            assert!(io.err_str().is_empty());
        }
    }
}

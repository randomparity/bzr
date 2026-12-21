#![expect(clippy::unwrap_used, clippy::panic)]

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::BugAction;
use crate::test_helpers::{setup_isolated_env, write_config_to};
use crate::types::OutputFormat;

fn make_view_action(ids: &[&str], permissive: bool) -> BugAction {
    BugAction::View(crate::cli::ViewArgs {
        ids: ids.iter().map(|s| (*s).to_string()).collect(),
        permissive,
        web: false,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
    })
}

fn ok_bug_body(id: u64, summary: &str) -> serde_json::Value {
    serde_json::json!({
        "bugs": [{
            "id": id,
            "summary": summary,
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
    })
}

fn ok_bug_body_with_custom(id: u64, summary: &str) -> serde_json::Value {
    serde_json::json!({
        "bugs": [{
            "id": id,
            "summary": summary,
            "status": "NEW",
            "cf_release": "9.6"
        }]
    })
}

fn api_error_body(code: i64, message: &str) -> serde_json::Value {
    serde_json::json!({
        "error": true,
        "code": code,
        "message": message
    })
}

#[tokio::test]
async fn view_single_unchanged_table() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(42, "Test bug")))
        .mount(&mock)
        .await;

    let action = make_view_action(&["42"], false);
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    let output = __io.out_str().to_string();
    assert!(result.is_ok(), "{:?}", result.err());
    assert!(output.contains("Bug #42"));
    assert!(output.contains("Test bug"));
    // Single-ID → no divider.
    assert!(!output.contains(&"─".repeat(60)));
}

#[tokio::test]
async fn view_single_unchanged_json() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(42, "Test bug")))
        .mount(&mock)
        .await;

    let action = make_view_action(&["42"], false);
    let mut __io2 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io2.writers(),
    )
    .await;
    let output = __io2.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    // Single-ID JSON shape must remain a bare Bug object — no `bugs`/`failed`.
    assert_eq!(parsed["id"], 42);
    assert!(parsed.get("bugs").is_none());
    assert!(parsed.get("failed").is_none());
}

#[tokio::test]
async fn view_single_json_custom_only_field_omits_forced_id() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ok_bug_body_with_custom(42, "Test bug")),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = make_view_action(&["42"], false);
    let BugAction::View(crate::cli::ViewArgs { field_args, .. }) = &mut action else {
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

    assert!(result.is_ok(), "single view custom JSON failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    let obj = parsed.as_object().unwrap();
    assert_eq!(
        obj.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["cf_release"]
    );
    assert_eq!(obj["cf_release"], "9.6");
}

#[tokio::test]
async fn view_single_table_renders_requested_custom_row() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ok_bug_body_with_custom(42, "Test bug")),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = make_view_action(&["42"], false);
    let BugAction::View(crate::cli::ViewArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("cf_release".into());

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
        "single view custom table failed: {result:?}"
    );
    assert!(
        __io.out_str().contains("cf_release") && __io.out_str().contains("9.6"),
        "custom detail row:\n{}",
        __io.out_str()
    );
}

#[tokio::test]
async fn view_single_table_warns_for_unknown_field() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .and(query_param("include_fields", "id,sumary"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(42, "Test bug")))
        .expect(1)
        .mount(&mock)
        .await;

    let mut action = make_view_action(&["42"], false);
    let BugAction::View(crate::cli::ViewArgs { field_args, .. }) = &mut action else {
        unreachable!()
    };
    field_args.fields = Some("sumary".into());

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;

    assert!(result.is_ok(), "single view typo table failed: {result:?}");
    assert!(
        __io.err_str().contains("ignoring unknown field(s): sumary"),
        "unknown field warning:\n{}",
        __io.err_str()
    );
}

#[tokio::test]
async fn view_single_failure_propagates() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/999999"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(api_error_body(101, "Bug #999999 does not exist.")),
        )
        .mount(&mock)
        .await;

    let action = make_view_action(&["999999"], false);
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
        err.contains("does not exist") || err.contains("101"),
        "expected not-found error message, got: {err}"
    );
}

#[tokio::test]
async fn view_multi_strict_all_succeed_table() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for (id, summary) in [(1, "first"), (2, "second"), (3, "third")] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(id, summary)))
            .mount(&mock)
            .await;
    }

    let action = make_view_action(&["1", "2", "3"], false);
    let mut __io3 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io3.writers(),
    )
    .await;
    let output = __io3.out_str().to_string();
    assert!(result.is_ok());
    assert!(output.contains("Bug #1"));
    assert!(output.contains("Bug #2"));
    assert!(output.contains("Bug #3"));
    // Three bugs ⇒ exactly two dividers.
    assert_eq!(output.matches(&"─".repeat(60)).count(), 2);
}

#[tokio::test]
async fn view_multi_strict_failure_emits_no_partial_table() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(api_error_body(101, "Bug #2 does not exist.")),
        )
        .mount(&mock)
        .await;
    // No mock for /rest/bug/3 — if the loop calls it, wiremock returns 404
    // with no body, which would surface as a transport error. The test
    // confirms the loop never gets that far.

    let action = make_view_action(&["1", "2", "3"], false);
    let mut __io4 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io4.writers(),
    )
    .await;
    let output = __io4.out_str().to_string();
    assert!(result.is_err());
    assert!(
        output.trim().is_empty(),
        "strict multi-ID table output should be all-or-nothing, got: {output}"
    );
    // Bug #3 must NOT have been fetched after bug #2 failed.
    assert!(!output.contains("Bug #3"));
}

#[tokio::test]
async fn view_multi_strict_json_all_succeed_emits_wrapped_shape() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for (id, summary) in [(1, "first"), (2, "second")] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(id, summary)))
            .mount(&mock)
            .await;
    }

    let action = make_view_action(&["1", "2"], false);
    let mut __io5 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io5.writers(),
    )
    .await;
    let output = __io5.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["bugs"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["failed"].as_array().unwrap().len(), 0);
    assert_eq!(parsed["bugs"][0]["id"], 1);
    assert_eq!(parsed["bugs"][1]["id"], 2);
}

#[tokio::test]
async fn view_multi_strict_json_projects_custom_fields_inside_wrapper() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for (id, summary, release) in [(1, "first", "9.6"), (2, "second", "9.7")] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/{id}")))
            .and(query_param("include_fields", "id,cf_release"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "bugs": [{
                    "id": id,
                    "summary": summary,
                    "status": "NEW",
                    "cf_release": release
                }]
            })))
            .expect(1)
            .mount(&mock)
            .await;
    }

    let mut action = make_view_action(&["1", "2"], false);
    let BugAction::View(crate::cli::ViewArgs { field_args, .. }) = &mut action else {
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

    assert!(result.is_ok(), "multi view custom JSON failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(parsed["bugs"][0]["id"], 1);
    assert_eq!(parsed["bugs"][0]["cf_release"], "9.6");
    assert!(parsed["bugs"][0].get("summary").is_none());
    assert_eq!(parsed["bugs"][1]["id"], 2);
    assert_eq!(parsed["bugs"][1]["cf_release"], "9.7");
    assert_eq!(parsed["failed"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn view_multi_strict_json_failure_emits_no_partial_json() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(api_error_body(101, "Bug #2 does not exist.")),
        )
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "2"], false);
    let mut __io6 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io6.writers(),
    )
    .await;
    let output = __io6.out_str().to_string();
    assert!(result.is_err());
    // No JSON should have been emitted — the buffer was discarded on Err.
    // CapturedIo gives us a per-test owned buffer, so a strict byte-empty
    // assertion is now correct (no more concurrent-writer contamination).
    assert!(
        output.trim().is_empty(),
        "expected empty stdout, got: {output}"
    );
}

#[tokio::test]
async fn view_multi_permissive_partial_table() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(api_error_body(101, "Bug #2 does not exist.")),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(3, "third")))
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "2", "3"], true);
    let mut __io7 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io7.writers(),
    )
    .await;
    let output = __io7.out_str().to_string();
    assert!(
        result.is_ok(),
        "permissive must exit Ok, got: {:?}",
        result.err()
    );
    assert!(output.contains("Bug #1"));
    assert!(output.contains("Bug #2"));
    assert!(output.contains("UNAVAILABLE"));
    assert!(output.contains("Bug #3"));
    // Argument order preserved.
    let pos1 = output.find("Bug #1").unwrap();
    let pos2 = output.find("Bug #2").unwrap();
    let pos3 = output.find("Bug #3").unwrap();
    assert!(pos1 < pos2 && pos2 < pos3);
}

#[tokio::test]
async fn batch_error_details_view_multi_permissive_json_shape() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(api_error_body(101, "Bug #2 does not exist.")),
        )
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "2"], true);
    let mut __io8 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io8.writers(),
    )
    .await;
    let output = __io8.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["bugs"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["bugs"][0]["id"], 1);
    let failed = parsed["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["id"], "2");
    assert!(
        failed[0]["error"]
            .as_str()
            .unwrap()
            .contains("does not exist")
            || failed[0]["error"].as_str().unwrap().contains("101")
    );
    assert_eq!(failed[0]["error_type"], "api");
    assert_eq!(failed[0]["exit_code"], 4);
}

#[tokio::test]
async fn view_multi_permissive_all_fail_returns_empty_bugs() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for id in [1_u64, 2, 3] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/{id}")))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(api_error_body(101, "no such bug")),
            )
            .mount(&mock)
            .await;
    }

    let action = make_view_action(&["1", "2", "3"], true);
    let mut __io9 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io9.writers(),
    )
    .await;
    let output = __io9.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["bugs"].as_array().unwrap().len(), 0);
    assert_eq!(parsed["failed"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn batch_error_details_view_multi_permissive_with_alias_preserves_id_string() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/my%2Dalias"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(api_error_body(100, "Invalid Bug Alias")),
        )
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "my-alias"], true);
    let mut __io10 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io10.writers(),
    )
    .await;
    let output = __io10.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    let failed = parsed["failed"].as_array().unwrap();
    assert_eq!(
        failed[0]["id"], "my-alias",
        "alias preserved verbatim in failure id"
    );
    assert_eq!(failed[0]["error_type"], "api");
    assert_eq!(failed[0]["exit_code"], 4);
}

#[tokio::test]
async fn view_permissive_single_id_rejected() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = make_view_action(&["42"], true);
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(matches!(
        err,
        crate::error::BzrError::InputValidation { .. }
    ));
    assert_eq!(err.exit_code(), 7);
    assert!(err
        .to_string()
        .contains("only meaningful with multiple IDs"));
}

#[tokio::test]
async fn view_multi_permissive_transport_error_bails() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(ResponseTemplate::new(500).set_body_string(""))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(3, "third")))
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "2", "3"], true);
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(
        result.is_err(),
        "transport error must bail despite --permissive"
    );
    // It must be a transport-flavored error, not a per-resource one.
    assert!(!result.unwrap_err().is_permissive_bug_view_error());
}

#[tokio::test]
async fn view_multi_permissive_api_session_wide_bails() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    // Code 32000 (Login Required) is session-wide — must bail.
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(api_error_body(32000, "Login Required")),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(3, "third")))
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "2", "3"], true);
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(
        result.is_err(),
        "session-wide Api code must bail despite --permissive"
    );
}

#[tokio::test]
async fn view_multi_permissive_api_102_suppressed() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(api_error_body(102, "Access Denied")),
        )
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "2"], true);
    let mut __io11 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io11.writers(),
    )
    .await;
    let output = __io11.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["failed"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["failed"][0]["id"], "2");
}

#[tokio::test]
async fn view_multi_permissive_api_410_bails() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    // Code 410 is NOT in the Bug.get per-bug whitelist (100/101/102) —
    // it's a session-adjacent auth/permission failure. Must bail under
    // `--permissive` just like a transport error or session-wide code.
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(api_error_body(
            410,
            "You must log in to access this resource.",
        )))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(3, "third")))
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "2", "3"], true);
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(
        result.is_err(),
        "auth-flavored Api code must bail despite --permissive"
    );
    assert!(!result.unwrap_err().is_permissive_bug_view_error());
}

#[test]
fn web_url_numeric_id() {
    assert_eq!(
        super::bug_web_url("https://bz.example.com", "12345"),
        "https://bz.example.com/show_bug.cgi?id=12345"
    );
}

#[test]
fn web_url_trims_trailing_slash() {
    assert_eq!(
        super::bug_web_url("https://bz.example.com/", "42"),
        "https://bz.example.com/show_bug.cgi?id=42"
    );
}

#[test]
fn web_url_percent_encodes_alias() {
    // Reserved characters in an alias must be encoded so the query value
    // stays well-formed; plain alphanumerics pass through untouched.
    assert_eq!(
        super::bug_web_url("https://bz.example.com", "my alias/v2"),
        "https://bz.example.com/show_bug.cgi?id=my%20alias%2Fv2"
    );
}

#[test]
fn emit_web_non_interactive_prints_every_url() {
    let urls = vec![
        "https://bz.example.com/show_bug.cgi?id=1".to_string(),
        "https://bz.example.com/show_bug.cgi?id=2".to_string(),
    ];
    let mut io = crate::test_helpers::CapturedIo::new();
    // Opener must never be called on the non-interactive path.
    let opener = |_: &str| -> std::io::Result<()> { panic!("opener called when non-interactive") };
    super::emit_web(
        &web_records(&urls),
        OutputFormat::Table,
        false,
        opener,
        &mut io.writers(),
    );
    let out = io.out_str();
    assert!(
        out.contains("show_bug.cgi?id=1"),
        "missing first url:\n{out}"
    );
    assert!(
        out.contains("show_bug.cgi?id=2"),
        "missing second url:\n{out}"
    );
    // Non-interactive must not touch stderr.
    assert!(io.err_str().is_empty());
}

#[test]
fn emit_web_quiet_skips_browser_on_interactive_stdout() {
    use crate::output::writers::{TableWidth, Writers};

    let mut sink = std::io::sink();
    let mut err = Vec::new();
    let mut writers = Writers::quiet(&mut sink, &mut err, TableWidth::default());
    super::emit_web(
        &web_records(&["https://example.com/".into()]),
        OutputFormat::Table,
        true,
        |_| panic!("quiet invocation launched the browser"),
        &mut writers,
    );
    assert!(err.is_empty());
}

#[test]
fn emit_web_interactive_success_is_silent() {
    let urls = vec!["https://bz.example.com/show_bug.cgi?id=1".to_string()];
    let mut io = crate::test_helpers::CapturedIo::new();
    let opener = |_: &str| -> std::io::Result<()> { Ok(()) };
    super::emit_web(
        &web_records(&urls),
        OutputFormat::Table,
        true,
        opener,
        &mut io.writers(),
    );
    // A successful open prints nothing on either stream.
    assert!(io.out_str().is_empty(), "stdout:\n{}", io.out_str());
    assert!(io.err_str().is_empty(), "stderr:\n{}", io.err_str());
}

#[test]
fn emit_web_interactive_failure_falls_back_to_print() {
    let urls = vec!["https://bz.example.com/show_bug.cgi?id=9".to_string()];
    let mut io = crate::test_helpers::CapturedIo::new();
    let opener = |_: &str| -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no browser",
        ))
    };
    super::emit_web(
        &web_records(&urls),
        OutputFormat::Table,
        true,
        opener,
        &mut io.writers(),
    );
    // On open failure the URL is still printed (so it is never lost) and a
    // warning naming the cause goes to stderr.
    assert!(
        io.out_str().contains("show_bug.cgi?id=9"),
        "{}",
        io.out_str()
    );
    assert!(
        io.err_str().contains("failed to open browser") && io.err_str().contains("no browser"),
        "{}",
        io.err_str()
    );
}

#[tokio::test]
async fn resolve_bug_urls_uses_configured_server() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let ids = vec!["42".to_string(), "99".to_string()];
    let ctx =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path));
    let urls = super::resolve_bug_urls(&ids, &ctx).unwrap();
    assert_eq!(urls.len(), 2);
    assert!(urls[0].url.starts_with(&mock.uri()));
    assert!(urls[0].url.ends_with("/show_bug.cgi?id=42"));
    assert!(urls[1].url.ends_with("/show_bug.cgi?id=99"));
}

#[tokio::test]
async fn resolve_bug_urls_works_without_credentials() {
    // A server with a URL but no api_key/env/keyring fails config loading.
    // validation; `--web` only needs the URL, so it must still resolve.
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config_to(
        &tmp,
        "default_server = \"nocreds\"\n\n[servers.nocreds]\nurl = \"https://bz.example.com\"\n",
    );

    let ids = vec!["7".to_string()];
    let ctx =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path));
    let urls = super::resolve_bug_urls(&ids, &ctx).unwrap();
    assert_eq!(urls[0].id, "7");
    assert_eq!(urls[0].url, "https://bz.example.com/show_bug.cgi?id=7");
}

#[tokio::test]
async fn has_display_respects_display_env() {
    // Retains ENV_LOCK (ADR-0002): `DISPLAY`/`WAYLAND_DISPLAY` resolution *is*
    // this test's subject, so there is no explicit-path form of it. The lock
    // orders this test against the other ENV_LOCK participants and nothing
    // else; it does not order it against a lock-free parallel test. That is
    // sound here because `has_display` reads these vars through `std::env`,
    // which carries its own reader/writer ordering.
    let _lock = crate::ENV_LOCK.lock().await;
    let saved_display = std::env::var_os("DISPLAY");
    let saved_wayland = std::env::var_os("WAYLAND_DISPLAY");

    // SAFETY: ordered against the other ENV_LOCK participants by the guard
    // above, and against every `std::env` reader by std's own env lock.
    unsafe {
        std::env::set_var("DISPLAY", ":0");
        std::env::remove_var("WAYLAND_DISPLAY");
    }
    assert!(super::has_display(), "DISPLAY set should report a display");

    unsafe { std::env::remove_var("DISPLAY") };
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        assert!(
            super::has_display(),
            "GUI platforms always report a display"
        );
    } else {
        assert!(
            !super::has_display(),
            "no DISPLAY/WAYLAND_DISPLAY should report headless"
        );
    }

    // SAFETY: restore prior environment under the same lock.
    unsafe {
        match saved_display {
            Some(v) => std::env::set_var("DISPLAY", v),
            None => std::env::remove_var("DISPLAY"),
        }
        match saved_wayland {
            Some(v) => std::env::set_var("WAYLAND_DISPLAY", v),
            None => std::env::remove_var("WAYLAND_DISPLAY"),
        }
    }
}

/// End-to-end through `bug::execute` with `--web`. fd 1 is redirected to a temp
/// file so `is_terminal()` reports non-interactive, forcing the print path —
/// no real browser is ever launched, and the URL goes to the captured Writers.
#[cfg(unix)]
#[tokio::test]
async fn execute_web_prints_url_when_fd1_not_a_tty() {
    use std::os::unix::io::AsRawFd;

    extern "C" {
        fn dup(fd: std::ffi::c_int) -> std::ffi::c_int;
        fn dup2(oldfd: std::ffi::c_int, newfd: std::ffi::c_int) -> std::ffi::c_int;
        fn close(fd: std::ffi::c_int) -> std::ffi::c_int;
    }

    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let action = BugAction::View(crate::cli::ViewArgs {
        ids: vec!["55".to_string()],
        permissive: false,
        web: true,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
    });

    let redirect = tempfile::NamedTempFile::new().unwrap();
    // SAFETY: save fd 1, then point it at the temp file so is_terminal() is
    // false. fd 1 is restored before any assertion or further test runs.
    let saved = unsafe { dup(1) };
    assert!(saved >= 0, "dup(1) failed");
    unsafe { dup2(redirect.as_file().as_raw_fd(), 1) };

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;

    // SAFETY: restore fd 1 before reading results / yielding to other tests.
    unsafe {
        dup2(saved, 1);
        close(saved);
    }

    assert!(result.is_ok(), "{:?}", result.err());
    let out = io.out_str();
    assert!(out.starts_with(&mock.uri()), "url targets server:\n{out}");
    assert!(out.contains("/show_bug.cgi?id=55"), "{out}");
}

#[tokio::test]
async fn view_multi_permissive_reports_access_reason_not_absence() {
    // #504 / ADR 0015: an error payload carrying an empty `bugs: []` used to be
    // swallowed, so a restricted bug in a batch was listed as "bug not found".
    // The error now survives, and because 102 is a per-bug `Bug.get` code the
    // batch still completes under --permissive — with the server's real reason
    // in `failed[].error` instead of a fabricated absence.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_bug_body(1, "visible")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/216593"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 102,
            "message": "You are not authorized to access bug #216593.",
            "bugs": [],
        })))
        .mount(&mock)
        .await;

    let action = make_view_action(&["1", "216593"], true);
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
        "a per-bug access denial must not kill the batch: {:?}",
        result.err()
    );

    let out: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
    let data = out.get("data").unwrap_or(&out);
    assert_eq!(data["bugs"].as_array().unwrap().len(), 1);
    let failed = &data["failed"].as_array().unwrap()[0];
    assert_eq!(failed["id"], "216593");
    let reason = failed["error"].as_str().unwrap();
    assert!(
        reason.contains("not authorized"),
        "failure must carry the server's reason: {reason}"
    );
    assert!(
        !reason.contains("not found"),
        "failure must not be reported as absence: {reason}"
    );
}

// Each opener runs in a fresh process: PATH and desktop variables must not
// affect other tests, and no installed desktop launcher may escape the fixture.
#[cfg(target_os = "linux")]
#[test]
fn linux_browser_launchers() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    for (case, launchers, success, expected_log) in [
        (
            "handoff",
            vec![("xdg-open", 0)],
            true,
            "xdg-open\nhttps://example.test/show_bug.cgi?id=alias%26value\n",
        ),
        (
            "missing-first",
            vec![("gio", 0)],
            true,
            "gio\nopen\nhttps://example.test/show_bug.cgi?id=alias%26value\n",
        ),
        (
            "failed-first",
            vec![("xdg-open", 7), ("gio", 0)],
            true,
            concat!(
                "xdg-open\nhttps://example.test/show_bug.cgi?id=alias%26value\n",
                "gio\nopen\nhttps://example.test/show_bug.cgi?id=alias%26value\n",
            ),
        ),
        ("failed", vec![("xdg-open", 7)], false, ""),
        ("unavailable", vec![], false, ""),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("launch.log");
        for (launcher, status) in launchers {
            let path = temp.path().join(launcher);
            std::fs::write(
                &path,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' '{launcher}' \"$@\" >> \"$BZR_TEST_LAUNCH_LOG\"\nexit {status}\n"
                ),
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!(
                    "{}::linux_browser_child",
                    module_path!().split_once("::").unwrap().1
                ),
                "--nocapture",
            ])
            .env_clear()
            .env("PATH", temp.path())
            .env("BZR_TEST_LAUNCH_LOG", &log)
            .env("BZR_TEST_OPEN_SUCCESS", if success { "1" } else { "0" })
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{case}: child failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if success {
            assert_eq!(
                std::fs::read_to_string(&log).unwrap(),
                expected_log,
                "{case}"
            );
        } else if case == "failed" {
            assert!(std::fs::read_to_string(&log)
                .unwrap()
                .starts_with("xdg-open\n"));
        } else {
            assert!(!log.exists(), "no launcher should run when PATH is empty");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_browser_child() {
    let Ok(success) = std::env::var("BZR_TEST_OPEN_SUCCESS") else {
        return;
    };
    let url = "https://example.test/show_bug.cgi?id=alias%26value";
    let mut io = crate::test_helpers::CapturedIo::new();
    super::emit_web(
        &web_records(&[url.to_string()]),
        OutputFormat::Table,
        true,
        |url| open::that(url),
        &mut io.writers(),
    );
    if success == "1" {
        assert_eq!(io.out_str(), "", "successful handoff must not print a URL");
        assert_eq!(io.err_str(), "", "successful handoff must not warn");
    } else {
        assert_eq!(io.out_str(), format!("{url}\n"));
        assert!(io
            .err_str()
            .starts_with("warning: failed to open browser: "));
    }
}

#[tokio::test]
async fn web_machine_output() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config = write_config_to(
        &tmp,
        "default_server = 'public'\n[servers.public]\nurl = 'https://bugs.example.test'\n",
    );
    for ids in [vec!["42"], vec!["my alias/v2", "42", "my alias/v2"]] {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let mut action = make_view_action(&ids, false);
            if let BugAction::View(args) = &mut action {
                args.web = true;
            }
            let ctx = crate::commands::runtime::invocation::CommandContext::new(None, format, None)
                .with_config_path_override(Some(config.clone()));
            let mut io = crate::test_helpers::CapturedIo::new();
            crate::commands::bug::execute(&action, &ctx, &mut io.writers())
                .await
                .unwrap();
            let expected: Vec<_> = ids
                .iter()
                .map(|id| {
                    let encoded = if *id == "42" { "42" } else { "my%20alias%2Fv2" };
                    serde_json::json!({"id": id,
                    "url": format!("https://bugs.example.test/show_bug.cgi?id={encoded}")})
                })
                .collect();
            let records: Vec<serde_json::Value> = if format == OutputFormat::Json {
                let document: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
                assert_eq!(document["schema_version"], crate::output::SCHEMA_VERSION);
                document["data"].as_array().unwrap().clone()
            } else {
                io.out_str()
                    .lines()
                    .map(|s| serde_json::from_str(s).unwrap())
                    .collect()
            };
            assert_eq!(records, expected);
            assert!(io.err_str().is_empty());
        }
    }
}

fn web_records(urls: &[String]) -> Vec<crate::output::resources::bug::BugWebUrl> {
    urls.iter()
        .map(|url| crate::output::resources::bug::BugWebUrl {
            id: "unused-table-id".into(),
            url: url.clone(),
        })
        .collect()
}

#[test]
fn web_machine_output_skips_opener() {
    use crate::output::writers::{TableWidth, Writers};
    let urls = web_records(&["https://example.test/show_bug.cgi?id=1".into()]);
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        for interactive in [false, true] {
            let mut io = crate::test_helpers::CapturedIo::new();
            super::emit_web(
                &urls,
                format,
                interactive,
                |_| panic!("machine output launched a browser"),
                &mut io.writers(),
            );
            assert!(!io.out_str().is_empty());
            assert!(io.err_str().is_empty());
        }
        let mut sink = std::io::sink();
        let mut err = Vec::new();
        super::emit_web(
            &urls,
            format,
            true,
            |_| panic!("quiet launched browser"),
            &mut Writers::quiet(&mut sink, &mut err, TableWidth::default()),
        );
        assert!(err.is_empty());
    }
}

#[test]
fn resolve_bug_urls_shared_web_cases_preserve_named_spelling() {
    let tmp = tempfile::TempDir::new().unwrap();
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/server_urls.json")).unwrap();
    for case in cases["web_links"].as_array().unwrap() {
        let mut config = crate::config::Config {
            default_server: Some("named".into()),
            ..Default::default()
        };
        config.servers.insert(
            "named".into(),
            crate::config::ServerConfig {
                url: case["base"].as_str().unwrap().into(),
                api_key_env: Some("ABSENT_SHARED_URL_KEY".into()),
                ..Default::default()
            },
        );
        let config_path = write_config_to(&tmp, &toml::to_string(&config).unwrap());
        let ctx = crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path));
        let id = case["id"].as_str().unwrap().to_owned();
        let urls = super::resolve_bug_urls(&[id.clone(), id], &ctx).unwrap();
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0].url, case["url"].as_str().unwrap());
        assert_eq!(urls[1].url, urls[0].url);
    }
}

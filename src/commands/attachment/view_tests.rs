use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::{AttachmentAction, ProjectionArgs};
use crate::test_helpers::setup_isolated_env;
use crate::types::OutputFormat;

#[tokio::test]
async fn attachment_view_returns_metadata_without_data() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .and(query_param("exclude_fields", "data"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": {
                    "id": 9876,
                    "bug_id": 42,
                    "file_name": "patch.diff",
                    "summary": "Fix patch",
                    "content_type": "text/x-diff",
                    "creator": "dev@test.com",
                    "creation_time": "2025-01-01T00:00:00Z",
                    "is_patch": true,
                    "is_private": false,
                    "size": 1024
                }
            }
        })))
        .mount(&mock)
        .await;

    let action = AttachmentAction::View {
        attachment_id: 9876,
        projection: ProjectionArgs::default(),
    };
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "view should succeed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(parsed["id"], 9876);
    assert_eq!(parsed["file_name"], "patch.diff");
    assert_eq!(parsed["size"], 1024);
    assert!(
        parsed.get("data").is_none(),
        "metadata JSON must omit the data field, got: {parsed}"
    );
}

#[tokio::test]
async fn attachment_view_table_renders_metadata() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .and(query_param("exclude_fields", "data"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": {
                    "id": 9876,
                    "bug_id": 42,
                    "file_name": "patch.diff",
                    "summary": "Fix the crash",
                    "content_type": "text/x-diff",
                    "creator": "dev@test.com",
                    "creation_time": "2025-01-01T00:00:00Z",
                    "last_change_time": "2025-02-02T00:00:00Z",
                    "is_patch": true,
                    "is_private": true,
                    "size": 2048
                }
            }
        })))
        .mount(&mock)
        .await;

    let action = AttachmentAction::View {
        attachment_id: 9876,
        projection: ProjectionArgs::default(),
    };
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "view table should succeed: {result:?}");
    let out = __io.out_str().to_string();
    assert!(out.contains("9876"), "table should show id: {out}");
    assert!(
        out.contains("Fix the crash"),
        "table should show summary: {out}"
    );
    assert!(
        out.contains("patch.diff"),
        "table should show file name: {out}"
    );
    assert!(out.contains("[PATCH]"), "table should flag patch: {out}");
    assert!(
        out.contains("[PRIVATE]"),
        "table should flag private: {out}"
    );
}

// ── --fields / --exclude-fields (#1466) ──────────────────────────────

/// Serve attachment 9876. The body carries `data`, as a server that ignores
/// `exclude_fields` would send it.
async fn mount_attachment(mock: &wiremock::MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": { "9876": {
                "id": 9876, "bug_id": 42, "file_name": "patch.diff", "summary": "Fix",
                "size": 3, "data": "c2VjcmV0"
            }}
        })))
        .mount(mock)
        .await;
}

fn view_action() -> AttachmentAction {
    AttachmentAction::View {
        attachment_id: 9876,
        projection: ProjectionArgs::default(),
    }
}

async fn run(
    action: &AttachmentAction,
    format: OutputFormat,
    config_path: &std::path::Path,
) -> (String, String, i32) {
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        action,
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path.to_path_buf())),
        &mut io.writers(),
    )
    .await;
    let exit = result.map_or_else(|e| e.exit_code(), |()| 0);
    (io.out_str().to_string(), io.err_str().to_string(), exit)
}

#[tokio::test]
async fn attachment_view_default_bytes() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_attachment(&mock).await;
    let version = crate::output::SCHEMA_VERSION;

    let (json, _, _) = run(&view_action(), OutputFormat::Json, &config_path).await;
    let expected = format!(
        r#"{{
  "schema_version": "{version}",
  "data": {{
    "id": 9876,
    "bug_id": 42,
    "file_name": "patch.diff",
    "summary": "Fix",
    "content_type": null,
    "creator": null,
    "creation_time": null,
    "last_change_time": null,
    "size": 3,
    "is_obsolete": null,
    "is_private": null,
    "is_patch": null,
    "flags": []
  }}
}}
"#
    );
    assert_eq!(json, expected);

    let (ndjson, _, _) = run(&view_action(), OutputFormat::Ndjson, &config_path).await;
    assert_eq!(
        ndjson,
        concat!(
            r#"{"id":9876,"bug_id":42,"file_name":"patch.diff","summary":"Fix","content_type":null,"creator":null,"creation_time":null,"last_change_time":null,"size":3,"is_obsolete":null,"is_private":null,"is_patch":null,"flags":[]}"#,
            "\n"
        )
    );
}

fn view_selecting(fields: Option<&str>, exclude_fields: Option<&str>) -> AttachmentAction {
    AttachmentAction::View {
        attachment_id: 9876,
        projection: ProjectionArgs {
            fields: fields.map(Into::into),
            exclude_fields: exclude_fields.map(Into::into),
        },
    }
}

#[tokio::test]
async fn attachment_view_projects_json_and_ndjson_without_data() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_attachment(&mock).await;
    for (fields, exclude, expected) in [
        (
            "file_name,size,id",
            Some("id"),
            serde_json::json!({"file_name": "patch.diff", "size": 3}),
        ),
        ("id,data", None, serde_json::json!({"id": 9876})),
        ("data", None, serde_json::json!({})),
    ] {
        let action = view_selecting(Some(fields), exclude);
        let (json, err, exit) = run(&action, OutputFormat::Json, &config_path).await;
        assert_eq!((exit, err.as_str()), (0, ""));
        assert_eq!(crate::test_helpers::json_envelope_data(&json), expected);
        let (ndjson, _, _) = run(&action, OutputFormat::Ndjson, &config_path).await;
        assert_eq!(ndjson.lines().count(), 1);
        let line: Option<serde_json::Value> = serde_json::from_str(&ndjson).ok();
        assert_eq!(line, Some(expected));
    }
}

#[tokio::test]
async fn attachment_view_rejects_bad_selection_before_any_request() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for (fields, exclude) in [
        (Some("nope"), None),
        (None, Some("nope")),
        (Some("id"), Some("id")),
    ] {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let action = view_selecting(fields, exclude);
            let (out, _, exit) = run(&action, format, &config_path).await;
            assert_eq!((exit, out.as_str()), (7, ""));
        }
    }
    assert_eq!(mock.received_requests().await.map(|r| r.len()), Some(0));
}

#[tokio::test]
async fn attachment_view_table_warns_and_ignores_selection() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_attachment(&mock).await;
    let (plain, _, _) = run(&view_action(), OutputFormat::Table, &config_path).await;
    let selected = view_selecting(Some("id"), None);
    let (out, err, exit) = run(&selected, OutputFormat::Table, &config_path).await;
    assert_eq!((exit, out), (0, plain));
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(err.contains("ignoring for table output"));
}

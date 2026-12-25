#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::{ProjectionArgs, ServerAction};
use crate::test_helpers::setup_isolated_env;
use crate::types::OutputFormat;

#[tokio::test]
async fn server_info_returns_version_and_extensions() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.0.4"})),
        )
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"extensions": {}})),
        )
        .mount(&mock)
        .await;

    let mut __io = crate::test_helpers::CapturedIo::new();

    let result = super::execute(
        &ServerAction::Info {
            projection: ProjectionArgs::default(),
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;

    let output = __io.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["version"], "5.0.4");
}

#[tokio::test]
async fn server_capabilities_outputs_documented_shape() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.0.4"})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/field/bug/bug%5Fstatus"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "fields": [{"name": "bug_status", "values": [
                {"name": "NEW", "can_change_to": [{"name": "ASSIGNED"}]}
            ]}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/field/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"fields": []})))
        .mount(&mock)
        .await;

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &ServerAction::Capabilities {
            projection: ProjectionArgs::default(),
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;

    let output = __io.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["version"], "5.0.4");
    assert_eq!(parsed["api_modes"][0], "rest");
    assert_eq!(parsed["status_transitions"][0]["from"], "NEW");
    assert!(parsed
        .as_object()
        .unwrap()
        .contains_key("max_attachment_size"));
    assert_eq!(parsed["supports_comments"], true);
}

#[tokio::test]
async fn server_info_http_500_returns_error() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(ResponseTemplate::new(500).set_body_string("Internal Server Error"))
        .mount(&mock)
        .await;

    let result = super::execute(
        &ServerAction::Info {
            projection: ProjectionArgs::default(),
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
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

// ── --fields / --exclude-fields (#1467) ──────────────────────────────

async fn mount_server(mock: &wiremock::MockServer) {
    for (route, body) in [
        ("/rest/version", serde_json::json!({"version": "5.0.4"})),
        (
            "/rest/extensions",
            serde_json::json!({"extensions": {"Voting": {"version": "1.0"}}}),
        ),
        (
            "/rest/field/bug/bug%5Fstatus",
            serde_json::json!({"fields": [{"name": "bug_status", "values": [
                {"name": "NEW", "can_change_to": [{"name": "ASSIGNED"}]}
            ]}]}),
        ),
        ("/rest/field/bug", serde_json::json!({"fields": []})),
    ] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(mock)
            .await;
    }
}

fn info(fields: Option<&str>, exclude_fields: Option<&str>) -> ServerAction {
    ServerAction::Info {
        projection: ProjectionArgs {
            fields: fields.map(Into::into),
            exclude_fields: exclude_fields.map(Into::into),
        },
    }
}

fn capabilities(fields: Option<&str>, exclude_fields: Option<&str>) -> ServerAction {
    ServerAction::Capabilities {
        projection: ProjectionArgs {
            fields: fields.map(Into::into),
            exclude_fields: exclude_fields.map(Into::into),
        },
    }
}

async fn run(
    action: &ServerAction,
    format: OutputFormat,
    config_path: &std::path::Path,
) -> (String, String, i32) {
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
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
async fn server_default_bytes() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_server(&mock).await;
    for (action, expected) in [
        (
            info(None, None),
            r#"{"version":"5.0.4","extensions":{"Voting":{"version":"1.0"}}}"#,
        ),
        (
            capabilities(None, None),
            r#"{"version":"5.0.4","api_modes":["rest"],"auth_modes":["api_key"],"max_attachment_size":null,"status_transitions":[{"from":"NEW","can_change_to":["ASSIGNED"]}],"flag_types":null,"custom_fields":[],"supports_comments":true,"supports_attachments":true,"supports_history":true,"supports_flag_requests":true}"#,
        ),
    ] {
        let (ndjson, _, _) = run(&action, OutputFormat::Ndjson, &config_path).await;
        assert_eq!(ndjson, format!("{expected}\n"));
        let (json, _, _) = run(&action, OutputFormat::Json, &config_path).await;
        let version = crate::output::SCHEMA_VERSION;
        let envelope: serde_json::Value = serde_json::from_str(&format!(
            r#"{{"schema_version":"{version}","data":{expected}}}"#
        ))
        .unwrap();
        assert_eq!(json, format!("{envelope:#}\n"));
    }
}

#[tokio::test]
async fn server_selection_projects_json_and_ndjson() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_server(&mock).await;
    for (action, expected) in [
        (
            info(Some("version,extensions"), Some("version")),
            serde_json::json!({"extensions": {"Voting": {"version": "1.0"}}}),
        ),
        (
            info(None, Some("extensions")),
            serde_json::json!({"version": "5.0.4"}),
        ),
        (
            capabilities(Some("status_transitions,max_attachment_size"), None),
            serde_json::json!({
                "max_attachment_size": null,
                "status_transitions": [{"from": "NEW", "can_change_to": ["ASSIGNED"]}]
            }),
        ),
    ] {
        let (json, err, exit) = run(&action, OutputFormat::Json, &config_path).await;
        assert_eq!((exit, err.as_str()), (0, ""));
        assert_eq!(crate::test_helpers::json_envelope_data(&json), expected);
        let (ndjson, _, _) = run(&action, OutputFormat::Ndjson, &config_path).await;
        assert_eq!(ndjson.lines().count(), 1);
        let line: serde_json::Value = serde_json::from_str(&ndjson).unwrap();
        assert_eq!(line, expected);
    }
}

#[tokio::test]
async fn server_rejects_bad_selection_before_any_request() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for action in [
        info(Some("nope"), None),
        info(None, Some("version,extensions")),
        capabilities(None, Some("nope")),
        // Only top-level keys are selectable.
        capabilities(Some("from"), None),
        capabilities(Some("version"), Some("version")),
    ] {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let (out, _, exit) = run(&action, format, &config_path).await;
            assert_eq!((exit, out.as_str()), (7, ""));
        }
    }
    assert_eq!(mock.received_requests().await.map(|r| r.len()), Some(0));
}

#[tokio::test]
async fn server_table_warns_and_ignores_selection() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_server(&mock).await;
    for (plain, selected) in [
        (info(None, None), info(Some("version"), None)),
        (
            capabilities(None, None),
            capabilities(Some("version"), None),
        ),
    ] {
        let (plain, _, _) = run(&plain, OutputFormat::Table, &config_path).await;
        let (out, err, exit) = run(&selected, OutputFormat::Table, &config_path).await;
        assert_eq!((exit, out), (0, plain));
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(err.contains("ignoring for table output"));
    }
}

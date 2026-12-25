use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::ProjectionArgs;
use crate::error::BzrError;
use crate::test_helpers::setup_isolated_env;
use crate::types::OutputFormat;

#[tokio::test]
async fn whoami_returns_user_info() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1,
            "name": "admin@test.com",
            "real_name": "Admin User"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let mut __io = crate::test_helpers::CapturedIo::new();

    let result = super::execute(
        &ProjectionArgs::default(),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;

    let output = __io.out_str().to_string();
    assert!(result.is_ok());
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 1);
    assert_eq!(parsed["name"], "admin@test.com");
    assert_eq!(parsed["real_name"], "Admin User");
    // Connection metadata composed locally, not from the server body.
    assert_eq!(parsed["server_name"], "test");
    assert_eq!(parsed["auth_mode"], "api_key");
}

#[tokio::test]
async fn whoami_http_500_returns_error() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(500).set_body_string("Internal Server Error"))
        .expect(1)
        .mount(&mock)
        .await;

    let result = super::execute(
        &ProjectionArgs::default(),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(
        matches!(result.as_ref().map_err(BzrError::underlying), Err(BzrError::HttpStatus { status: 500, .. })),
        "expected the mounted plain-text HTTP 500 to surface as BzrError::HttpStatus, got: {result:?}"
    );
}

// ── --fields / --exclude-fields (#1467) ──────────────────────────────

async fn mount_whoami(mock: &wiremock::MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1, "name": "admin@test.com", "real_name": "Admin User"
        })))
        .mount(mock)
        .await;
}

fn select(fields: Option<&str>, exclude_fields: Option<&str>) -> ProjectionArgs {
    ProjectionArgs {
        fields: fields.map(Into::into),
        exclude_fields: exclude_fields.map(Into::into),
    }
}

async fn run(
    projection: &ProjectionArgs,
    format: OutputFormat,
    config_path: &std::path::Path,
) -> (String, String, i32) {
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        projection,
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path.to_path_buf())),
        &mut io.writers(),
    )
    .await;
    let exit = result.map_or_else(|e| e.exit_code(), |()| 0);
    (io.out_str().to_string(), io.err_str().to_string(), exit)
}

#[tokio::test]
async fn whoami_default_bytes() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_whoami(&mock).await;
    let version = crate::output::SCHEMA_VERSION;
    let all = ProjectionArgs::default();

    let (json, _, _) = run(&all, OutputFormat::Json, &config_path).await;
    let expected = format!(
        r#"{{
  "schema_version": "{version}",
  "data": {{
    "id": 1,
    "name": "admin@test.com",
    "real_name": "Admin User",
    "login": null,
    "server_name": "test",
    "auth_mode": "api_key"
  }}
}}
"#
    );
    assert_eq!(json, expected);

    let (ndjson, _, _) = run(&all, OutputFormat::Ndjson, &config_path).await;
    assert_eq!(
        ndjson,
        concat!(
            r#"{"id":1,"name":"admin@test.com","real_name":"Admin User","login":null,"server_name":"test","auth_mode":"api_key"}"#,
            "\n"
        )
    );
}

#[tokio::test]
async fn whoami_selection_projects_json_and_ndjson() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_whoami(&mock).await;
    for (projection, expected) in [
        (
            select(Some("auth_mode,name,id"), Some("id")),
            serde_json::json!({"name": "admin@test.com", "auth_mode": "api_key"}),
        ),
        (
            select(None, Some("id,name,real_name,auth_mode")),
            serde_json::json!({"login": null, "server_name": "test"}),
        ),
    ] {
        let (json, err, exit) = run(&projection, OutputFormat::Json, &config_path).await;
        assert_eq!((exit, err.as_str()), (0, ""));
        assert_eq!(crate::test_helpers::json_envelope_data(&json), expected);
        let (ndjson, _, _) = run(&projection, OutputFormat::Ndjson, &config_path).await;
        assert_eq!(ndjson.lines().count(), 1);
        let line: Option<serde_json::Value> = serde_json::from_str(&ndjson).ok();
        assert_eq!(line, Some(expected));
    }
}

#[tokio::test]
async fn whoami_rejects_bad_selection_before_any_request() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for projection in [
        select(Some("identity"), None),
        select(None, Some("nope")),
        select(Some("id"), Some("id")),
    ] {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let (out, _, exit) = run(&projection, format, &config_path).await;
            assert_eq!((exit, out.as_str()), (7, ""));
        }
    }
    assert_eq!(mock.received_requests().await.map(|r| r.len()), Some(0));
}

#[tokio::test]
async fn whoami_table_warns_and_ignores_selection() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_whoami(&mock).await;
    let all = ProjectionArgs::default();
    let (plain, _, _) = run(&all, OutputFormat::Table, &config_path).await;
    let (out, err, exit) = run(&select(Some("id"), None), OutputFormat::Table, &config_path).await;
    assert_eq!((exit, out), (0, plain));
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(err.contains("ignoring for table output"));
}

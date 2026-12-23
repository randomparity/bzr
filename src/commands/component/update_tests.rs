#![expect(clippy::unwrap_used)]

use super::{build_update_input, UpdateArgs};
use crate::cli::ComponentAction;
use crate::types::OutputFormat;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn args<'a>(
    description: Option<&'a str>,
    default_assignee: Option<&'a str>,
    is_active: Option<bool>,
) -> UpdateArgs<'a> {
    UpdateArgs {
        from_json: None,
        product: Some("Widget"),
        component: Some("Core"),
        description,
        default_assignee,
        is_active,
    }
}

#[test]
fn update_requires_one_mutable_field() {
    let error = build_update_input(&args(None, None, None)).unwrap_err();
    assert!(error.to_string().contains("no fields to update"));
}

#[test]
fn update_allows_false_active_value() {
    assert!(build_update_input(&args(None, None, Some(false))).is_ok());
}

#[test]
fn update_rejects_blank_target() {
    let mut input = args(Some("changed"), None, None);
    input.component = Some(" ");
    let error = build_update_input(&input).unwrap_err();
    assert!(error.to_string().contains("--component must not be empty"));
}

fn action() -> ComponentAction {
    ComponentAction::Update {
        from_json: None,
        product: Some("Widget".into()),
        component: Some("Core".into()),
        description: Some("Updated description".into()),
        default_assignee: Some("owner@example.test".into()),
        is_active: Some(false),
    }
}

#[tokio::test]
async fn component_update_dry_run_does_not_connect() {
    let mut io = crate::test_helpers::CapturedIo::new();
    crate::commands::component::execute(
        &action(),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_dry_run(true),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let output = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(output["resource"], "component");
    assert_eq!(output["action"], "dry-run");
    assert_eq!(output["changes"]["is_active"], false);
}

#[tokio::test]
async fn component_update_rejects_login_tokens_before_xmlrpc_dispatch() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        &format!(
            "default_server = \"token\"\n\n[servers.token]\nurl = \"{}\"\ntoken = \"login-token\"\n",
            mock.uri()
        ),
    );
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let mut io = crate::test_helpers::CapturedIo::new();
    let error = crate::commands::component::execute(
        &action(),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await
    .unwrap_err();

    assert_eq!(error.exit_code(), 9);
    assert!(error.to_string().contains("requires an API key"));
}

#[tokio::test]
async fn component_update_uses_capability_gated_xmlrpc_dispatch() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        &format!(
            "default_server = \"rhbz\"\n\n[servers.rhbz]\nurl = \"{}\"\napi_key = \"test-key\"\nemail = \"test@example.com\"\n",
            mock.uri()
        ),
    );
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": true})))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"extensions": {"RedHat": {}}})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains("<methodName>Component.update</methodName>"))
        .and(body_string_contains("<boolean>0</boolean>"))
        .and(body_string_contains("<name>is_active</name>"))
        .and(body_string_contains("<string>updated</string>"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"<?xml version="1.0"?><methodResponse><params><param><value><struct/></value></param></params></methodResponse>"#,
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let mut io = crate::test_helpers::CapturedIo::new();
    crate::commands::component::execute(
        &json_action(
            &tmp,
            r#"{"product":"Widget","component":"Core","description":"updated","is_active":false}"#,
        ),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let output = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(output["action"], "updated");
    assert_eq!(output["component"], "Core");
    let requests = mock.received_requests().await.unwrap();
    let request = requests
        .iter()
        .find(|request| request.method == "POST")
        .unwrap();
    let body = std::str::from_utf8(&request.body).unwrap();
    assert!(!body.contains("<name>default_assignee</name>"));
}

fn write_json_file(tmp: &tempfile::TempDir, json: &str) -> String {
    let file = tmp.path().join("update.json");
    std::fs::write(&file, json).unwrap();
    file.to_str().unwrap().into()
}

fn json_args(file: &str) -> UpdateArgs<'_> {
    UpdateArgs {
        from_json: Some(file),
        product: None,
        component: None,
        description: None,
        default_assignee: None,
        is_active: None,
    }
}

fn json_action(tmp: &tempfile::TempDir, json: &str) -> ComponentAction {
    ComponentAction::Update {
        from_json: Some(write_json_file(tmp, json)),
        product: None,
        component: None,
        description: None,
        default_assignee: None,
        is_active: None,
    }
}

#[test]
fn component_update_json_targets_accept_independent_and_matching_sources() {
    let tmp = tempfile::tempdir().unwrap();
    for (json, product, component) in [
        (
            r#"{"product":"P","component":"C","is_active":false}"#,
            None,
            None,
        ),
        (r#"{"component":"C","is_active":false}"#, Some("P"), None),
        (r#"{"product":"P","is_active":false}"#, None, Some("C")),
        (
            r#"{"product":"P","component":"C","is_active":false}"#,
            Some("P"),
            Some("C"),
        ),
        (
            r#"{"product":null,"component":null,"is_active":false}"#,
            Some("P"),
            Some("C"),
        ),
    ] {
        let file = write_json_file(&tmp, json);
        let mut args = json_args(&file);
        args.product = product;
        args.component = component;
        let input = build_update_input(&args).unwrap();
        assert_eq!(input.product, "P");
        assert_eq!(input.component, "C");
        assert_eq!(input.is_active, Some(false));
    }
}

#[test]
fn component_update_json_rejects_missing_blank_and_conflicting_targets() {
    let tmp = tempfile::tempdir().unwrap();
    for (json, product, component, message) in [
        (
            r#"{"component":"C","is_active":false}"#,
            None,
            None,
            "'product' is required",
        ),
        (
            r#"{"product":"P","is_active":false}"#,
            None,
            None,
            "'component' is required",
        ),
        (
            r#"{"product":" ","component":"C","is_active":false}"#,
            None,
            None,
            "must not be empty",
        ),
        (
            r#"{"product":"P","component":" ","is_active":false}"#,
            None,
            None,
            "must not be empty",
        ),
        (
            r#"{"product":"P","component":"C","is_active":false}"#,
            Some("other"),
            None,
            "--product conflicts",
        ),
        (
            r#"{"product":"P","component":"C","is_active":false}"#,
            None,
            Some("other"),
            "--component conflicts",
        ),
        (
            r#"{"product":"P","component":"C"}"#,
            None,
            None,
            "no fields to update",
        ),
        (
            r#"{"product":"P","component":"C","is_active":null}"#,
            None,
            None,
            "no fields to update",
        ),
    ] {
        let file = write_json_file(&tmp, json);
        let mut args = json_args(&file);
        args.product = product;
        args.component = component;
        let error = build_update_input(&args).unwrap_err();
        assert_eq!(error.exit_code(), 7, "{json}");
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn component_update_blank_cli_targets_keep_structured_flag_fields() {
    for (product, component, field) in [(" ", "C", "--product"), ("P", "\t", "--component")] {
        let mut input = args(None, None, Some(false));
        input.product = Some(product);
        input.component = Some(component);
        let error = build_update_input(&input).unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert_eq!(error.structured_detail()["field"], field);
    }
}

#[test]
fn component_update_json_editable_overlays_preserve_false_and_omission() {
    let tmp = tempfile::tempdir().unwrap();
    for (json_active, cli_active, expected) in [
        (Some(true), Some(false), Some(false)),
        (Some(false), Some(true), Some(true)),
        (Some(false), None, Some(false)),
        (None, None, None),
    ] {
        let json = serde_json::json!({
            "product":"P", "component":"C", "description":"json",
            "default_assignee":"json@example.test",
            "is_active":json_active
        });
        let file = write_json_file(&tmp, &json.to_string());
        let mut args = json_args(&file);
        args.is_active = cli_active;
        args.description = Some("");
        args.default_assignee = Some("cli@example.test");
        let input = build_update_input(&args).unwrap();
        assert_eq!(input.description.as_deref(), Some(""));
        assert_eq!(input.default_assignee.as_deref(), Some("cli@example.test"));
        assert_eq!(input.is_active, expected);
    }
}

#[test]
fn component_update_json_rejects_invalid_payload_and_missing_file() {
    let tmp = tempfile::tempdir().unwrap();
    for json in [
        "{",
        "[]",
        "null",
        "42",
        r#"{"unknown":true}"#,
        r#"{"is_active":"false"}"#,
        r#"{"product":1}"#,
        r#"{"component":false}"#,
        r#"{"description":false}"#,
        r#"{"default_assignee":false}"#,
    ] {
        let file = write_json_file(&tmp, json);
        let error = build_update_input(&json_args(&file)).unwrap_err();
        assert_eq!(error.exit_code(), 7, "{json}");
        assert!(error.to_string().contains("--from-json"), "{error}");
    }
    let missing = tmp.path().join("absent.json");
    let error = build_update_input(&json_args(missing.to_str().unwrap())).unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("could not be read"));
}

#[tokio::test]
async fn component_update_json_dry_run_and_validation_precede_config() {
    let (tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    for dry_run in [false, true] {
        let mut io = crate::test_helpers::CapturedIo::new();
        let context = crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config.clone()))
        .with_dry_run(dry_run);
        for json in [
            "{",
            r#"{"product":"P","component":"C"}"#,
            r#"{"is_active":false}"#,
        ] {
            let error = crate::commands::component::execute(
                &json_action(&tmp, json),
                &context,
                &mut io.writers(),
            )
            .await
            .unwrap_err();
            assert_eq!(error.exit_code(), 7, "{error}");
        }
    }
    let mut io = crate::test_helpers::CapturedIo::new();
    crate::commands::component::execute(
        &json_action(&tmp, r#"{"product":"P","component":"C","is_active":false}"#),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config))
            .with_dry_run(true),
        &mut io.writers(),
    )
    .await
    .unwrap();
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["product"], "P");
    assert_eq!(data["component"], "C");
    assert_eq!(
        data["changes"],
        serde_json::json!({
            "description":null,"default_assignee":null,"is_active":false
        })
    );
}

#[tokio::test]
async fn component_update_json_stock_capability_refuses_dispatch() {
    let (mock, tmp, config) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"extensions":{}})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;
    let mut io = crate::test_helpers::CapturedIo::new();
    let error = crate::commands::component::execute(
        &json_action(&tmp, r#"{"product":"P","component":"C","is_active":false}"#),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config)),
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.exit_code(), 15);
    assert!(error.to_string().contains("RedHat"));
}

#[test]
fn component_update_input_schema_tracks_typed_parser_fields() {
    let input = super::JsonUpdateComponent {
        product: Some("P".into()),
        component: Some("C".into()),
        description: Some("D".into()),
        default_assignee: Some("owner@example.test".into()),
        is_active: Some(false),
    };
    let value = serde_json::to_value(&input).unwrap();
    let parsed: super::JsonUpdateComponent = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(parsed.is_active, Some(false));
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schemas/component-update-input.json")).unwrap();
    assert_eq!(
        value.as_object().unwrap().keys().collect::<Vec<_>>(),
        schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>()
    );
    let tmp = tempfile::tempdir().unwrap();
    let file = write_json_file(&tmp, &value.to_string());
    let resolved = build_update_input(&json_args(&file)).unwrap();
    assert_eq!(resolved.description.as_deref(), Some("D"));
    assert_eq!(
        resolved.default_assignee.as_deref(),
        Some("owner@example.test")
    );
}

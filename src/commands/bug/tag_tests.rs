#![expect(clippy::unwrap_used)]

use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::{BugAction, TagArgs};
use crate::test_helpers::setup_isolated_env;
use crate::types::{ApiMode, OutputFormat};

#[tokio::test]
async fn bug_tag_uses_xmlrpc_and_reports_requested_changes() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let response = r#"<?xml version="1.0"?><methodResponse><params><param><value><struct/></value></param></params></methodResponse>"#;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains(
            "<methodName>Bug.update_tags</methodName>",
        ))
        .and(body_string_contains("<name>add</name>"))
        .and(body_string_contains("triage"))
        .and(body_string_contains("<name>remove</name>"))
        .and(body_string_contains("stale"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(response, "text/xml"))
        .expect(1)
        .mount(&mock)
        .await;

    let action = BugAction::Tag(TagArgs {
        id: 42,
        add: vec!["triage".into()],
        remove: vec!["stale".into()],
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Json,
            Some(ApiMode::XmlRpc),
        )
        .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "bug tag failed: {result:?}");
    let output: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(output["bug_id"], 42);
    assert_eq!(output["added"], serde_json::json!(["triage"]));
    assert_eq!(output["removed"], serde_json::json!(["stale"]));
}

#[tokio::test]
async fn bug_tag_without_changes_is_rejected_before_connecting() {
    let action = BugAction::Tag(TagArgs {
        id: 42,
        add: vec![],
        remove: vec![],
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None),
        &mut io.writers(),
    )
    .await;

    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("no bug tag changes"));
}

#[tokio::test]
async fn bug_tag_rejects_login_tokens_before_xmlrpc_dispatch() {
    let mock = wiremock::MockServer::start().await;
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

    let action = BugAction::Tag(TagArgs {
        id: 42,
        add: vec!["triage".into()],
        remove: vec![],
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;

    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 9);
    assert!(error.to_string().contains("requires an API key"));
}

async fn run_offline(
    tag: TagArgs,
    format: OutputFormat,
    dry_run: bool,
) -> (crate::error::Result<()>, String) {
    let (_tmp, config_path) = crate::test_helpers::setup_empty_isolated_env();
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &BugAction::Tag(tag),
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path))
            .with_dry_run(dry_run),
        &mut io.writers(),
    )
    .await;
    (result, io.out_str().to_string())
}

#[tokio::test]
async fn bug_tag_dry_run_previews_without_a_server() {
    let tag = || TagArgs {
        id: 42,
        add: vec!["triage".into(), "a\u{1b}b".into()],
        remove: vec!["stale".into()],
    };
    let (result, out) = run_offline(tag(), OutputFormat::Json, true).await;
    result.unwrap();
    assert_eq!(
        crate::test_helpers::json_envelope_data(&out),
        serde_json::json!({
            "resource": "bug",
            "action": "dry-run",
            "ids": [42],
            "changes": {"add": ["triage", "a\u{1b}b"], "remove": ["stale"]},
        })
    );
    let (result, out) = run_offline(tag(), OutputFormat::Table, true).await;
    result.unwrap();
    assert_eq!(
        out,
        "Would update tags on bug #42: add triage, a\\u{1b}b; remove stale\n"
    );
}

#[tokio::test]
async fn bug_tag_rejects_invalid_input_offline_in_both_modes() {
    for dry_run in [false, true] {
        for (id, add, expected) in [
            (42, vec![], "no bug tag changes"),
            (u64::MAX, vec!["triage".into()], "outside the XML-RPC"),
        ] {
            let tag = TagArgs {
                id,
                add,
                remove: vec![],
            };
            let (result, out) = run_offline(tag, OutputFormat::Json, dry_run).await;
            let error = result.unwrap_err();
            assert_eq!(error.exit_code(), 7);
            assert!(error.to_string().contains(expected), "{error}");
            assert_eq!(out, "");
        }
    }
}

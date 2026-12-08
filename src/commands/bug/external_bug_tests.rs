#![expect(clippy::unwrap_used)]

use crate::cli::{
    AddExternalBugArgs, ExternalBugAction, ExternalBugArgs, RemoveExternalBugArgs,
    UpdateExternalBugArgs,
};
use crate::types::OutputFormat;

#[tokio::test]
async fn external_bug_rejects_empty_external_id_before_connecting() {
    let action = crate::cli::BugAction::ExternalBug(ExternalBugArgs {
        action: ExternalBugAction::Remove(RemoveExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "  ".into(),
        }),
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let error = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None),
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("--external-id"));
}

#[tokio::test]
async fn external_bug_rejects_login_tokens_before_xmlrpc_dispatch() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        &format!("default_server = \"token\"\n\n[servers.token]\nurl = \"{}\"\ntoken = \"login-token\"\n", mock.uri()),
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
    let action = crate::cli::BugAction::ExternalBug(ExternalBugArgs {
        action: ExternalBugAction::Remove(RemoveExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "EXT-1".into(),
        }),
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let error = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.exit_code(), 9);
    assert!(error.to_string().contains("requires an API key"));
}

async fn dry_run_output(
    action: ExternalBugAction,
    format: OutputFormat,
    config_path: Option<std::path::PathBuf>,
) -> String {
    let mut io = crate::test_helpers::CapturedIo::new();
    crate::commands::bug::execute(
        &crate::cli::BugAction::ExternalBug(ExternalBugArgs { action }),
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(config_path)
            .with_dry_run(true),
        &mut io.writers(),
    )
    .await
    .unwrap();
    io.out_str().to_owned()
}

fn add_action(id: u64, tracker: u64, external_id: &str, text: &str) -> ExternalBugAction {
    ExternalBugAction::Add(AddExternalBugArgs {
        id,
        tracker,
        external_id: external_id.into(),
        status: "NEW".into(),
        description: text.into(),
    })
}

fn remove_action() -> ExternalBugAction {
    ExternalBugAction::Remove(RemoveExternalBugArgs {
        id: 42,
        tracker: 7,
        external_id: "EXT-1".into(),
    })
}

#[tokio::test]
async fn external_bug_dry_run_emits_typed_preview_for_each_verb() {
    let cases = [
        (
            add_action(42, 7, "EXT-1", "created"),
            serde_json::json!({"operation": "add", "tracker_id": 7, "external_id": "EXT-1",
                "status": "NEW", "description": "created"}),
        ),
        (
            ExternalBugAction::Update(UpdateExternalBugArgs {
                id: 42,
                tracker: 7,
                external_id: "EXT-1".into(),
                status: "ASSIGNED".into(),
                description: "updated".into(),
            }),
            serde_json::json!({"operation": "update", "tracker_id": 7, "external_id": "EXT-1",
                "status": "ASSIGNED", "description": "updated"}),
        ),
        (
            remove_action(),
            serde_json::json!({"operation": "remove", "tracker_id": 7, "external_id": "EXT-1"}),
        ),
    ];
    for (action, changes) in cases {
        let raw = dry_run_output(action, OutputFormat::Json, None).await;
        assert_eq!(
            crate::test_helpers::json_envelope_data(&raw),
            serde_json::json!({"resource": "external_bug", "action": "dry-run", "ids": [42],
                "changes": changes})
        );
    }
}

#[tokio::test]
async fn external_bug_dry_run_ndjson_is_one_bare_record() {
    let raw = dry_run_output(remove_action(), OutputFormat::Ndjson, None).await;
    let lines: Vec<&str> = raw.lines().collect();
    assert_eq!(lines.len(), 1, "expected one NDJSON record, got {raw:?}");
    let record: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(
        record,
        serde_json::json!({"resource": "external_bug", "action": "dry-run", "ids": [42],
            "changes": {"operation": "remove", "tracker_id": 7, "external_id": "EXT-1"}})
    );
}

#[tokio::test]
async fn external_bug_dry_run_table_message_is_unchanged() {
    let raw = dry_run_output(remove_action(), OutputFormat::Table, None).await;
    assert_eq!(raw, "Would mutate an external bug link\n");
}

#[tokio::test]
async fn external_bug_dry_run_preserves_text_and_id_bounds() {
    let text = "  caf\u{e9} \"ready\"  ";
    for (id, tracker) in [(0, 1), (u64::MAX, u64::MAX)] {
        let raw = dry_run_output(
            add_action(id, tracker, " 00042 ", text),
            OutputFormat::Json,
            None,
        )
        .await;
        let data = crate::test_helpers::json_envelope_data(&raw);
        assert_eq!(data["ids"][0].as_u64(), Some(id));
        assert_eq!(data["changes"]["tracker_id"].as_u64(), Some(tracker));
        assert_eq!(data["changes"]["external_id"], " 00042 ");
        assert_eq!(data["changes"]["description"], text);
    }
}

#[tokio::test]
async fn external_bug_dry_run_does_not_resolve_credentials() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        "default_server = \"rhbz\"\n\n[servers.rhbz]\nurl = \"http://127.0.0.1:1\"\n\
         api_key_env = \"BZR_TEST_1083_UNSET_KEY\"\n",
    );
    let raw = dry_run_output(remove_action(), OutputFormat::Json, Some(config_path)).await;
    assert_eq!(
        crate::test_helpers::json_envelope_data(&raw)["action"],
        "dry-run"
    );
}

#[tokio::test]
async fn external_bug_mutations_call_the_advertised_xmlrpc_extension() {
    use wiremock::matchers::{body_string_contains, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        &format!("default_server = \"rhbz\"\n\n[servers.rhbz]\nurl = \"{}\"\napi_key = \"test-key\"\nemail = \"test@example.com\"\n", mock.uri()),
    );
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version":"5.1.2"})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result":true})))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"extensions":{"ExternalBugs":{}}})),
        )
        .mount(&mock)
        .await;
    for method_name in [
        "ExternalBugs.add_external_bug",
        "ExternalBugs.update_external_bug",
        "ExternalBugs.remove_external_bug",
    ] {
        Mock::given(method("POST")).and(path("/xmlrpc.cgi")).and(body_string_contains(format!("<methodName>{method_name}</methodName>"))).respond_with(ResponseTemplate::new(200).set_body_string("<?xml version=\"1.0\"?><methodResponse><params><param><value><struct/></value></param></params></methodResponse>")).mount(&mock).await;
    }
    let actions = [
        ExternalBugAction::Add(AddExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "EXT-1".into(),
            status: "NEW".into(),
            description: "created".into(),
        }),
        ExternalBugAction::Update(UpdateExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "EXT-1".into(),
            status: "ASSIGNED".into(),
            description: "updated".into(),
        }),
        ExternalBugAction::Remove(RemoveExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "EXT-1".into(),
        }),
    ];
    for action in actions {
        let mut io = crate::test_helpers::CapturedIo::new();
        crate::commands::bug::execute(
            &crate::cli::BugAction::ExternalBug(ExternalBugArgs { action }),
            &crate::commands::runtime::invocation::CommandContext::new(
                None,
                OutputFormat::Json,
                None,
            )
            .with_config_path_override(Some(config_path.clone())),
            &mut io.writers(),
        )
        .await
        .unwrap();
        assert_eq!(
            crate::test_helpers::json_envelope_data(io.out_str())["resource"],
            "external_bug"
        );
    }
}

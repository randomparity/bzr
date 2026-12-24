#![expect(clippy::unwrap_used, clippy::panic)]

use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{build_update_params, JsonUpdateAttachment};
use crate::cli::{AttachmentAction, AttachmentUpdateArgs};
use crate::test_helpers::{setup_empty_isolated_env, setup_isolated_env};
use crate::types::OutputFormat;

#[tokio::test]
async fn attachment_update_succeeds() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/attachment/99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": [{"id": 99, "changes": {}}]
        })))
        .mount(&mock)
        .await;

    let action = AttachmentAction::Update(AttachmentUpdateArgs {
        from_json: None,
        id: Some(99),
        summary: Some("Updated summary".into()),
        file_name: None,
        content_type: None,
        obsolete: false,
        no_obsolete: false,
        patch: false,
        no_patch: false,
        private: false,
        no_private: false,
        flag: vec![],
    });
    let mut __io_a3 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io_a3.writers(),
    )
    .await;
    let output = __io_a3.out_str().to_string();
    assert!(result.is_ok());
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 99);
    assert_eq!(parsed["action"], "updated");
}

#[tokio::test]
async fn attachment_update_no_obsolete_sends_false() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // `--no-obsolete` resolves to is_obsolete: Some(false), which must reach
    // the body as an explicit `false` (not omitted).
    Mock::given(method("PUT"))
        .and(path("/rest/bug/attachment/7"))
        .and(body_string_contains("\"is_obsolete\":false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": [{"id": 7, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let action = AttachmentAction::Update(AttachmentUpdateArgs {
        from_json: None,
        id: Some(7),
        summary: None,
        file_name: None,
        content_type: None,
        obsolete: false,
        no_obsolete: true,
        patch: false,
        no_patch: false,
        private: false,
        no_private: false,
        flag: vec![],
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok(), "update --no-obsolete failed: {result:?}");
}

#[tokio::test]
async fn attachment_update_unset_bools_are_omitted() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    // With no bool flags the body must carry none of the tri-state keys, so the
    // server leaves those properties unchanged.
    Mock::given(method("PUT"))
        .and(path("/rest/bug/attachment/8"))
        .and(body_string_contains("\"summary\":\"only summary\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": [{"id": 8, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let action = AttachmentAction::Update(AttachmentUpdateArgs {
        from_json: None,
        id: Some(8),
        summary: Some("only summary".into()),
        file_name: None,
        content_type: None,
        obsolete: false,
        no_obsolete: false,
        patch: false,
        no_patch: false,
        private: false,
        no_private: false,
        flag: vec![],
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    // Confirm the request the mock matched carried no tri-state keys.
    let reqs = mock.received_requests().await.unwrap();
    let body = String::from_utf8_lossy(&reqs[0].body);
    assert!(!body.contains("is_obsolete"), "body: {body}");
    assert!(!body.contains("is_patch"), "body: {body}");
    assert!(!body.contains("is_private"), "body: {body}");
}

#[tokio::test]
async fn attachment_update_without_changes_is_rejected_before_put() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/attachment/8"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .expect(0)
        .mount(&mock)
        .await;

    let action = AttachmentAction::Update(AttachmentUpdateArgs {
        from_json: None,
        id: Some(8),
        summary: None,
        file_name: None,
        content_type: None,
        obsolete: false,
        no_obsolete: false,
        patch: false,
        no_patch: false,
        private: false,
        no_private: false,
        flag: vec![],
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;

    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7);
    let msg = err.to_string();
    assert!(
        msg.contains("no attachment fields to update"),
        "error should name the missing change: {msg}"
    );
    assert!(
        msg.contains("--summary") && msg.contains("--flag"),
        "error should suggest update flags: {msg}"
    );
}

#[tokio::test]
async fn attachment_update_invalid_flag_fails_before_connect() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let action = AttachmentAction::Update(AttachmentUpdateArgs {
        from_json: None,
        id: Some(8),
        summary: Some("new summary".into()),
        file_name: None,
        content_type: None,
        obsolete: false,
        no_obsolete: false,
        patch: false,
        no_patch: false,
        private: false,
        no_private: false,
        flag: vec!["review".into()],
    });

    let mut io = crate::test_helpers::CapturedIo::new();
    let err = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await
    .unwrap_err()
    .to_string();

    assert!(
        err.contains("flag") || err.contains("status"),
        "local flag parse error should win over config lookup, got: {err}"
    );
}

#[tokio::test]
async fn attachment_update_dry_run_previews_the_request_body() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let action = AttachmentAction::Update(AttachmentUpdateArgs {
        from_json: None,
        id: Some(7),
        summary: Some("new \u{1b}[31m".into()),
        file_name: Some("b.txt".into()),
        content_type: Some("text/plain".into()),
        obsolete: true,
        no_obsolete: false,
        patch: false,
        no_patch: true,
        private: true,
        no_private: false,
        flag: vec!["review+".into()],
    });
    let run = async |format| {
        let mut io = crate::test_helpers::CapturedIo::new();
        crate::commands::attachment::execute(
            &action,
            &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
                .with_config_path_override(Some(config_path.clone()))
                .with_dry_run(true),
            &mut io.writers(),
        )
        .await
        .unwrap();
        io.out_str().to_string()
    };

    assert_eq!(
        crate::test_helpers::json_envelope_data(&run(OutputFormat::Json).await),
        serde_json::json!({
            "resource": "attachment",
            "action": "dry-run",
            "ids": [7],
            "changes": {
                "summary": "new \u{1b}[31m",
                "file_name": "b.txt",
                "content_type": "text/plain",
                "is_obsolete": true,
                "is_patch": false,
                "is_private": true,
                "flags": [{"name": "review", "status": "+"}],
            },
        })
    );
    assert_eq!(
        run(OutputFormat::Table).await,
        "Would update attachment #7: summary=\"new \\u001b[31m\", file_name=\"b.txt\", \
         content_type=\"text/plain\", is_obsolete=true, is_patch=false, is_private=true, \
         flags=[{\"name\":\"review\",\"status\":\"+\"}]\n"
    );
}

/// Parse `attachment update` arguments as the binary does.
fn update_args(argv: &[&str]) -> AttachmentUpdateArgs {
    use clap::Parser as _;
    let argv = ["bzr", "attachment", "update"].iter().chain(argv);
    match crate::cli::Cli::try_parse_from(argv).unwrap().command {
        crate::cli::Commands::Attachment {
            action: AttachmentAction::Update(args),
        } => args,
        _ => panic!("expected attachment update"),
    }
}

/// Merge the options `argv` over the JSON object `json`, read from a file.
fn merge(json: &str, argv: &[&str]) -> crate::error::Result<(u64, serde_json::Value)> {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("update.json");
    std::fs::write(&file, json).unwrap();
    let args = update_args(&[&["--from-json", file.to_str().unwrap()], argv].concat());
    build_update_params(&args).map(|(id, params)| (id, serde_json::to_value(params).unwrap()))
}

const FULL_JSON: &str = r#"{"id":7,"summary":"json","file_name":"json.txt",
    "content_type":"text/json","is_obsolete":true,"is_patch":false,"is_private":true,
    "flags":["review?(qa@example.com)","other-"]}"#;

#[test]
fn attachment_update_each_option_alone_is_a_change() {
    for (option, body) in [
        (&["--summary", "s"][..], serde_json::json!({"summary": "s"})),
        (&["--file-name", "f"], serde_json::json!({"file_name": "f"})),
        (
            &["--content-type", "text/x"],
            serde_json::json!({"content_type": "text/x"}),
        ),
        (&["--obsolete"], serde_json::json!({"is_obsolete": true})),
        (
            &["--no-obsolete"],
            serde_json::json!({"is_obsolete": false}),
        ),
        (&["--patch"], serde_json::json!({"is_patch": true})),
        (&["--no-patch"], serde_json::json!({"is_patch": false})),
        (&["--private"], serde_json::json!({"is_private": true})),
        (&["--no-private"], serde_json::json!({"is_private": false})),
        (
            &["--flag", "review+"],
            serde_json::json!({"flags": [{"name": "review", "status": "+"}]}),
        ),
    ] {
        let args = update_args(&[&["7"], option].concat());
        let (id, params) = build_update_params(&args).unwrap();
        assert_eq!(id, 7);
        assert_eq!(serde_json::to_value(params).unwrap(), body, "{option:?}");

        let (_, replaced) = merge(FULL_JSON, option).unwrap();
        let mut expected = merge(FULL_JSON, &[]).unwrap().1;
        for (key, value) in body.as_object().unwrap() {
            expected[key] = value.clone();
        }
        assert_eq!(replaced, expected, "{option:?} over JSON");
    }
}

#[test]
fn attachment_update_json_supplies_target_and_every_field() {
    assert_eq!(
        merge(FULL_JSON, &[]).unwrap(),
        (
            7,
            serde_json::json!({
                "summary": "json",
                "file_name": "json.txt",
                "content_type": "text/json",
                "is_obsolete": true,
                "is_patch": false,
                "is_private": true,
                "flags": [
                    {"name": "review", "status": "?", "requestee": "qa@example.com"},
                    {"name": "other", "status": "-"},
                ],
            })
        )
    );
}

#[test]
fn attachment_update_json_sends_false_and_omits_absent_and_null() {
    for key in ["is_obsolete", "is_patch", "is_private"] {
        let (id, body) = merge(&format!(r#"{{"{key}":false}}"#), &["9"]).unwrap();
        assert_eq!(id, 9);
        assert_eq!(body, serde_json::json!({ key: false }));
    }
    let nulls = r#"{"id":null,"summary":"s","file_name":null,"content_type":null,
        "is_obsolete":null,"is_patch":null,"is_private":null,"flags":[]}"#;
    let (id, body) = merge(nulls, &["9"]).unwrap();
    assert_eq!(id, 9);
    assert_eq!(body, serde_json::json!({"summary": "s"}));
}

#[tokio::test]
async fn attachment_update_json_rejects_invalid_input_before_config() {
    let (tmp, config_path) = setup_empty_isolated_env();
    let file = tmp.path().join("update.json");
    let path = file.to_str().unwrap();
    for (json, argv, message) in [
        ("{", &[][..], "invalid JSON"),
        ("[]", &[], "expects a JSON object"),
        (r#"[{"id":1,"summary":"s"}]"#, &[], "expects a JSON object"),
        ("null", &[], "expects a JSON object"),
        (r#"{"id":1,"summary":"s","data":"x"}"#, &[], "unknown field"),
        (r#"{"id":"1","summary":"s"}"#, &[], "invalid type"),
        (r#"{"id":-1,"summary":"s"}"#, &[], "invalid value"),
        (r#"{"id":1,"summary":5}"#, &[], "invalid type"),
        (r#"{"id":1,"is_private":"false"}"#, &[], "invalid type"),
        (r#"{"id":1,"is_private":0}"#, &[], "invalid type"),
        (r#"{"id":1,"flags":"review+"}"#, &[], "invalid type"),
        (
            r#"{"id":1,"summary":"s","flags":null}"#,
            &[],
            "invalid type",
        ),
        (r#"{"id":1,"flags":["review"]}"#, &[], "invalid flag"),
        (r#"{"id":1}"#, &["--flag", "review"], "invalid flag"),
        (r#"{"summary":"s"}"#, &[], "requires a positional"),
        (r#"{"id":1,"summary":"s"}"#, &["2"], "cannot combine"),
        (r#"{"id":1,"summary":"s"}"#, &["1"], "cannot combine"),
        ("{}", &["1"], "no attachment fields to update"),
        (r#"{"id":1}"#, &[], "no attachment fields to update"),
        (
            r#"{"id":1,"summary":null,"flags":[]}"#,
            &[],
            "no attachment fields to update",
        ),
    ] {
        std::fs::write(&file, json).unwrap();
        let args = update_args(&[&["--from-json", path], argv].concat());
        let action = AttachmentAction::Update(args);
        for dry_run in [false, true] {
            let mut io = crate::test_helpers::CapturedIo::new();
            let error = crate::commands::attachment::execute(
                &action,
                &crate::commands::runtime::invocation::CommandContext::new(
                    None,
                    OutputFormat::Json,
                    None,
                )
                .with_config_path_override(Some(config_path.clone()))
                .with_dry_run(dry_run),
                &mut io.writers(),
            )
            .await
            .unwrap_err();
            assert_eq!(error.exit_code(), 7, "{json} {argv:?}: {error}");
            assert!(error.to_string().contains(message), "{json}: {error}");
            assert!(io.out_str().is_empty());
        }
    }
    let missing = tmp.path().join("missing.json");
    let args = update_args(&["--from-json", missing.to_str().unwrap()]);
    let error = build_update_params(&args).unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("could not be read"), "{error}");
}

#[test]
fn attachment_update_json_flag_error_redacts_the_requestee() {
    let error = merge(r#"{"id":1,"flags":["reviewX(qa@example.com)"]}"#, &[]).unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(!error.to_string().contains("qa@"), "{error}");
}

#[test]
fn attachment_update_input_schema_matches_the_parser() {
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../../schemas/attachment-update-input.json"
    ))
    .unwrap();
    let parsed = serde_json::to_value(JsonUpdateAttachment::default()).unwrap();
    let keys = |value: &serde_json::Value| -> std::collections::BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    };
    assert_eq!(keys(&schema["properties"]), keys(&parsed));

    let example: serde_json::Map<_, _> = schema["properties"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, property)| (key.clone(), property["examples"][0].clone()))
        .collect();
    let example = serde_json::Value::Object(example);
    let (id, body) = merge(&example.to_string(), &[]).unwrap();
    assert_eq!(id, example["id"]);
    let mut sent = keys(&body);
    sent.insert("id".into());
    assert_eq!(sent, keys(&parsed));
}

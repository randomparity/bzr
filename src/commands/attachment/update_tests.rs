#![expect(clippy::unwrap_used)]

use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, ResponseTemplate};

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
        id: 99,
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
        id: 7,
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
        id: 8,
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
        id: 8,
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
        id: 8,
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
        id: 7,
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

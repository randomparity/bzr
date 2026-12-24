#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::CommentAction;
use crate::test_helpers::setup_isolated_env;
use crate::types::OutputFormat;

#[tokio::test]
async fn comment_tag_add_updates_tags() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/100/tags"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!(["needinfo", "reviewed"])),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let action = CommentAction::Tag {
        comment_id: 100,
        add: vec!["needinfo".into()],
        remove: vec![],
    };
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::comment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "comment tag failed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(parsed["comment_id"], 100);
    assert_eq!(parsed["action"], "updated");
    assert_eq!(parsed["tags"], serde_json::json!(["needinfo", "reviewed"]));
}

#[tokio::test]
async fn comment_tag_without_changes_is_rejected_before_put() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/100/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .expect(0)
        .mount(&mock)
        .await;

    let action = CommentAction::Tag {
        comment_id: 100,
        add: vec![],
        remove: vec![],
    };
    let result = crate::commands::comment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;

    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7);
    let msg = err.to_string();
    assert!(
        msg.contains("no comment tag changes"),
        "error should name the missing change: {msg}"
    );
    assert!(
        msg.contains("--add") && msg.contains("--remove"),
        "error should suggest tag flags: {msg}"
    );
}

#[tokio::test]
async fn comment_tag_table_escapes_server_returned_tags() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    // The server echoes the resulting tag set, and `write_result`'s table arm prints
    // its composed message verbatim, so a hostile tag would otherwise reach the
    // terminal raw (ADR 0070).
    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/100/tags"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!(["needinfo", "boom\u{1b}[2J\u{202e}tail"])),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let action = CommentAction::Tag {
        comment_id: 100,
        add: vec!["needinfo".into()],
        remove: vec![],
    };
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::comment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "comment tag failed: {result:?}");
    assert_eq!(
        __io.out_str(),
        "Tags on comment #100: needinfo, boom\\u{1b}[2J\\u{202e}tail\n"
    );
}

async fn preview(add: Vec<String>, remove: Vec<String>, format: OutputFormat) -> String {
    let (_tmp, config_path) = crate::test_helpers::setup_empty_isolated_env();
    let mut io = crate::test_helpers::CapturedIo::new();
    crate::commands::comment::execute(
        &CommentAction::Tag {
            comment_id: 7,
            add,
            remove,
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path))
            .with_dry_run(true),
        &mut io.writers(),
    )
    .await
    .unwrap();
    io.out_str().to_string()
}

#[tokio::test]
async fn comment_tag_dry_run_previews_without_a_server() {
    let out = preview(
        vec!["useful".into()],
        vec!["spam".into()],
        OutputFormat::Json,
    )
    .await;
    assert_eq!(
        crate::test_helpers::json_envelope_data(&out),
        serde_json::json!({
            "resource": "comment",
            "action": "dry-run",
            "ids": [7],
            "changes": {"add": ["useful"], "remove": ["spam"]},
        })
    );
    let out = preview(vec![], vec!["spam".into()], OutputFormat::Table).await;
    assert_eq!(out, "Would update tags on comment #7: remove spam\n");
}

#[tokio::test]
async fn comment_tag_dry_run_without_changes_is_rejected() {
    let mut io = crate::test_helpers::CapturedIo::new();
    let error = crate::commands::comment::execute(
        &CommentAction::Tag {
            comment_id: 7,
            add: vec![],
            remove: vec![],
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_dry_run(true),
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("no comment tag changes"));
}

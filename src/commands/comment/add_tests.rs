#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::CommentAction;
use crate::test_helpers::setup_isolated_env;
use crate::types::OutputFormat;

#[tokio::test]
async fn comment_add_with_body() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 100})))
        .mount(&mock)
        .await;

    let action = CommentAction::Add {
        bug_id: 42,
        body: Some("Test comment".to_string()),
        body_file: None,
        private: false,
    };
    let result = crate::commands::comment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn comment_add_empty_body_is_rejected() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    // No mock needed — execute should reject before making any API call.
    let action = CommentAction::Add {
        bug_id: 42,
        body: Some("   ".to_string()),
        body_file: None,
        private: false,
    };
    let result = crate::commands::comment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err(), "empty body should be rejected");
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("empty comment"),
        "expected 'empty comment' error, got: {err}"
    );
}

#[tokio::test]
async fn comment_add_api_error_returns_error() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 100,
            "message": "Bug #42 does not exist."
        })))
        .mount(&mock)
        .await;

    let action = CommentAction::Add {
        bug_id: 42,
        body: Some("Test comment".to_string()),
        body_file: None,
        private: false,
    };
    let result = crate::commands::comment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err());
}

async fn preview(body: &str, private: bool, format: OutputFormat) -> crate::error::Result<String> {
    let (_tmp, config_path) = crate::test_helpers::setup_empty_isolated_env();
    let mut io = crate::test_helpers::CapturedIo::new();
    crate::commands::comment::execute(
        &CommentAction::Add {
            bug_id: 42,
            body: Some(body.into()),
            body_file: None,
            private,
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path))
            .with_dry_run(true),
        &mut io.writers(),
    )
    .await?;
    Ok(io.out_str().to_string())
}

#[tokio::test]
async fn comment_add_dry_run_previews_without_a_server() {
    for (private, line) in [
        (false, "Would add a comment to bug #42\n"),
        (true, "Would add a private comment to bug #42\n"),
    ] {
        let out = preview("  first\nsecond ", private, OutputFormat::Json)
            .await
            .unwrap();
        assert_eq!(
            crate::test_helpers::json_envelope_data(&out),
            serde_json::json!({
                "resource": "comment",
                "action": "dry-run",
                "ids": [],
                "changes": {
                    "bug_id": 42,
                    "comment": "  first\nsecond ",
                    "is_private": private,
                },
            })
        );
        let out = preview("text", private, OutputFormat::Table).await.unwrap();
        assert_eq!(out, line);
    }
}

#[tokio::test]
async fn comment_add_dry_run_rejects_an_empty_body() {
    let error = preview(" \n", false, OutputFormat::Json).await.unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("empty comment"), "{error}");
}

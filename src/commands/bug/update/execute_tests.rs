#![expect(clippy::unwrap_used, clippy::expect_used)]
//! Direct tests for the `bug update` execution entry points
//! ([`super::apply_checked`], [`super::apply_checked_connected`]): dry-run
//! short-circuits and the `--expect-unchanged-since` guard running before any
//! write.

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::commands::runtime::invocation::CommandContext;
use crate::test_helpers::{setup_isolated_env, CapturedIo};
use crate::types::bug::{CommentUpdate, UpdateBugParams};
use crate::types::comment::Comment;
use crate::types::OutputFormat;

use super::super::test_helpers::{
    forbid_put, mock_get_bug_lct, mock_put_bug_ok, received_put_count,
};
use super::{
    apply_checked, apply_checked_connected, find_latest_comment_id,
    warn_if_minor_update_unsupported, ApplyRequest,
};

fn comment_with(id: u64, count: Option<u64>) -> Comment {
    Comment {
        id,
        bug_id: None,
        text: None,
        creator: None,
        creation_time: None,
        count,
        is_private: None,
        attachment_id: None,
        tags: vec![],
    }
}

#[test]
fn find_latest_comment_id_prefers_highest_count() {
    let comments = vec![comment_with(50, Some(0)), comment_with(51, Some(1))];
    assert_eq!(find_latest_comment_id(&comments), Some(51));
}

#[test]
fn find_latest_comment_id_falls_back_to_last_when_count_is_absent() {
    let comments = vec![comment_with(70, None), comment_with(71, None)];
    assert_eq!(find_latest_comment_id(&comments), Some(71));
}

#[test]
fn find_latest_comment_id_none_when_empty() {
    assert_eq!(find_latest_comment_id(&[]), None);
}

/// Mount the GET the tagging sub-step uses to find the just-posted comment.
async fn mock_bug_comment(mock: &wiremock::MockServer, bug_id: u64, comment_id: u64, text: &str) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/{bug_id}/comment")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { bug_id.to_string(): { "comments": [{
                "id": comment_id, "bug_id": bug_id, "text": text,
                "creator": "user@test.com", "creation_time": "2025-01-01T00:00:00Z",
                "is_private": false, "count": 0
            }]}}
        })))
        .mount(mock)
        .await;
}

#[tokio::test]
async fn apply_checked_connected_dry_run_skips_expect_unchanged_get() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500).set_body_string("unexpected get"))
        .expect(0)
        .mount(&mock)
        .await;
    forbid_put(&mock).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: UpdateBugParams {
            status: Some("ASSIGNED".into()),
            ..Default::default()
        },
        receipt_file: None,
        expect_unchanged_since: Some("2026-06-19T12:00:00Z"),
    };
    let ctx = ctx_with_config(&config_path).with_dry_run(true);
    let mut io = CapturedIo::new();

    let result = apply_checked_connected(&client, request, &ctx, &mut io.writers()).await;

    assert!(result.is_ok(), "dry-run should not re-read: {result:?}");
    assert_eq!(received_put_count(&mock).await, 0);
    let requests = mock.received_requests().await.unwrap();
    assert!(
        requests.is_empty(),
        "dry-run should skip optimistic GET and PUT, got {requests:?}"
    );
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["action"], "dry-run");
    assert_eq!(parsed["ids"], serde_json::json!([42]));
}

#[tokio::test]
async fn apply_checked_dry_run_skips_connection_setup() {
    let tmp = tempfile::tempdir().unwrap();
    let request = ApplyRequest {
        ids: vec![42],
        params: UpdateBugParams {
            status: Some("ASSIGNED".into()),
            ..Default::default()
        },
        receipt_file: None,
        expect_unchanged_since: Some("2026-06-19T12:00:00Z"),
    };
    let ctx = CommandContext::new(Some("missing"), OutputFormat::Json, None)
        .with_config_path_override(Some(tmp.path().join("missing-config.toml")))
        .with_dry_run(true);
    let mut io = CapturedIo::new();

    let result = apply_checked(request, &ctx, &mut io.writers()).await;

    assert!(
        result.is_ok(),
        "dry-run should render without loading config or connecting: {result:?}"
    );
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["action"], "dry-run");
    assert_eq!(parsed["ids"], serde_json::json!([42]));
    assert_eq!(parsed["changes"]["status"], "ASSIGNED");
}

#[tokio::test]
async fn apply_checked_connected_runs_guard_before_any_write() {
    // The guard re-reads bug 42 and sees a newer last_change_time than the
    // caller expected: the write must be refused before any PUT.
    let (mock, tmp, config_path) = setup_isolated_env().await;
    let receipt = tmp.path().join("guarded.jsonl");
    mock_get_bug_lct(&mock, 42, "2026-06-19T12:00:00Z").await;
    forbid_put(&mock).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: UpdateBugParams {
            status: Some("ASSIGNED".into()),
            ..Default::default()
        },
        receipt_file: Some(&receipt),
        expect_unchanged_since: Some("2026-06-19T10:00:00Z"),
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    let result = apply_checked_connected(&client, request, &ctx, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert!(
        matches!(&err, crate::error::BzrError::MidAirCollision { id: 42, .. }),
        "expected a collision on bug 42, got {err:?}"
    );
    assert_eq!(received_put_count(&mock).await, 0);
    assert!(!receipt.exists());
}

#[tokio::test]
async fn apply_checked_connected_writes_when_guard_passes() {
    // The guard re-read matches the expected timestamp, so the write proceeds.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_get_bug_lct(&mock, 42, "2026-06-19T12:00:00Z").await;
    mock_put_bug_ok(&mock, 42).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: UpdateBugParams {
            status: Some("ASSIGNED".into()),
            ..Default::default()
        },
        receipt_file: None,
        expect_unchanged_since: Some("2026-06-19T12:00:00Z"),
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    let result = apply_checked_connected(&client, request, &ctx, &mut io.writers()).await;

    assert!(result.is_ok(), "matching guard should write: {result:?}");
    assert_eq!(received_put_count(&mock).await, 1);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["action"], "updated");
    assert_eq!(parsed["id"], 42);
}

fn params_with_comment_tags(body: &str, tags: &[&str]) -> UpdateBugParams {
    UpdateBugParams {
        comment: Some(CommentUpdate {
            body: body.into(),
            is_private: false,
        }),
        comment_tags: tags.iter().map(|t| (*t).to_string()).collect(),
        ..Default::default()
    }
}

#[tokio::test]
async fn single_update_tags_the_posted_comment_after_a_bug_update_that_ignores_the_field() {
    // Bug.update's `comment_tags` parameter is not reliably honored (issue
    // #672), so this must tag the comment via a follow-up GET + PUT
    // regardless of whether the update response acknowledged the tags.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_put_bug_ok(&mock, 42).await;
    mock_bug_comment(&mock, 42, 900, "tagged comment").await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/900/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!(["triaged"])))
        .expect(1)
        .mount(&mock)
        .await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_comment_tags("tagged comment", &["triaged"]),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    let result = apply_checked_connected(&client, request, &ctx, &mut io.writers()).await;

    assert!(result.is_ok(), "tagging should succeed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["action"], "updated");
}

#[tokio::test]
async fn single_update_tag_lookup_failure_fails_the_update_and_warns_against_retry() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_put_bug_ok(&mock, 42).await;
    // The comment GET returns nothing at all: there is no comment to tag.
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": {"42": {"comments": []}}})),
        )
        .mount(&mock)
        .await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_comment_tags("tagged comment", &["triaged"]),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    let err = apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .unwrap_err();

    assert_eq!(err.exit_code(), 11);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["id"], 42);
    assert_eq!(data["action"], "updated");
    assert_eq!(data["failed"][0]["step"], "comment_tags");
    assert!(data["failed"][0]["error"]
        .as_str()
        .unwrap()
        .contains("comment"));
    assert_eq!(received_put_count(&mock).await, 1);
    assert!(
        io.err_str().contains("do not retry") || io.err_str().contains("Do not retry"),
        "stderr should warn against retrying with the same comment: {}",
        io.err_str()
    );
}

#[tokio::test]
async fn single_update_tags_the_comment_with_the_highest_count_ignoring_stale_text() {
    // Regression: Bugzilla does not always round-trip comment text
    // byte-for-byte (e.g. trailing whitespace stripped), so matching by
    // text is unreliable. The tagging step must select the comment with the
    // highest `count` regardless of what its text looks like.
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_put_bug_ok(&mock, 42).await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { "42": { "comments": [
                {"id": 800, "bug_id": 42, "text": "an earlier comment",
                 "creator": "user@test.com", "creation_time": "2025-01-01T00:00:00Z",
                 "is_private": false, "count": 0},
                {"id": 900, "bug_id": 42, "text": "tagged comment",
                 "creator": "user@test.com", "creation_time": "2025-01-01T00:00:01Z",
                 "is_private": false, "count": 1}
            ]}}
        })))
        .mount(&mock)
        .await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/900/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!(["triaged"])))
        .expect(1)
        .mount(&mock)
        .await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_comment_tags("tagged comment", &["triaged"]),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    let result = apply_checked_connected(&client, request, &ctx, &mut io.writers()).await;

    assert!(result.is_ok(), "tagging should succeed: {result:?}");
}

#[tokio::test]
async fn batch_error_details_batch_update_tag_failure_reports_that_id_as_failed() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_put_bug_ok(&mock, 1).await;
    mock_put_bug_ok(&mock, 2).await;
    mock_bug_comment(&mock, 1, 901, "tagged comment").await;
    // Bug 2's comment lookup finds nothing matching: its tag step fails.
    Mock::given(method("GET"))
        .and(path("/rest/bug/2/comment"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": {"2": {"comments": []}}})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/901/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!(["triaged"])))
        .mount(&mock)
        .await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![1, 2],
        params: params_with_comment_tags("tagged comment", &["triaged"]),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path).with_assume_yes(true);
    let mut io = CapturedIo::new();

    let err = apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .unwrap_err();

    assert_eq!(err.exit_code(), 11);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["succeeded"], serde_json::json!([1]));
    assert_eq!(
        parsed["updates"],
        serde_json::json!([
            {"id":1,"outcome":"confirmed","receipt":null},
            {"id":2,"outcome":"confirmed","receipt":null}
        ])
    );
    assert_eq!(parsed["failed"][0]["id"], 2);
    // The field update and comment for bug 2 already succeeded; only tagging
    // failed. `step` distinguishes that from a fully-failed update so a
    // caller does not retry and duplicate the comment.
    assert_eq!(parsed["failed"][0]["step"], "comment_tags");
    assert!(
        io.err_str().contains("do not retry") || io.err_str().contains("Do not retry"),
        "stderr should warn against retrying with the same comment: {}",
        io.err_str()
    );
    assert_eq!(parsed["failed"][0]["error_type"], "not_found");
    assert_eq!(parsed["failed"][0]["exit_code"], 2);
}

fn config_with_server_version(tmp: &tempfile::TempDir, version: &str) -> std::path::PathBuf {
    let contents = format!(
        r#"
default_server = "test"

[servers.test]
url = "http://example.invalid"
[servers.test.discovery]
url = "http://example.invalid"
generation = 1
api_mode = "rest"
server_version = "{version}"
"#
    );
    crate::test_helpers::write_config_to(tmp, &contents)
}

fn ctx_with_config(config_path: &std::path::Path) -> CommandContext {
    CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(config_path.to_path_buf()))
}

#[test]
fn warn_if_minor_update_unsupported_warns_below_the_floor() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_with_server_version(&tmp, "5.0.6");
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    warn_if_minor_update_unsupported(&ctx, true, &mut io.writers());

    assert!(
        io.err_str().contains("5.0.6") && io.err_str().contains("--minor-update"),
        "stderr: {}",
        io.err_str()
    );
}

#[test]
fn warn_if_minor_update_unsupported_silent_at_or_above_the_floor() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_with_server_version(&tmp, "5.3.3+");
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    warn_if_minor_update_unsupported(&ctx, true, &mut io.writers());

    assert_eq!(io.err_str(), "", "should not warn at/above the floor");
}

#[test]
fn warn_if_minor_update_unsupported_silent_when_not_requested() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_with_server_version(&tmp, "5.0.6");
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    warn_if_minor_update_unsupported(&ctx, false, &mut io.writers());

    assert_eq!(io.err_str(), "");
}

#[test]
fn warn_if_minor_update_unsupported_silent_when_version_unknown() {
    let tmp = tempfile::TempDir::new().unwrap();
    let contents = r#"
default_server = "test"

[servers.test]
url = "http://example.invalid"
"#;
    let config_path = crate::test_helpers::write_config_to(&tmp, contents);
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    warn_if_minor_update_unsupported(&ctx, true, &mut io.writers());

    assert_eq!(
        io.err_str(),
        "",
        "no cached version means nothing to warn about"
    );
}

#[test]
fn warn_if_minor_update_unsupported_silent_for_inline_server() {
    let ctx = CommandContext::new(None, OutputFormat::Json, None).with_inline_server(Some(
        crate::commands::runtime::invocation::InlineServer {
            url: "http://example.invalid".into(),
            api_key_env: None,
            email: None,
            tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
        },
    ));
    let mut io = CapturedIo::new();

    warn_if_minor_update_unsupported(&ctx, true, &mut io.writers());

    assert_eq!(
        io.err_str(),
        "",
        "an inline connection has no relevant cached version to check"
    );
}

async fn mock_field_catalogue(mock: &wiremock::MockServer, names: &[&str]) {
    let fields: Vec<serde_json::Value> = names
        .iter()
        .map(|n| serde_json::json!({"name": n}))
        .collect();
    Mock::given(method("GET"))
        .and(path("/rest/field/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "fields": fields
        })))
        .mount(mock)
        .await;
}

fn params_with_extra(key: &str, value: &str) -> UpdateBugParams {
    UpdateBugParams {
        extra_fields: [(key.to_string(), serde_json::json!(value))]
            .into_iter()
            .collect(),
        ..Default::default()
    }
}

/// The defect this feature exists to prevent: Bugzilla answers 200 to a key it
/// does not recognise, having changed nothing. bzr must refuse locally, and the
/// refusal has to land before the PUT — a check that ran after the write would
/// still report exit 7 while the request had already gone out.
#[tokio::test]
async fn apply_checked_connected_refuses_an_undeclared_field_before_any_write() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_field_catalogue(&mock, &["whiteboard"]).await;
    forbid_put(&mock).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_extra("cf_relase", "9.6"),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    let err = apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .unwrap_err();

    assert_eq!(err.exit_code(), 7, "got {err:?}");
    assert!(err.to_string().contains("cf_relase"), "{err}");
    assert_eq!(received_put_count(&mock).await, 0);
}

#[tokio::test]
async fn apply_checked_connected_sends_a_declared_extra_field() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_field_catalogue(&mock, &["whiteboard", "cf_release"]).await;
    mock_put_bug_ok(&mock, 42).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_extra("cf_release", "9.6"),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .expect("a declared field is sent");

    let puts: Vec<_> = mock
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.method.as_str() == "PUT")
        .collect();
    assert_eq!(puts.len(), 1);
    let body: serde_json::Value = serde_json::from_slice(&puts[0].body).unwrap();
    assert_eq!(
        body["cf_release"],
        serde_json::json!("9.6"),
        "the passthrough key must reach the wire flattened, not nested: {body}"
    );
}

/// A failed catalogue probe is not an absent field: the write is refused, the
/// message names the probe, and the exit code stays that of the transport
/// failure so it is never confused with the exit-7 undeclared-field refusal.
#[tokio::test]
async fn apply_checked_connected_refuses_when_the_catalogue_probe_fails() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/field/bug"))
        .respond_with(ResponseTemplate::new(503).set_body_string("upstream unavailable"))
        .mount(&mock)
        .await;
    forbid_put(&mock).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_extra("cf_release", "9.6"),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    let err = apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .unwrap_err();

    assert_ne!(err.exit_code(), 7, "got {err:?}");
    assert!(
        err.to_string()
            .contains("bug field catalogue was not retrieved"),
        "{err}"
    );
    assert_eq!(received_put_count(&mock).await, 0);
}

/// No `--field` means no catalogue probe: the ordinary update path must not
/// gain a round trip.
#[tokio::test]
async fn apply_checked_connected_without_extra_fields_never_probes_the_catalogue() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/field/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"fields": []})))
        .expect(0)
        .mount(&mock)
        .await;
    mock_put_bug_ok(&mock, 42).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42],
        params: UpdateBugParams {
            status: Some("ASSIGNED".into()),
            ..Default::default()
        },
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .expect("plain update should write");
}

#[test]
fn warn_comment_tags_failed_escapes_the_server_error() {
    // The warning interpolates a `BzrError` from the failed `Bug.update` sub-step,
    // whose `Api` variant embeds server text, and writes it straight to stderr from
    // the command layer (ADR 0070).
    let err = crate::error::BzrError::Api {
        code: 400,
        message: "hostile\u{1b}[2J\u{202e}".into(),
    };
    let mut io = CapturedIo::new();

    super::warn_comment_tags_failed(&mut io.writers(), 42, &err);

    let out = io.err_str();
    assert!(
        out.starts_with("warning: updated bug #42 and posted its comment, but failed to tag it: "),
        "prefix preserved: {out:?}"
    );
    assert!(
        out.contains("hostile\\u{1b}[2J\\u{202e}"),
        "the server text must be escaped: {out:?}"
    );
    assert!(
        out.contains("bzr comment tag"),
        "the remediation advice must survive: {out:?}"
    );
    assert!(
        !out.contains('\u{1b}') && !out.contains('\u{202e}'),
        "no raw control may reach stderr: {out:?}"
    );
}

#[test]
fn discovery_review_minor_update_warning_escapes_version_controls() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_with_server_version(&tmp, r"5.0.6\nfixture");
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();

    warn_if_minor_update_unsupported(&ctx, true, &mut io.writers());

    assert_eq!(io.err_str().lines().count(), 1);
    assert!(io.err_str().contains(r"5.0.6\nfixture"));
}

#[tokio::test]
async fn single_update_tag_write_failure_preserves_success_in_each_format() {
    for format in [
        OutputFormat::Json,
        OutputFormat::Ndjson,
        OutputFormat::Table,
    ] {
        let (mock, _tmp, _config_path) = setup_isolated_env().await;
        mock_put_bug_ok(&mock, 42).await;
        mock_bug_comment(&mock, 42, 900, "posted once").await;
        Mock::given(method("PUT"))
            .and(path("/rest/bug/comment/900/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "error": true, "code": 999, "message": "tag rejected"
            })))
            .expect(1)
            .mount(&mock)
            .await;
        let client = crate::client::test_helpers::test_client(&mock.uri());
        let mut io = CapturedIo::new();
        let err = super::update_single(
            &client,
            42,
            &params_with_comment_tags("posted once", &["triaged"]),
            super::UpdateOutput {
                format,
                receipts: super::ReceiptFile::default(),
            },
            &mut io.writers(),
        )
        .await
        .unwrap_err();
        assert_eq!(err.exit_code(), 11);
        assert_eq!(received_put_count(&mock).await, 2);
        assert!(io.err_str().contains("tag rejected"));
        assert!(!io.out_str().contains("warning:"));
        match format {
            OutputFormat::Table => assert!(io.out_str().contains("Updated bug #42")),
            OutputFormat::Json | OutputFormat::Ndjson => {
                let data = if format == OutputFormat::Json {
                    crate::test_helpers::json_envelope_data(io.out_str())
                } else {
                    serde_json::from_str(io.out_str()).unwrap()
                };
                assert_eq!(data["id"], 42);
                assert_eq!(data["failed"][0]["step"], "comment_tags");
                assert!(data["failed"][0]["error"]
                    .as_str()
                    .unwrap()
                    .contains("tag rejected"));
            }
        }
    }
}

#[tokio::test]
async fn batch_error_details_positional_direct_failure() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mock_put_bug_ok(&mock, 1).await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true, "code": 100,
            "message": "Bugzilla_api_key=synthetic_batch_fixture&detail=missing"
        })))
        .mount(&mock)
        .await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![1, 2],
        params: UpdateBugParams::default(),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path).with_assume_yes(true);
    let mut io = CapturedIo::new();
    let error = apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .unwrap_err();
    assert_eq!(error.exit_code(), 11);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["succeeded"], serde_json::json!([1]));
    assert_eq!(data["failed"][0]["id"], 2);
    assert_eq!(data["failed"][0]["error_type"], "api");
    assert_eq!(data["failed"][0]["exit_code"], 4);
    assert_eq!(
        data["failed"][0]["error"],
        "Bugzilla API error: Bugzilla_api_key=[REDACTED]&detail=missing (code 100)"
    );
    assert!(data["failed"][0].get("step").is_none());
    assert!(!io.out_str().contains("synthetic_batch_fixture"));
}

#[test]
fn environment_server_minor_warning_uses_selected_cache() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_with_server_version(&tmp, "5.0.6");
    let ctx = ctx_with_config(&config_path).with_environment_server(Some("unknown".into()));
    let mut io = CapturedIo::new();
    warn_if_minor_update_unsupported(&ctx, true, &mut io.writers());
    assert!(io.err_str().is_empty());
    let selected = ctx.with_environment_server(Some("test".into()));
    warn_if_minor_update_unsupported(&selected, true, &mut io.writers());
    assert!(io.err_str().contains("5.0.6"));
}

async fn run_receipt_update(response: ResponseTemplate) -> (crate::error::Result<()>, CapturedIo) {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .respond_with(response)
        .expect(1)
        .mount(&mock)
        .await;
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_comment_tags("post only once", &[]),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path).with_retry_max(3);
    let mut io = CapturedIo::new();
    let result = apply_checked(request, &ctx, &mut io.writers()).await;
    assert_eq!(received_put_count(&mock).await, 1);
    (result, io)
}

#[tokio::test]
async fn receipt_preserves_the_servers_strings_noops_and_mixed_success() {
    use serde_json::json;
    let stamp = "2026-04-03T02:01:00Z";
    for changes in [
        json!({}),
        json!({
            "cf_é": {"added":"  a,b\n\u{1b}\u{202e} c  ", "removed":""},
            "priority": {"added":"High", "removed":"Normal"}
        }),
    ] {
        let body = json!({
            "error":true, "code":999, "message":"extension warning",
            "bugs":[{"id":42, "changes":changes, "last_change_time":stamp,"alias":["alias"]}]
        });
        let (result, io) = run_receipt_update(ResponseTemplate::new(200).set_body_json(body)).await;
        result.unwrap();
        let data = crate::test_helpers::json_envelope_data(io.out_str());
        assert_eq!(
            data["updates"],
            json!([{"id":42,"outcome":"confirmed",
            "receipt":{"changes":changes,"last_change_time":stamp}}])
        );
        assert!(!io.out_str().contains(['\u{1b}', '\u{202e}']));
        assert!(!io.err_str().contains("cf_é"));
    }
}

#[tokio::test]
async fn receipt_unavailable_preserves_success_without_replaying() {
    use serde_json::json;
    let stamp = "2026-04-03T02:01:00Z";
    let row = json!({"id":42, "last_change_time": stamp, "changes": {}});
    let mut invalid_utf8 =
        br#"{"bugs":[{"id":42,"last_change_time":"2026-04-03T02:01:00Z","changes":{"x":{"added":""#
            .to_vec();
    invalid_utf8.push(0xff);
    invalid_utf8.extend_from_slice(br#"","removed":""}}}]}"#);
    for response in [
        ResponseTemplate::new(204),
        ResponseTemplate::new(200).set_body_string("  "),
        ResponseTemplate::new(200).set_body_bytes(invalid_utf8),
        ResponseTemplate::new(200).set_body_json(json!({"ok":true})),
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[row,row]})),
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[
            {"id":9,"last_change_time":stamp,"changes":{}}]})),
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[
            {"id":42,"last_change_time":"invalid","changes":{}}]})),
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[
            {"id":42,"last_change_time":stamp,"changes":{
                "x":{"added":"ok","removed":""},"y":{"added":"missing removed"}}}]})),
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[
            {"id":42,"last_change_time":stamp,"changes":{"x":{"added":42,"removed":""}}}]})),
    ] {
        let (result, io) = run_receipt_update(response).await;
        result.unwrap();
        let data = crate::test_helpers::json_envelope_data(io.out_str());
        assert_eq!(
            data["updates"],
            json!([{"id":42,"outcome":"confirmed","receipt":null}])
        );
    }
}

#[tokio::test]
async fn receipt_inconclusive_accepted_status_preserves_exit() {
    for status in [202, 302] {
        let (result, io) = run_receipt_update(ResponseTemplate::new(status)).await;
        result.unwrap();
        let data = crate::test_helpers::json_envelope_data(io.out_str());
        assert_eq!(
            data["updates"],
            serde_json::json!([{"id":42,"outcome":"unknown","receipt":null}])
        );
    }
}

#[tokio::test]
async fn receipt_single_error_retains_classification_and_exit() {
    use serde_json::json;
    for (status, body, exit, outcome) in [
        (
            200,
            r#"{"error":true,"code":115,"message":"denied","bugs":[]}"#,
            4,
            "failed",
        ),
        (
            200,
            r#"{"error":true,"code":115,"message":"denied","error":false}"#,
            4,
            "failed",
        ),
        (
            200,
            r#"{"error":true,"code":115,"message":"denied","bugs":[{"id":7}]}"#,
            4,
            "failed",
        ),
        (
            200,
            r#"{"error":true,"code":100500,"message":"internal"}"#,
            4,
            "unknown",
        ),
        (200, "{", 8, "unknown"),
        (403, "permission denied", 5, "failed"),
        (408, "timeout", 5, "unknown"),
        (429, "rate limited", 5, "unknown"),
        (
            500,
            r#"{"error":true,"code":100500,"message":"internal"}"#,
            4,
            "unknown",
        ),
    ] {
        let (result, io) =
            run_receipt_update(ResponseTemplate::new(status).set_body_string(body)).await;
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), exit);
        let detail = error.structured_detail();
        if status >= 400 {
            assert_eq!(detail["status"], status);
        }
        assert_eq!(
            detail["updates"],
            json!([{"id":42,"outcome":outcome,"receipt":null}])
        );
        assert_eq!(detail["retryable"], false);
        assert!(io.out_str().is_empty());
    }
}

#[tokio::test]
async fn receipt_duplicate_members_do_not_attribute_changes() {
    for row in [
        r#""id":7,"id":42,"changes":{}"#,
        r#""id":42,"changes":{},"changes":{}"#,
        r#""id":42,"changes":{"x":{},"x":{"added":"a","removed":"b"}}"#,
        r#""id":42,"changes":{"x":{"added":"a","added":"b","removed":"b"}}"#,
    ] {
        let body = format!(r#"{{"bugs":[{{{row},"last_change_time":"2026-02-03T04:05:06Z"}}]}}"#);
        let (result, io) =
            run_receipt_update(ResponseTemplate::new(200).set_body_string(body)).await;
        result.unwrap();
        let data = crate::test_helpers::json_envelope_data(io.out_str());
        assert_eq!(
            data["updates"],
            serde_json::json!([
                {"id":42, "outcome":"confirmed", "receipt":null}
            ])
        );
    }
}

#[tokio::test]
async fn receipt_followed_redirect_cannot_confirm_or_refuse_an_update() {
    use serde_json::json;
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for (id, destination, status) in [(42, "/status", 404), (43, "/rest/bug/43", 200)] {
        Mock::given(method("PUT"))
            .and(path(format!("/rest/bug/{id}")))
            .respond_with(ResponseTemplate::new(303).insert_header("Location", destination))
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path(destination))
            .respond_with(ResponseTemplate::new(status).set_body_json(json!({"bugs":[{
                "id":id, "changes":{}, "last_change_time":"2026-02-03T04:05:06Z"
            }]})))
            .expect(1)
            .mount(&mock)
            .await;
    }
    mock_put_bug_ok(&mock, 44).await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let request = ApplyRequest {
        ids: vec![42, 43, 44],
        params: params_with_comment_tags("only once", &[]),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();
    let error = apply_checked_connected(&client, request, &ctx, &mut io.writers())
        .await
        .unwrap_err();
    assert_eq!(error.exit_code(), 11);
    assert_eq!(received_put_count(&mock).await, 3);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["succeeded"], json!([43, 44]));
    assert_eq!(data["failed"][0]["id"], 42);
    assert_eq!(
        data["updates"],
        json!([
            {"id":42, "outcome":"unknown", "receipt":null},
            {"id":43, "outcome":"unknown", "receipt":null},
            {"id":44, "outcome":"confirmed", "receipt":null}
        ])
    );
}

#[tokio::test]
async fn receipt_uncertain_tag_failure_does_not_claim_the_comment_was_posted() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&mock)
        .await;
    let request = ApplyRequest {
        ids: vec![42],
        params: params_with_comment_tags("only once", &["triaged"]),
        receipt_file: None,
        expect_unchanged_since: None,
    };
    let ctx = ctx_with_config(&config_path);
    let mut io = CapturedIo::new();
    let error = apply_checked(request, &ctx, &mut io.writers())
        .await
        .unwrap_err();
    assert_eq!(error.exit_code(), 11);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["updates"][0]["outcome"], "unknown");
    assert!(!io.err_str().contains("posted its comment"));
    assert!(io.err_str().contains("check the bug history"));
}

#[tokio::test]
async fn receipt_mixed_warning_decides_acceptance_by_identity_only() {
    use serde_json::json;
    let stamp = "2026-02-03T04:05:06Z";
    let complete = json!({"changes":{}, "last_change_time":stamp});
    for (changes, expected) in [
        ("{}", complete),
        (
            r#"{"x":{"added":"a","added":"b","removed":""}}"#,
            json!(null),
        ),
    ] {
        let (mock, _tmp, config_path) = setup_isolated_env().await;
        let body = format!(
            r#"{{
            "error":true,"code":999,"code":999,
            "message":"initial warning","message":"extension warning",
            "bugs":[{{"id":42,"changes":{changes},"last_change_time":"{stamp}"}}],
            "meta":{{"x":1,"x":1}}
        }}"#
        );
        Mock::given(method("PUT"))
            .and(path("/rest/bug/42"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .expect(1)
            .mount(&mock)
            .await;
        mock_bug_comment(&mock, 42, 900, "tag me").await;
        Mock::given(method("PUT"))
            .and(path("/rest/bug/comment/900/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!(["triaged"])))
            .expect(1)
            .mount(&mock)
            .await;
        let request = ApplyRequest {
            ids: vec![42],
            params: params_with_comment_tags("tag me", &["triaged"]),
            receipt_file: None,
            expect_unchanged_since: None,
        };
        let ctx = ctx_with_config(&config_path);
        let mut io = CapturedIo::new();
        apply_checked(request, &ctx, &mut io.writers())
            .await
            .unwrap();
        let data = crate::test_helpers::json_envelope_data(io.out_str());
        assert_eq!(
            data["updates"],
            json!([
                {"id":42,"outcome":"confirmed","receipt":expected}
            ])
        );
    }
}

#[tokio::test]
async fn receipt_mixed_warning_does_not_mask_refusal_for_ambiguous_identity() {
    for bugs in [
        r#""bugs":[{"id":7,"id":42}]"#,
        r#""bugs":[],"bugs":[{"id":42}]"#,
    ] {
        let body = format!(r#"{{"error":true,"code":115,"message":"denied",{bugs}}}"#);
        let (result, io) =
            run_receipt_update(ResponseTemplate::new(200).set_body_string(body)).await;
        let error = result.unwrap_err();
        assert_eq!(error.api_code(), Some(115));
        assert_eq!(error.structured_detail()["updates"][0]["outcome"], "failed");
        assert!(io.out_str().is_empty());
    }
}

#[tokio::test]
async fn receipt_mixed_repeated_metadata_preserves_server_refusal() {
    let body = r#"{
        "error":true,"code":115,"code":"115","message":"old","message":"denied"
    }"#;
    let (result, io) = run_receipt_update(ResponseTemplate::new(200).set_body_string(body)).await;
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 4);
    assert_eq!(error.api_code(), Some(115));
    assert!(error.to_string().contains("denied"));
    assert_eq!(error.structured_detail()["updates"][0]["outcome"], "failed");
    assert!(io.out_str().is_empty());
}

#[tokio::test]
async fn receipt_http_errors_keep_status_and_api_messages_but_omit_change_data() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    for refused in [false, true] {
        let body = serde_json::json!({
            "error":refused,"code":115,"message":"denied",
            "bugs":[{"id":42,"changes":{"field":{"added":"private-value","removed":""}},
                "last_change_time":"2026-05-02T12:11:10Z"}]
        });
        let (result, io) = run_receipt_update(
            ResponseTemplate::new(503)
                .insert_header("Retry-After", "17")
                .set_body_json(body),
        )
        .await;
        let error = result.unwrap_err();
        let details = error.structured_detail();
        assert_eq!(details["status"], 503);
        assert_eq!(details["retry_after_secs"], 17);
        assert_eq!(details["updates"][0]["outcome"], "unknown");
        assert_eq!(error.exit_code(), if refused { 4 } else { 5 });
        if refused {
            assert_eq!(error.api_code(), Some(115));
            assert!(error.to_string().contains("denied"));
        }
        for text in [
            error.to_string(),
            serde_json::Value::Object(details).to_string(),
            capture.output(),
            io.err_str().into(),
        ] {
            assert!(!text.contains("private-value"));
            assert!(!text.contains("2026-05-02T12:11:10Z"));
        }
        assert!(io.out_str().is_empty());
    }
    assert!(capture.output().contains("API error response"));
    let (result, _) =
        run_receipt_update(ResponseTemplate::new(403).set_body_string("plain refusal")).await;
    assert!(result.unwrap_err().to_string().contains("plain refusal"));
}

struct LimitedRecords(usize);

impl std::io::Write for LimitedRecords {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.0 == 0 {
            return Err(std::io::Error::other("storage full"));
        }
        self.0 -= usize::from(buf.contains(&b'\n'));
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn limited_file(lines: usize) -> super::ReceiptFile {
    let mut receipts = super::ReceiptFile::default();
    receipts.writer = Some(Box::new(LimitedRecords(lines)));
    receipts
}

#[tokio::test]
async fn receipt_file_batch_stops_at_io_error_with_attempts_and_primary_error() {
    for (status, exit) in [(200, 6), (403, 11)] {
        let (mock, _tmp, _config) = setup_isolated_env().await;
        let client = crate::client::test_helpers::test_client(&mock.uri());
        mock_put_bug_ok(&mock, 1).await;
        Mock::given(method("PUT"))
            .and(path("/rest/bug/2"))
            .respond_with(ResponseTemplate::new(status).set_body_json(serde_json::json!({})))
            .expect(1)
            .mount(&mock)
            .await;
        let params = UpdateBugParams::default();
        let mut io = CapturedIo::new();
        let error = super::update_batch(
            &client,
            (1..=3u8).map(|id| (u64::from(id), &params)),
            super::UpdateOutput {
                format: OutputFormat::Json,
                receipts: limited_file(1),
            },
            Some(crate::types::ProgressFormat::Ndjson),
            &mut io.writers(),
        )
        .await
        .unwrap_err();
        assert_eq!(received_put_count(&mock).await, 2);
        assert_eq!(error.exit_code(), exit);
        let data = crate::test_helpers::json_envelope_data(io.out_str());
        assert_eq!(data["updates"].as_array().unwrap().len(), 2);
        assert_eq!(data["updates"][1]["id"], 2);
        assert!(io.err_str().contains("bug #2"));
        assert!(io.err_str().contains("Do not retry"));
        assert!(!io.err_str().contains("\"done\""));
    }
}

#[tokio::test]
async fn receipt_file_single_keeps_server_and_tag_errors_primary() {
    for (status, tags, exit) in [(200, false, 6), (403, false, 5), (200, true, 11)] {
        let (mock, _tmp, _config) = setup_isolated_env().await;
        let client = crate::client::test_helpers::test_client(&mock.uri());
        Mock::given(method("PUT"))
            .and(path("/rest/bug/7"))
            .respond_with(ResponseTemplate::new(status).set_body_json(serde_json::json!({})))
            .expect(1)
            .mount(&mock)
            .await;
        let params = if tags {
            mock_bug_comment(&mock, 7, 700, "posted").await;
            Mock::given(method("PUT"))
                .and(path("/rest/bug/comment/700/tags"))
                .respond_with(ResponseTemplate::new(403))
                .expect(1)
                .mount(&mock)
                .await;
            params_with_comment_tags("posted", &["read"])
        } else {
            UpdateBugParams::default()
        };
        let mut io = CapturedIo::new();
        let error = super::update_single(
            &client,
            7,
            &params,
            super::UpdateOutput {
                format: OutputFormat::Json,
                receipts: limited_file(0),
            },
            &mut io.writers(),
        )
        .await
        .unwrap_err();
        assert_eq!(error.exit_code(), exit);
        assert!(io.err_str().contains("bug #7"));
        assert!(io.err_str().contains("Do not retry"));
        if status == 200 {
            let data = crate::test_helpers::json_envelope_data(io.out_str());
            assert_eq!(data["updates"][0]["outcome"], "confirmed");
        } else {
            assert!(io.out_str().is_empty());
            assert_eq!(error.structured_detail()["updates"][0]["outcome"], "failed");
        }
    }
}

#[tokio::test]
async fn collision_evidence_xml_comments_missing_does_not_fall_back_to_rest_empty() {
    use crate::client::test_helpers::{test_client_hybrid, test_client_xmlrpc};
    use wiremock::matchers::body_string_contains;

    let wrap = |xml: &str| format!("<member><name>comments</name><value>{xml}</value></member>");
    let empty = wrap("<array><data/></array>");
    let mut failures = Vec::new();
    for (member, status, ordinary_ok) in [
        (String::new(), "unavailable", false),
        (empty.clone(), "empty", true),
        (format!("{empty}{empty}"), "unavailable", true),
        (wrap("<array/>"), "empty", true),
        (wrap("<array></array>"), "empty", true),
        (wrap("<array><unexpected/></array>"), "unavailable", true),
        (
            wrap("<array><data><value><struct/></value></data></array>"),
            "unavailable",
            false,
        ),
        (wrap("<string>wrong type</string>"), "unavailable", false),
    ] {
        let mock = wiremock::MockServer::start().await;
        mock_get_bug_lct(&mock, 42, "2026-06-19T12:00:00Z").await;
        Mock::given(path("/rest/bug/42/history"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"bugs":[{"id":42,"history":[]}]})),
            )
            .mount(&mock)
            .await;
        let xml = format!(
            r#"<?xml version="1.0"?>
<methodResponse><params><param><value><struct>
<member><name>bugs</name><value><struct>
<member><name>42</name><value><struct>{member}</struct></value></member>
</struct></value></member></struct></value></param></params></methodResponse>"#
        );
        Mock::given(body_string_contains("Bug.comments"))
            .respond_with(ResponseTemplate::new(200).set_body_string(xml))
            .mount(&mock)
            .await;
        Mock::given(path("/rest/bug/42/comment"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"comments":[]})),
            )
            .mount(&mock)
            .await;
        let hybrid = test_client_hybrid(&mock.uri());
        let error = super::ensure_unchanged_since(&hybrid, &[42], "20260619T11:00:00")
            .await
            .unwrap_err();
        let detail = error.structured_detail();
        assert_eq!(error.exit_code(), 14);
        assert_eq!(received_put_count(&mock).await, 0);
        let evidence = detail.get("evidence").unwrap();
        assert_eq!(evidence["fields"]["status"], "empty");
        let fallback = mock
            .received_requests()
            .await
            .unwrap()
            .iter()
            .any(|r| r.url.path() == "/rest/bug/42/comment");
        if fallback || evidence["comments"]["status"] != status {
            failures.push((member, fallback, evidence["comments"]["status"].clone()));
        }
        let xml = test_client_xmlrpc(&mock.uri());
        assert_eq!(xml.get_comments_since(42, None).await.is_ok(), ordinary_ok);
    }
    assert!(
        failures.is_empty(),
        "member, REST fallback, status: {failures:?}"
    );
}

#[tokio::test]
async fn collision_evidence_failure_is_local_to_its_source() {
    use serde_json::json;
    let at = "2026-06-19T12:00:00Z";
    let valid = json!([{"id":9,"creator":"a","creation_time":at}]);
    let empty = json!({"bugs":[{"id":42,"history":[]}]});
    for (history, comments, fields_status, comments_status) in [
        (
            json!({"bugs":[{"id":43,"history":[]}]}),
            valid.clone(),
            "unavailable",
            "available",
        ),
        (
            json!({"bugs":[{"history":[]}]}),
            valid.clone(),
            "unavailable",
            "available",
        ),
        (
            json!({"bugs":[{"id":42,"history":[{"when":at,"who":"a","changes":[]}]}]}),
            valid,
            "unavailable",
            "available",
        ),
        (
            empty.clone(),
            json!([{"id":1,"creator":"a","creation_time":at},
                {"id":1,"creator":"b","creation_time":"2026-06-19T09:00:00Z"}]),
            "empty",
            "unavailable",
        ),
        (
            empty.clone(),
            json!([{"id":1,"creation_time":at}]),
            "empty",
            "unavailable",
        ),
        (
            empty.clone(),
            json!([{"id":1,"creator":"b","creation_time":"bad"}]),
            "empty",
            "unavailable",
        ),
        (
            empty,
            json!([{"id":2,"creator":"b","bug_id":43,"creation_time":at}]),
            "empty",
            "unavailable",
        ),
    ] {
        let mock = wiremock::MockServer::start().await;
        mock_get_bug_lct(&mock, 42, at).await;
        for (route, body) in [
            ("history", history),
            ("comment", json!({"comments":comments})),
        ] {
            Mock::given(path(format!("/rest/bug/42/{route}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(body))
                .mount(&mock)
                .await;
        }
        let client = crate::client::test_helpers::test_client(&mock.uri());
        let err = super::ensure_unchanged_since(&client, &[42], "20260619T10:00:00")
            .await
            .unwrap_err();
        let detail = err.structured_detail();
        let evidence = detail.get("evidence").unwrap();
        assert_eq!(evidence["fields"]["status"], fields_status);
        assert_eq!(evidence["comments"]["status"], comments_status);
        assert_eq!(received_put_count(&mock).await, 0);
    }
}

#[tokio::test]
async fn collision_evidence_malformed_token_is_not_a_date_filter() {
    let mock = wiremock::MockServer::start().await;
    mock_get_bug_lct(&mock, 42, "2026-06-19T12:00:00Z").await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let err = super::ensure_unchanged_since(&client, &[42], "2026-06-19T11::00:00Z")
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 14);
    assert!(err.to_string().contains("unavailable"));
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn collision_evidence_earlier_actual_does_not_imply_an_intervening_edit() {
    let mock = wiremock::MockServer::start().await;
    mock_get_bug_lct(&mock, 42, "2026-06-19T11:00:00Z").await;
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let err = super::ensure_unchanged_since(&client, &[42], "2026-06-19T12:00:00Z")
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 14);
    assert!(!err.to_string().contains("someone modified it since"));
}

#[tokio::test]
async fn collision_evidence_rejects_duplicate_rest_members_and_excessive_expansion() {
    let ambiguous = r#"{"bugs":[{"id":43,"id":42,"history":[]}]}"#;
    let repeated = r#"{"bugs":{"42":{"comments":[{"id":1,"bug_id":43,"bug_id":42,
        "creator":"a","creation_time":"2026-06-19T11:00:00Z"}]}}}"#;
    let oversized = serde_json::json!({"bugs":[{"id":42,"history":[{
        "when":"2026-06-19T11:00:00Z","who":"a".repeat(65536),
        "changes":vec![serde_json::json!({"field_name":"summary"});1025]
    }]}]})
    .to_string();
    for (history, comments, fields, thread) in [
        (ambiguous, r#"{"comments":[]}"#, "unavailable", "empty"),
        (
            r#"{"bugs":[{"id":42,"history":[]}]}"#,
            repeated,
            "empty",
            "unavailable",
        ),
        (
            oversized.as_str(),
            r#"{"comments":[]}"#,
            "unavailable",
            "empty",
        ),
    ] {
        let mock = wiremock::MockServer::start().await;
        mock_get_bug_lct(&mock, 42, "2026-06-19T12:00:00Z").await;
        for (route, body) in [("history", history), ("comment", comments)] {
            Mock::given(path(format!("/rest/bug/42/{route}")))
                .respond_with(ResponseTemplate::new(200).set_body_string(body))
                .mount(&mock)
                .await;
        }
        let client = crate::client::test_helpers::test_client(&mock.uri());
        let err = super::ensure_unchanged_since(&client, &[42], "2026-06-19T10:00:00Z")
            .await
            .unwrap_err();
        assert_eq!(err.exit_code(), 14);
        if history == oversized {
            assert!(err.to_string().contains("limit"));
        }
        let detail = err.structured_detail();
        let evidence = detail.get("evidence").unwrap();
        assert_eq!(evidence["fields"]["status"], fields);
        assert_eq!(evidence["comments"]["status"], thread);
        assert_eq!(received_put_count(&mock).await, 0);
    }
}

async fn collision_status(
    since: &str,
    history: &serde_json::Value,
    thread: &serde_json::Value,
) -> (String, String) {
    let mock = wiremock::MockServer::start().await;
    mock_get_bug_lct(&mock, 42, "2026-07-01T12:00:00Z").await;
    for (route, body) in [("history", history), ("comment", thread)] {
        Mock::given(path(format!("/rest/bug/42/{route}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&mock)
            .await;
    }
    let client = crate::client::test_helpers::test_client(&mock.uri());
    let err = super::ensure_unchanged_since(&client, &[42], since)
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 14);
    assert_eq!(received_put_count(&mock).await, 0);
    let detail = err.structured_detail();
    let evidence = detail.get("evidence").unwrap();
    let status = |key: &str| evidence[key]["status"].as_str().unwrap().to_owned();
    (status("fields"), status("comments"))
}

#[tokio::test]
async fn collision_evidence_rest_requires_named_objects_at_every_level() {
    use serde_json::json;
    let at = "2026-06-19T12:00:00Z";
    let since = "20260619T10:00:00";
    let change = json!({"field_name":"summary","added":"b"});
    let event = json!({"who":"a","when":at,"changes":[change]});
    let bug = json!({"id":42,"history":[event]});
    let history = json!({"bugs":[bug]});
    let comment = json!({"id":9,"creator":"a","creation_time":at});
    let flat = json!({"comments":[comment]});
    let mut failures = Vec::new();
    for (name, bad) in [
        ("history envelope", json!([[bug]])),
        ("history bug", json!({"bugs":[[42,[event]]]})),
        (
            "event",
            json!({"bugs":[{"id":42,"history":[["a",at,[change]]]}]}),
        ),
        (
            "change",
            json!({"bugs":[{"id":42,"history":[
                {"who":"a","when":at,"changes":[["summary",null,"b"]]}
            ]}]}),
        ),
    ] {
        let (fields, comments) = collision_status(since, &bad, &flat).await;
        assert_eq!(comments, "available");
        if fields != "unavailable" {
            failures.push(name);
        }
    }
    for (name, bad) in [
        ("flat envelope", json!([[comment]])),
        ("keyed container", json!({"bugs":{"42":[[comment]]}})),
        ("flat row", json!({"comments":[[9,42,null,"a",at]]})),
        (
            "keyed row",
            json!({"bugs":{"42":{"comments":[[9,42,null,"a",at]]}}}),
        ),
    ] {
        let (fields, comments) = collision_status(since, &history, &bad).await;
        assert_eq!(fields, "available");
        if comments != "unavailable" {
            failures.push(name);
        }
    }
    assert!(
        failures.is_empty(),
        "accepted positional data: {failures:?}"
    );
}

#[tokio::test]
async fn collision_evidence_rest_parent_can_be_omitted_but_not_null() {
    use serde_json::json;
    let history = json!({"bugs":[{"id":42,"history":[]}]});
    for (parent, expected) in [
        (None, "available"),
        (Some(json!(42)), "available"),
        (Some(json!(null)), "unavailable"),
        (Some(json!(43)), "unavailable"),
    ] {
        let mut row = json!({"id":9,"creator":"a","creation_time":"2026-06-19T12:00:00Z"});
        if let Some(value) = parent {
            row["bug_id"] = value;
        }
        let flat = json!({"comments":[row]});
        let keyed = json!({"bugs":{"42":flat}});
        for thread in [flat, keyed] {
            let (fields, comments) = collision_status("20260619T10:00:00", &history, &thread).await;
            assert_eq!(fields, "empty");
            assert_eq!(comments, expected, "{thread}");
        }
    }
}

#[tokio::test]
async fn collision_evidence_reuses_utc_rules_for_guard_and_both_sources() {
    use serde_json::json;
    let valid = "2026-06-30T23:59:60Z";
    let noon = "2026-06-30T12:00:60Z";
    let early = "20260619T10:00:00";
    for (since, when, created, fields, comments) in [
        (early, valid, valid, "available", "available"),
        (valid, valid, valid, "empty", "empty"),
        (noon, valid, valid, "unavailable", "unavailable"),
        (early, noon, valid, "unavailable", "available"),
        (early, valid, noon, "available", "unavailable"),
    ] {
        let history = json!({"bugs":[{"id":42,"history":[
            {"who":"a","when":when,"changes":[{"field_name":"summary"}]}
        ]}]});
        let thread = json!({"comments":[{"id":9,"creator":"b","creation_time":created}]});
        assert_eq!(
            collision_status(since, &history, &thread).await,
            (fields.to_owned(), comments.to_owned()),
            "{since} {when} {created}"
        );
    }
}

//! Integration tests that exercise command dispatch end-to-end
//! with a wiremock server and real config file.
//!
//! Most tests select their throwaway config by passing its path to the
//! `--config` global flag, so they mutate no process environment and run in
//! parallel (ADR-0002). The handful that must exercise environment-based
//! config resolution still set the process-global `XDG_CONFIG_HOME` and are
//! serialized behind `ENV_LOCK`.

#![expect(clippy::unwrap_used, clippy::expect_used)]

use bzr::test_helpers::{
    setup_empty_isolated_env, setup_isolated_env, write_config_to, HasBooleanChartTriples,
};
use bzr::ENV_LOCK;

use clap::Parser;

use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn types_root_reexports_column_spec() {
    let spec = bzr::types::ColumnSpec::new(Some("id,status"), Some("status"));

    assert_eq!(spec.include, Some("id,status"));
    assert_eq!(spec.exclude, Some("status"));
}

// ── Bug commands ──────────────────────────────────────────────────────

#[tokio::test]
async fn bug_list_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [
                {"id": 1, "summary": "Test bug", "status": "NEW"}
            ]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "bug", "list"]).await;
    assert!(result.is_ok(), "bug list should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[0]["summary"], "Test bug");
    assert_eq!(parsed[0]["status"], "NEW");
}

#[tokio::test]
async fn bug_list_changed_since_canonicalizes_bare_date_on_wire() {
    // End-to-end: a bare-date `--changed-since` value must be canonicalized
    // to `T00:00:00Z` by the time the REST request hits the server. Failing
    // this test means either the validator dropped the canonicalization
    // step or the encoder forgot to forward `last_change_time`.
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "Firefox"))
        .and(query_param("last_change_time", "2026-04-01T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, _output) = dispatch_cli_with_output(
        Some(&config_path),
        &[
            "bzr",
            "bug",
            "list",
            "--product",
            "Firefox",
            "--changed-since",
            "2026-04-01",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "bug list with --changed-since should succeed: {result:?}"
    );
    // wiremock's `expect(1)` enforces that exactly one request matched the
    // canonicalized `last_change_time` query parameter; if the value were
    // sent as bare `2026-04-01`, the matcher would fail to match and the
    // response would be a 404, causing `result` to be `Err`.
}

#[tokio::test]
async fn bug_view_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "summary": "Test bug", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "bug", "view", "42"]).await;
    assert!(result.is_ok(), "bug view should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 42);
    assert_eq!(parsed["summary"], "Test bug");
}

/// Red Hat Bugzilla serves `cc` as user objects (same shape as `cc_detail`)
/// to authenticated REST clients. bug view must deserialize that shape into
/// the string `cc` list instead of failing with exit 8.
#[tokio::test]
async fn bug_view_integration_cc_objects() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 42,
                "summary": "RH-shaped view",
                "status": "NEW",
                "cc": [
                    {"id": 215_372, "name": "airlied", "email": "airlied", "real_name": "Dave Airlie"},
                    {"id": 41342, "name": "bugproxy", "email": "bugproxy", "real_name": "IBM Bug Proxy"}
                ],
                "cc_detail": [
                    {"id": 215_372, "name": "airlied", "email": "airlied", "real_name": "Dave Airlie"},
                    {"id": 41342, "name": "bugproxy", "email": "bugproxy", "real_name": "IBM Bug Proxy"}
                ]
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "bug", "view", "42"]).await;
    assert!(
        result.is_ok(),
        "RH-shaped bug view should succeed: {result:?}"
    );
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 42);
    assert_eq!(
        parsed["cc"],
        serde_json::json!(["airlied", "bugproxy"]),
        "cc objects must collapse to login names"
    );
}

#[tokio::test]
async fn bug_search_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("quicksearch", "crash"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 99, "summary": "Crash on startup", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "bug", "search", "crash"]).await;
    assert!(result.is_ok(), "bug search should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["id"], 99);
    assert_eq!(parsed[0]["summary"], "Crash on startup");
}

#[tokio::test]
async fn bug_create_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 100})))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &[
            "bzr",
            "bug",
            "create",
            "--product",
            "TestProduct",
            "--component",
            "General",
            "--summary",
            "New bug",
            "--version",
            "unspecified",
            "--description",
            "body",
        ],
    )
    .await;
    assert!(result.is_ok(), "bug create should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 100);
}

// ── Comment commands ──────────────────────────────────────────────────

#[tokio::test]
async fn comment_list_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "42": {
                    "comments": [
                        {"id": 1, "bug_id": 42, "text": "First comment", "count": 0}
                    ]
                }
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "comment", "list", "42"]).await;
    assert!(result.is_ok(), "comment list should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[0]["text"], "First comment");
}

#[tokio::test]
async fn quiet_comment_add_posts_redirected_stdin_without_printing_result() {
    let (server, root, config) = setup_isolated_env().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/42/comment"))
        .and(wiremock::matchers::body_partial_json(serde_json::json!({
            "comment": "quiet stdin"
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 99})))
        .expect(1)
        .mount(&server)
        .await;

    let body = root.path().join("body.txt");
    std::fs::write(&body, "quiet stdin").unwrap();
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"))
        .env_remove("BZR_SERVER")
        .env_remove("no_proxy")
        .env("NO_PROXY", server.address().ip().to_string())
        .arg("--config")
        .arg(config)
        .args(["--quiet", "--json", "comment", "add", "42"])
        .stdin(std::fs::File::open(body).unwrap())
        .output()
        .await
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn comment_add_body_file_posts_file_contents() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/bug/7/comment"))
        .and(wiremock::matchers::body_string_contains("from a file"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 99})))
        .expect(1)
        .mount(&mock)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("body.txt");
    std::fs::write(&file, "comment from a file\n").unwrap();

    let file_arg = file.to_str().unwrap();
    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "comment", "add", "7", "--body-file", file_arg],
    )
    .await;
    assert!(
        result.is_ok(),
        "comment add --body-file should succeed: {result:?}"
    );
}

#[tokio::test]
async fn comment_add_body_and_body_file_conflict() {
    // clap conflicts_with surfaces as a parse error — no server needed.
    let parsed = bzr::cli::Cli::try_parse_from([
        "bzr",
        "comment",
        "add",
        "7",
        "--body",
        "x",
        "--body-file",
        "/tmp/x",
    ]);
    assert!(
        parsed.is_err(),
        "clap should reject --body with --body-file"
    );
}

// ── Whoami command ────────────────────────────────────────────────────

#[tokio::test]
async fn whoami_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1,
            "name": "admin@example.com",
            "real_name": "Admin User"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(Some(&config_path), &["bzr", "whoami"]).await;
    assert!(result.is_ok(), "whoami should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["name"], "admin@example.com");
    assert_eq!(parsed["real_name"], "Admin User");
}

// ── Product commands ──────────────────────────────────────────────────

#[tokio::test]
async fn product_list_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/product_accessible"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [1]})))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/product"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "products": [{
                "id": 1, "name": "Firefox", "description": "Browser",
                "is_active": true, "components": [], "versions": [], "milestones": []
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "product", "list"]).await;
    assert!(result.is_ok(), "product list should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["name"], "Firefox");
}

// ── Server command ────────────────────────────────────────────────────

#[tokio::test]
async fn server_info_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "extensions": {}
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "server", "info"]).await;
    assert!(result.is_ok(), "server info should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["version"], "5.1.2");
}

// ── Field command ─────────────────────────────────────────────────────

#[tokio::test]
async fn field_list_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/field/bug/bug%5Fstatus"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "fields": [{
                "name": "bug_status",
                "values": [
                    {"name": "NEW", "sort_key": 100, "is_active": true},
                    {"name": "RESOLVED", "sort_key": 500, "is_active": true}
                ]
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "field", "list", "status"]).await;
    assert!(result.is_ok(), "field list should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["name"], "NEW");
}

// ── Classification command ────────────────────────────────────────────

#[tokio::test]
async fn classification_view_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/classification/Unclassified"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{
                "id": 1,
                "name": "Unclassified",
                "description": "Default",
                "sort_key": 0,
                "products": []
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &["bzr", "classification", "view", "Unclassified"],
    )
    .await;
    assert!(
        result.is_ok(),
        "classification view should succeed: {result:?}"
    );
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["name"], "Unclassified");
}

// ── User commands ─────────────────────────────────────────────────────

#[tokio::test]
async fn user_search_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{
                "id": 1,
                "name": "alice@example.com",
                "real_name": "Alice",
                "email": "alice@example.com",
                "groups": []
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "user", "search", "alice"]).await;
    assert!(result.is_ok(), "user search should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["name"], "alice@example.com");
    assert_eq!(parsed[0]["real_name"], "Alice");
}

// ── Group commands ────────────────────────────────────────────────────

#[tokio::test]
async fn group_view_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .and(query_param("names", "admin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "groups": [{
                "id": 1,
                "name": "admin",
                "description": "Administrators",
                "is_active": true,
                "membership": []
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "group", "view", "admin"]).await;
    assert!(result.is_ok(), "group view should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["name"], "admin");
    assert_eq!(parsed["description"], "Administrators");
}

// ── Component commands ────────────────────────────────────────────────

#[tokio::test]
async fn component_create_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/component"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 10})))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &[
            "bzr",
            "component",
            "create",
            "--product",
            "TestProduct",
            "--name",
            "Backend",
            "--description",
            "Backend component",
            "--default-assignee",
            "dev@test.com",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "component create should succeed: {result:?}"
    );
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 10);
}

// ── Attachment commands ───────────────────────────────────────────────

#[tokio::test]
async fn attachment_list_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "42": [{
                    "id": 1,
                    "bug_id": 42,
                    "file_name": "patch.diff",
                    "summary": "Fix",
                    "content_type": "text/plain",
                    "size": 100
                }]
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "attachment", "list", "42"]).await;
    assert!(result.is_ok(), "attachment list should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["file_name"], "patch.diff");
}

// ── Config commands (no mock server needed) ───────────────────────────

#[tokio::test]
async fn config_show_integration() {
    let tmp = tempfile::TempDir::new().unwrap();

    let config_path = write_config_to(
        &tmp,
        r#"
default_server = "local"

[servers.local]
url = "https://bugzilla.local"
api_key = "key-1234567890"
"#,
    );

    let result = dispatch_cli(Some(&config_path), &["bzr", "config", "show"]).await;
    assert!(result.is_ok(), "config show should succeed: {result:?}");
}

// ── Error path: non-existent server ───────────────────────────────────

#[tokio::test]
async fn command_with_unknown_server_returns_error() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "--server", "nonexistent", "bug", "list"],
    )
    .await;
    assert!(result.is_err(), "should fail with unknown server");
}

// ── Error path: server returns API error ──────────────────────────────

#[tokio::test]
async fn api_error_propagates() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/99999"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": true,
            "code": 101,
            "message": "Bug #99999 does not exist."
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(Some(&config_path), &["bzr", "bug", "view", "99999"]).await;
    assert!(result.is_err(), "should propagate API error");
}

// ── Bug history ──────────────────────────────────────────────────────

#[tokio::test]
async fn bug_history_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42/history"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 42,
                "history": [{
                    "when": "2025-01-01T00:00:00Z",
                    "who": "dev@example.com",
                    "changes": [{
                        "field_name": "status",
                        "removed": "NEW",
                        "added": "ASSIGNED"
                    }]
                }]
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;
    // The JSON path also fetches comments to correlate comment_id; none here.
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { "42": { "comments": [] } }
        })))
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "bug", "history", "42"]).await;
    assert!(result.is_ok(), "bug history should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    // Flattened change records (ADR 0008): one record per changed field.
    assert_eq!(parsed[0]["who"], "dev@example.com");
    assert_eq!(parsed[0]["when"], "2025-01-01T00:00:00Z");
    assert_eq!(parsed[0]["field"], "status");
    assert_eq!(parsed[0]["old_value"], "NEW");
    assert_eq!(parsed[0]["new_value"], "ASSIGNED");
    assert!(parsed[0]["comment_id"].is_null());
}

// ── Bug update ───────────────────────────────────────────────────────

#[tokio::test]
async fn bug_update_integration() {
    use wiremock::matchers::body_partial_json;

    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .and(body_partial_json(serde_json::json!({
            "keywords": {"add": ["fix-needed"], "remove": ["wontfix"]},
            "cc": {"add": ["alice@example.com"]},
            "groups": {"remove": ["secret"]},
            "see_also": {"add": ["https://example.com/issue/1"]},
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &[
            "bzr",
            "bug",
            "update",
            "42",
            "--status",
            "RESOLVED",
            "--resolution",
            "FIXED",
            "--keywords-add",
            "fix-needed",
            "--keywords-remove",
            "wontfix",
            "--cc-add",
            "alice@example.com",
            "--groups-remove",
            "secret",
            "--see-also-add",
            "https://example.com/issue/1",
        ],
    )
    .await;
    assert!(result.is_ok(), "bug update should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 42);
    assert_eq!(parsed["action"], "updated");
}

#[tokio::test]
async fn bug_update_scalar_parity_fields_integration() {
    use wiremock::matchers::body_partial_json;

    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .and(body_partial_json(serde_json::json!({
            "alias": "short-name",
            "deadline": "2026-12-31",
            "estimated_time": 3.5,
            "remaining_time": 1.25,
            "work_time": 0.5,
            "url": "https://example.com/repro",
            "target_milestone": "5.0",
            "reset_assigned_to": true,
            "reset_qa_contact": true,
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "bug",
            "update",
            "42",
            "--alias",
            "short-name",
            "--deadline",
            "2026-12-31",
            "--estimated-time",
            "3.5",
            "--remaining-time",
            "1.25",
            "--work-time",
            "0.5",
            "--reset-assigned-to",
            "--reset-qa-contact",
            "--url",
            "https://example.com/repro",
            "--target-milestone",
            "5.0",
        ],
    )
    .await;

    assert!(result.is_ok(), "bug update should succeed: {result:?}");
}

#[tokio::test]
async fn bug_update_with_comment_integration() {
    use wiremock::matchers::body_partial_json;

    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .and(body_partial_json(serde_json::json!({
            "status": "RESOLVED",
            "resolution": "FIXED",
            "comment": {
                "body": "see #other",
                "is_private": true,
            },
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "bug",
            "update",
            "42",
            "--status",
            "RESOLVED",
            "--resolution",
            "FIXED",
            "--comment",
            "see #other",
            "--comment-private",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "bug update with comment should succeed: {result:?}"
    );
}

// ── Comment add ──────────────────────────────────────────────────────

#[tokio::test]
async fn comment_add_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 999})))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &[
            "bzr",
            "comment",
            "add",
            "42",
            "--body",
            "This is a test comment",
        ],
    )
    .await;
    assert!(result.is_ok(), "comment add should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 999);
}

// ── Comment tag ──────────────────────────────────────────────────────

#[tokio::test]
async fn comment_tag_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/100/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!(["spam"])))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "comment", "tag", "100", "--add", "spam"],
    )
    .await;
    assert!(result.is_ok(), "comment tag should succeed: {result:?}");
}

// ── Comment search tags ──────────────────────────────────────────────

#[tokio::test]
async fn comment_search_tags_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/comment/tags/spam"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!(["spam"])))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "comment", "search-tags", "spam"],
    )
    .await;
    assert!(
        result.is_ok(),
        "comment search-tags should succeed: {result:?}"
    );
}

// ── Attachment download ──────────────────────────────────────────────

#[tokio::test]
async fn attachment_download_integration() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "99": {
                    "id": 99,
                    "file_name": "test.txt",
                    "data": "SGVsbG8gd29ybGQ=",
                    "content_type": "text/plain",
                    "size": 11,
                    "summary": "Test file",
                    "bug_id": 42
                }
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let out_path = tmp.path().join("downloaded.txt");
    let out_arg = out_path.to_str().unwrap();
    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "attachment", "download", "99", "--out", out_arg],
    )
    .await;
    assert!(
        result.is_ok(),
        "attachment download should succeed: {result:?}"
    );
    assert!(out_path.exists(), "downloaded file should exist");
    let content = std::fs::read_to_string(&out_path).unwrap();
    assert_eq!(content, "Hello world");
}

#[tokio::test]
async fn attachment_download_bulk_per_bug_integration() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/77/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "77": [
                    {
                        "id": 1001,
                        "bug_id": 77,
                        "file_name": "a.txt",
                        "summary": "first",
                        "content_type": "text/plain",
                        "size": 5,
                        "is_obsolete": false,
                        "is_patch": false,
                        "is_private": false,
                        "data": "QUFBQUE="
                    },
                    {
                        "id": 1002,
                        "bug_id": 77,
                        "file_name": "b.txt",
                        "summary": "second",
                        "content_type": "text/plain",
                        "size": 4,
                        "is_obsolete": false,
                        "is_patch": false,
                        "is_private": false,
                        "data": "QkJCQg=="
                    }
                ]
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    for (id, file_name, data) in [(1001, "a.txt", "QUFBQUE="), (1002, "b.txt", "QkJCQg==")] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/attachment/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "attachments": { id.to_string(): {
                    "id": id, "bug_id": 77, "file_name": file_name, "data": data
                }}
            })))
            .expect(1)
            .mount(&mock)
            .await;
    }

    let out_dir = tmp.path().to_str().unwrap();
    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "attachment",
            "download",
            "--bug",
            "77",
            "--out-dir",
            out_dir,
        ],
    )
    .await;
    assert!(result.is_ok(), "expected ok: {result:?}");

    assert!(tmp.path().join("77").join("1001.a.txt").exists());
    assert!(tmp.path().join("77").join("1002.b.txt").exists());
    assert_eq!(
        std::fs::read(tmp.path().join("77").join("1001.a.txt")).unwrap(),
        b"AAAAA"
    );
    assert_eq!(
        std::fs::read(tmp.path().join("77").join("1002.b.txt")).unwrap(),
        b"BBBB"
    );
}

// ── Attachment upload ────────────────────────────────────────────────

#[tokio::test]
async fn attachment_upload_integration() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    // Create a temporary file to upload
    let upload_file = tmp.path().join("upload.txt");
    std::fs::write(&upload_file, "test content").unwrap();

    Mock::given(method("POST"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [101]})))
        .expect(1)
        .mount(&mock)
        .await;

    let file_arg = upload_file.to_str().unwrap();
    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "attachment",
            "upload",
            "42",
            file_arg,
            "--summary",
            "Test upload",
            "--content-type",
            "text/plain",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "attachment upload should succeed: {result:?}"
    );
}

#[tokio::test]
async fn attachment_upload_with_comment_integration() {
    use wiremock::matchers::body_string_contains;
    let (mock, tmp, config_path) = setup_isolated_env().await;

    let upload_file = tmp.path().join("upload.txt");
    std::fs::write(&upload_file, "test content").unwrap();

    Mock::given(method("POST"))
        .and(path("/rest/bug/42/attachment"))
        .and(body_string_contains(
            "\"comment\":\"see #6789 for context\"",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [102]})))
        .expect(1)
        .mount(&mock)
        .await;

    let file_arg = upload_file.to_str().unwrap();
    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "attachment",
            "upload",
            "42",
            file_arg,
            "--summary",
            "Test upload",
            "--content-type",
            "text/plain",
            "--comment",
            "see #6789 for context",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "upload with --comment should succeed: {result:?}"
    );
}

#[tokio::test]
async fn attachment_upload_with_is_patch_integration() {
    use wiremock::matchers::body_string_contains;
    let (mock, tmp, config_path) = setup_isolated_env().await;

    let upload_file = tmp.path().join("fix.patch");
    std::fs::write(&upload_file, "diff --git a/x b/x").unwrap();

    Mock::given(method("POST"))
        .and(path("/rest/bug/42/attachment"))
        .and(body_string_contains("\"is_patch\":true"))
        .and(body_string_contains("\"content_type\":\"text/plain\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [103]})))
        .expect(1)
        .mount(&mock)
        .await;

    let file_arg = upload_file.to_str().unwrap();
    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "attachment",
            "upload",
            "42",
            file_arg,
            "--summary",
            "Test patch",
            "--patch",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "upload with --patch should succeed: {result:?}"
    );
}

#[tokio::test]
async fn attachment_upload_with_comment_private_integration() {
    use wiremock::matchers::body_string_contains;
    let (mock, tmp, config_path) = setup_isolated_env().await;

    let upload_file = tmp.path().join("upload.txt");
    std::fs::write(&upload_file, "test content").unwrap();

    Mock::given(method("POST"))
        .and(path("/rest/bug/42/attachment"))
        .and(body_string_contains("\"comment\":\"sensitive\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [202]})))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "42": {
                    "comments": [
                        {"id": 800, "bug_id": 42, "text": "sensitive", "attachment_id": 202}
                    ]
                }
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .and(body_string_contains("\"comment_is_private\""))
        .and(body_string_contains("\"800\":true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let file_arg = upload_file.to_str().unwrap();
    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "attachment",
            "upload",
            "42",
            file_arg,
            "--summary",
            "test",
            "--content-type",
            "text/plain",
            "--comment",
            "sensitive",
            "--comment-private",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "upload --comment-private should drive POST→GET→PUT to success: {result:?}"
    );
}

#[tokio::test]
async fn attachment_list_returns_is_patch_field_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "42": [{
                    "id": 100,
                    "bug_id": 42,
                    "file_name": "fix.patch",
                    "summary": "patch",
                    "content_type": "text/plain",
                    "creation_time": "2026-05-06T00:00:00Z",
                    "is_obsolete": false,
                    "is_private": false,
                    "is_patch": true,
                    "size": 12
                }]
            }
        })))
        .mount(&mock)
        .await;

    let (result, output) =
        dispatch_cli_with_output(Some(&config_path), &["bzr", "attachment", "list", "42"]).await;
    assert!(result.is_ok(), "list should succeed: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["is_patch"], true);
}

// ── Attachment update ────────────────────────────────────────────────

#[tokio::test]
async fn attachment_update_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/bug/attachment/99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": [{"id": 99, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "attachment",
            "update",
            "99",
            "--summary",
            "Updated summary",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "attachment update should succeed: {result:?}"
    );
}

// ── Product view ─────────────────────────────────────────────────────

#[tokio::test]
async fn product_view_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/product"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "products": [{
                "id": 1, "name": "Firefox", "description": "Browser",
                "is_active": true, "components": [], "versions": [], "milestones": []
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(Some(&config_path), &["bzr", "product", "view", "Firefox"]).await;
    assert!(result.is_ok(), "product view should succeed: {result:?}");
}

// ── Product create ───────────────────────────────────────────────────

#[tokio::test]
async fn product_create_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/product"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 5})))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "product",
            "create",
            "--name",
            "NewProduct",
            "--description",
            "A new product",
            "--version",
            "1.0",
            "--is-open",
            "true",
        ],
    )
    .await;
    assert!(result.is_ok(), "product create should succeed: {result:?}");
}

// ── Product update ───────────────────────────────────────────────────

#[tokio::test]
async fn product_update_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/product/Firefox"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "products": [{"id": 1, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "product",
            "update",
            "Firefox",
            "--description",
            "Updated description",
        ],
    )
    .await;
    assert!(result.is_ok(), "product update should succeed: {result:?}");
}

// ── User create ──────────────────────────────────────────────────────

#[tokio::test]
async fn user_create_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 42})))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "user",
            "create",
            "--email",
            "new@example.com",
            "--full-name",
            "New User",
        ],
    )
    .await;
    assert!(result.is_ok(), "user create should succeed: {result:?}");
}

// ── User update ──────────────────────────────────────────────────────

#[tokio::test]
async fn user_update_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/user/alice%40example%2Ecom"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{"id": 1, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "user",
            "update",
            "alice@example.com",
            "--real-name",
            "Alice Updated",
        ],
    )
    .await;
    assert!(result.is_ok(), "user update should succeed: {result:?}");
}

// ── Group create ─────────────────────────────────────────────────────

#[tokio::test]
async fn group_create_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 10})))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "group",
            "create",
            "--name",
            "testers",
            "--description",
            "Tester group",
            "--is-active",
            "true",
        ],
    )
    .await;
    assert!(result.is_ok(), "group create should succeed: {result:?}");
}

// ── Group update ─────────────────────────────────────────────────────

#[tokio::test]
async fn group_update_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/group/testers"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 10, "changes": {}
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "group",
            "update",
            "testers",
            "--description",
            "Updated testers",
        ],
    )
    .await;
    assert!(result.is_ok(), "group update should succeed: {result:?}");
}

// ── Group add user ───────────────────────────────────────────────────

#[tokio::test]
async fn group_add_user_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/user/alice%40example%2Ecom"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{"id": 1, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "group",
            "add-user",
            "--group",
            "admin",
            "--user",
            "alice@example.com",
        ],
    )
    .await;
    assert!(result.is_ok(), "group add-user should succeed: {result:?}");
}

// ── Group remove user ────────────────────────────────────────────────

#[tokio::test]
async fn group_remove_user_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("PUT"))
        .and(path("/rest/user/alice%40example%2Ecom"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{"id": 1, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "group",
            "remove-user",
            "--group",
            "admin",
            "--user",
            "alice@example.com",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "group remove-user should succeed: {result:?}"
    );
}

// ── Group list users ─────────────────────────────────────────────────

#[tokio::test]
async fn group_list_users_integration() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{
                "id": 1,
                "name": "alice@example.com",
                "real_name": "Alice",
                "email": "alice@example.com",
                "groups": [{"name": "admin"}]
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "group", "list-users", "--group", "admin"],
    )
    .await;
    assert!(
        result.is_ok(),
        "group list-users should succeed: {result:?}"
    );
}

// ── Config set-server and set-default ────────────────────────────────

#[tokio::test]
async fn config_set_server_integration() {
    let tmp = tempfile::TempDir::new().unwrap();

    let config_path = write_config_to(
        &tmp,
        "default_server = \"local\"\n\n[servers.local]\nurl = \"https://bugzilla.local\"\napi_key = \"key-1234567890\"\n",
    );

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "config",
            "set-server",
            "staging",
            "--url",
            "https://staging.bugzilla.example",
            "--api-key",
            "staging-key-abc",
        ],
    )
    .await;
    assert!(
        result.is_ok(),
        "config set-server should succeed: {result:?}"
    );
}

#[tokio::test]
async fn config_set_default_integration() {
    let tmp = tempfile::TempDir::new().unwrap();

    let config_path = write_config_to(
        &tmp,
        "default_server = \"local\"\n\n[servers.local]\nurl = \"https://bugzilla.local\"\napi_key = \"key-1234567890\"\n\n[servers.staging]\nurl = \"https://staging.example\"\napi_key = \"staging-key\"\n",
    );

    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "config", "set-default", "staging"],
    )
    .await;
    assert!(
        result.is_ok(),
        "config set-default should succeed: {result:?}"
    );
}

// ── CLI-to-execute end-to-end tests ──────────────────────────────────
// These test the full path: CLI arg parsing → command dispatch → API call

/// Parse CLI args and dispatch to the matching command, exercising the same
/// path as `main.rs::run()`.
///
/// `config_path` is the throwaway config this invocation reads and writes. It
/// is injected as the `--config` global flag, which `Config::path_at` honours
/// ahead of `BZR_CONFIG` and `XDG_CONFIG_HOME`, so the test mutates no process
/// environment and needs no `ENV_LOCK` (ADR-0002). The few tests that select
/// their config some other way pass `None`: either they point
/// `XDG_CONFIG_HOME` at their own temp root to exercise environment-based
/// resolution, or they supply a `--config` argument of their own.
async fn dispatch_cli(
    config_path: Option<&std::path::Path>,
    args: &[&str],
) -> Result<(), bzr::error::DispatchError> {
    dispatch_cli_with_io(config_path, args).await.0
}

/// Like [`dispatch_cli`] but returns the captured stdout alongside the result,
/// for tests that inspect the printed output.
async fn dispatch_cli_with_output(
    config_path: Option<&std::path::Path>,
    args: &[&str],
) -> (Result<(), bzr::error::DispatchError>, String) {
    let (result, out, _err) = dispatch_cli_with_io(config_path, args).await;
    (result, out)
}

/// Like [`dispatch_cli_with_output`] but also returns captured stderr, for
/// tests that assert on warnings emitted to stderr.
async fn dispatch_cli_with_io(
    config_path: Option<&std::path::Path>,
    args: &[&str],
) -> (Result<(), bzr::error::DispatchError>, String, String) {
    let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 2);
    argv.push(args[0]);
    if let Some(path) = config_path {
        argv.push("--config");
        argv.push(path.to_str().expect("test config path must be UTF-8"));
    }
    argv.extend_from_slice(&args[1..]);

    let cli = match bzr::cli::Cli::try_parse_from(&argv) {
        Ok(c) => c,
        Err(e) => {
            return (
                Err(bzr::error::BzrError::input(e.to_string()).into()),
                String::new(),
                String::new(),
            );
        }
    };
    let format = if cli.json {
        bzr::types::OutputFormat::Json
    } else {
        cli.output.unwrap_or(bzr::types::OutputFormat::Json)
    };
    let mut io = bzr::test_helpers::CapturedIo::new();
    let result = bzr::test_helpers::dispatch(&cli, format, &mut io.writers()).await;
    (result, io.out_str().to_string(), io.err_str().to_string())
}

#[tokio::test]
async fn dispatch_automatically_releases_redaction_context_between_calls() {
    use bzr::error::BzrError;
    use wiremock::matchers::header;

    let primary_key = "fixture-redaction-primary";
    let secondary_key = "fixture-redaction-secondary";
    let mock = wiremock::MockServer::start().await;
    let (tmp, _) = setup_empty_isolated_env();
    let config_path = write_config_to(
        &tmp,
        &format!(
            r#"
default_server = "primary"

[servers.primary]
url = "{url}"
api_key = "{primary_key}"
api_mode = "rest"

[servers.primary.discovery]
url = "{url}"
generation = 1
auth_method = "header"
auth_method_source = "{auth_source}"

[servers.secondary]
url = "{url}"
api_key = "{secondary_key}"
api_mode = "rest"

[servers.secondary.discovery]
url = "{url}"
generation = 1
auth_method = "header"
auth_method_source = "{auth_source}"
"#,
            url = mock.uri(),
            auth_source = bzr::config::AUTH_METHOD_SOURCE_DETECTED,
        ),
    );
    let masking_probe = |key: &str| BzrError::Api {
        code: 32000,
        message: format!("Synthetic diagnostic {key}"),
    };

    let mut errors = Vec::new();
    for (server, key) in [("primary", primary_key), ("secondary", secondary_key)] {
        Mock::given(method("GET"))
            .and(path("/rest/bug/42"))
            .and(header("X-BUGZILLA-API-KEY", key))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "error": true,
                "code": 32000,
                "message": format!("Synthetic diagnostic {key}"),
            })))
            .expect(1)
            .mount(&mock)
            .await;

        let (result, _) = dispatch_cli_with_output(
            Some(&config_path),
            &["bzr", "--server", server, "bug", "view", "42"],
        )
        .await;
        let error = result.unwrap_err();
        assert!(masking_probe(key).to_string().contains(key));
        let rendered = error.to_string();

        assert_eq!(
            rendered,
            "Bugzilla API error: Synthetic diagnostic [REDACTED] (code 32000)"
        );
        assert!(masking_probe(key).to_string().contains(key));
        errors.push(error);
    }
    for error in errors {
        assert_eq!(
            error.to_string(),
            "Bugzilla API error: Synthetic diagnostic [REDACTED] (code 32000)"
        );
        assert_eq!(error.error_type(), "api");
        assert_eq!(error.exit_code(), 4);
        assert_eq!(error.structured_detail()["api_code"], 32000);
        drop(error);
        assert!(masking_probe(primary_key).to_string().contains(primary_key));
        assert!(masking_probe(secondary_key)
            .to_string()
            .contains(secondary_key));
    }
}

#[tokio::test]
async fn e2e_bug_list_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "CLI test", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "bug",
            "list",
            "--product",
            "Firefox",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e bug list: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["summary"], "CLI test");
}

#[tokio::test]
async fn e2e_bug_view_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "summary": "CLI view test", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &["bzr", "--server", "test", "--json", "bug", "view", "42"],
    )
    .await;
    assert!(result.is_ok(), "e2e bug view: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 42);
    assert_eq!(parsed["summary"], "CLI view test");
}

#[tokio::test]
async fn e2e_whoami_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1,
            "name": "admin@example.com",
            "real_name": "Admin"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &["bzr", "--server", "test", "--json", "whoami"],
    )
    .await;
    assert!(result.is_ok(), "e2e whoami: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["name"], "admin@example.com");
}

/// #314 end-to-end: `bug view` against an inline `--server-url` server with no
/// config file on disk, driven through the real CLI parse + dispatch path.
#[tokio::test]
async fn e2e_inline_server_bug_view_without_config() {
    // Retains ENV_LOCK (ADR-0002) for `BZR_E2E_INLINE_KEY` alone: it is the
    // variable `--server-api-key-env` names, so the command under test must
    // observe it and there is no explicit-path form. The config side no longer
    // needs the lock — `--config` points at a path inside an isolated temp root
    // where no file exists, which is the same "no config on disk" premise the
    // old empty-XDG root established.
    let _lock = ENV_LOCK.lock().await;
    let mock = wiremock::MockServer::start().await;
    let (_tmp, config_path) = setup_empty_isolated_env();
    // SAFETY: ordered against the other ENV_LOCK participants by the guard
    // above, and against every `std::env` reader by std's own env lock.
    unsafe {
        std::env::set_var("BZR_E2E_INLINE_KEY", "secret");
    }

    // Auth + version detection for the uncached inline server.
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "summary": "Inline view", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;

    let (result, output) = dispatch_cli_with_output(
        Some(&config_path),
        &[
            "bzr",
            "--server-url",
            &mock.uri(),
            "--server-api-key-env",
            "BZR_E2E_INLINE_KEY",
            "--json",
            "bug",
            "view",
            "42",
        ],
    )
    .await;

    assert!(result.is_ok(), "inline e2e bug view: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 42);
    assert_eq!(parsed["summary"], "Inline view");
    assert!(
        !config_path.exists(),
        "inline invocation must not write the config file"
    );
}

#[tokio::test]
async fn e2e_config_show_via_cli_args() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let result = dispatch_cli(Some(&config_path), &["bzr", "--json", "config", "show"]).await;
    assert!(result.is_ok(), "e2e config show: {result:?}");
}

#[tokio::test]
async fn e2e_skills_install_ignores_malformed_config_and_needs_no_server() {
    let tmp = tempfile::TempDir::new().unwrap();
    let project = tmp.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let malformed_config = tmp.path().join("malformed-config.toml");
    let malformed_bytes = b"not = [valid toml\n";
    std::fs::write(&malformed_config, malformed_bytes).unwrap();

    let (result, output) = dispatch_cli_with_output(
        None,
        &[
            "bzr",
            "--config",
            malformed_config.to_str().unwrap(),
            "skills",
            "install",
            "--agent",
            "standard",
            "--project",
            project.to_str().unwrap(),
        ],
    )
    .await;

    assert!(
        result.is_ok(),
        "local skill install should succeed: {result:?}"
    );
    assert!(
        malformed_config.exists(),
        "local skill install must not remove a Bugzilla config"
    );
    assert_eq!(
        std::fs::read(&malformed_config).unwrap(),
        malformed_bytes,
        "local skill install must not parse or rewrite malformed Bugzilla config"
    );
    assert!(
        project
            .join(".agents/skills/bzr-reference/reference/commands.md")
            .is_file(),
        "nested embedded payload should be installed"
    );
    let data = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(data["scope"], "project");
    assert_eq!(data["destinations"][0]["layout"], "agents");
}

#[tokio::test]
async fn skills_install_preview_binary_needs_no_config_and_writes_nothing() {
    let tmp = tempfile::TempDir::new().unwrap();
    let project = tmp.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let malformed_config = tmp.path().join("malformed-config.toml");
    std::fs::write(&malformed_config, b"not = [valid toml\n").unwrap();
    let project_arg = project.to_str().unwrap();
    let mut args = vec![
        "bzr",
        "--config",
        malformed_config.to_str().unwrap(),
        "--dry-run",
    ];
    args.extend([
        "skills",
        "install",
        "--agent",
        "all",
        "--project",
        project_arg,
    ]);

    let (result, output) = dispatch_cli_with_output(None, &args).await;

    assert!(result.is_ok(), "{result:?}");
    let data = bzr::test_helpers::json_envelope_data(&output);
    assert_eq!(data["action"], "dry-run");
    assert_eq!(data["destinations"].as_array().unwrap().len(), 2);
    assert!(std::fs::read_dir(&project).unwrap().next().is_none());
}

#[tokio::test]
async fn e2e_server_info_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.2"})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"extensions": {}})),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "--server", "test", "--json", "server", "info"],
    )
    .await;
    assert!(result.is_ok(), "e2e server info: {result:?}");
}

// ── Dispatch arm coverage: drives lib.rs::dispatch() for each remaining ──
// Commands::* arm not exercised by the e2e_*_via_cli_args tests above.
// Each test routes through bzr::test_helpers::dispatch() to ensure the match arm is hit.

async fn expect_one_get_200_json(mock: &MockServer, route: &str, body: serde_json::Value) {
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn e2e_comment_list_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    let body = serde_json::json!({
        "bugs": {
            "42": {
                "comments": [
                    {"id": 1, "bug_id": 42, "text": "First", "count": 0}
                ]
            }
        }
    });
    expect_one_get_200_json(&mock, "/rest/bug/42/comment", body).await;

    let result = dispatch_cli(
        Some(&config_path),
        &["bzr", "--server", "test", "--json", "comment", "list", "42"],
    )
    .await;
    assert!(result.is_ok(), "e2e comment list: {result:?}");
}

#[tokio::test]
async fn e2e_attachment_list_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    let body = serde_json::json!({
        "bugs": {
            "42": [{
                "id": 1,
                "bug_id": 42,
                "file_name": "patch.diff",
                "summary": "Fix",
                "content_type": "text/plain",
                "size": 100
            }]
        }
    });
    expect_one_get_200_json(&mock, "/rest/bug/42/attachment", body).await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "attachment",
            "list",
            "42",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e attachment list: {result:?}");
}

#[tokio::test]
async fn e2e_product_view_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    let body = serde_json::json!({
        "products": [{
            "id": 1, "name": "Firefox", "description": "Browser",
            "is_active": true, "components": [], "versions": [], "milestones": []
        }]
    });
    expect_one_get_200_json(&mock, "/rest/product", body).await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr", "--server", "test", "--json", "product", "view", "Firefox",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e product view: {result:?}");
}

#[tokio::test]
async fn e2e_field_list_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    let body = serde_json::json!({
        "fields": [{
            "name": "bug_status",
            "values": [
                {"name": "NEW", "sort_key": 100, "is_active": true}
            ]
        }]
    });
    expect_one_get_200_json(&mock, "/rest/field/bug/bug%5Fstatus", body).await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr", "--server", "test", "--json", "field", "list", "status",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e field list: {result:?}");
}

#[tokio::test]
async fn e2e_user_search_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    let body = serde_json::json!({
        "users": [{
            "id": 1,
            "name": "alice@example.com",
            "real_name": "Alice",
            "email": "alice@example.com",
            "groups": []
        }]
    });
    expect_one_get_200_json(&mock, "/rest/user", body).await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr", "--server", "test", "--json", "user", "search", "alice",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e user search: {result:?}");
}

#[tokio::test]
async fn e2e_group_view_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .and(query_param("names", "admin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "groups": [{
                "id": 1,
                "name": "admin",
                "description": "Administrators",
                "is_active": true,
                "membership": []
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr", "--server", "test", "--json", "group", "view", "admin",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e group view: {result:?}");
}

#[tokio::test]
async fn e2e_classification_view_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/classification/Unclassified"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{
                "id": 1,
                "name": "Unclassified",
                "description": "Default",
                "sort_key": 0,
                "products": []
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "classification",
            "view",
            "Unclassified",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e classification view: {result:?}");
}

#[tokio::test]
async fn e2e_component_create_via_cli_args() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("POST"))
        .and(path("/rest/component"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 11})))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "component",
            "create",
            "--product",
            "TestProduct",
            "--name",
            "Backend",
            "--description",
            "Backend component",
            "--default-assignee",
            "dev@test.com",
        ],
    )
    .await;
    assert!(result.is_ok(), "e2e component create: {result:?}");
}

#[tokio::test]
async fn e2e_template_list_via_cli_args() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let result = dispatch_cli(Some(&config_path), &["bzr", "--json", "template", "list"]).await;
    assert!(result.is_ok(), "e2e template list: {result:?}");
}

#[tokio::test]
async fn e2e_query_list_via_cli_args() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let result = dispatch_cli(Some(&config_path), &["bzr", "--json", "query", "list"]).await;
    assert!(result.is_ok(), "e2e query list: {result:?}");
}

#[tokio::test]
async fn saved_resource_delete_isolates_namespaces() {
    for (deleted, retained, field, value) in [
        ("query", "template", "product", "Widget"),
        ("template", "query", "quicksearch", "crash"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let config = write_config_to(
            &tmp,
            "[queries.demo]\nquicksearch = 'crash'\n[templates.demo]\nproduct = 'Widget'\n",
        );
        dispatch_cli(Some(&config), &["bzr", deleted, "delete", "demo"])
            .await
            .unwrap();
        let (result, output) =
            dispatch_cli_with_output(Some(&config), &["bzr", "--json", retained, "show", "demo"])
                .await;
        result.unwrap();
        assert_eq!(bzr::test_helpers::json_envelope_data(&output)[field], value);
    }
}

#[tokio::test]
async fn saved_resource_delete_preserves_validation_order_and_file() {
    let tmp = tempfile::tempdir().unwrap();
    let initial = "[servers.bad]\nurl = 'https://example.test'\ntls_insecure_acknowledged = true\n\
                   [queries.demo]\nquicksearch = 'crash'\n[templates.demo]\nproduct = 'Widget'\n";
    let config = write_config_to(&tmp, initial);
    for kind in ["query", "template"] {
        for (operation, name, reason) in [
            ("delete", "unknown", format!("{kind} 'unknown' not found")),
            (
                "delete",
                "demo",
                "tls_insecure_acknowledged requires tls_insecure".into(),
            ),
            (
                "show",
                "unknown",
                "tls_insecure_acknowledged requires tls_insecure".into(),
            ),
        ] {
            let (result, out) =
                dispatch_cli_with_output(Some(&config), &["bzr", kind, operation, name]).await;
            let err = result.unwrap_err();
            assert_eq!(err.exit_code(), 3);
            assert!(err.to_string().contains(&reason), "{err}");
            assert!(out.is_empty());
            assert_eq!(std::fs::read_to_string(&config).unwrap(), initial);
        }
    }
}

#[tokio::test]
async fn user_list_detail_controls_request_and_table_for_both_commands() {
    for group in [false, true] {
        for detailed in [false, true] {
            let (mock, _tmp, config) = setup_isolated_env().await;
            let fields = if detailed {
                "id,name,real_name,email,can_login,groups"
            } else {
                "id,name,real_name,email,groups"
            };
            let mut request = Mock::given(method("GET"))
                .and(path("/rest/user"))
                .and(query_param("include_fields", fields));
            let mut argv = if group {
                request = request
                    .and(query_param("groups", "admin"))
                    .and(query_param("match", "*"));
                vec![
                    "bzr",
                    "--output",
                    "table",
                    "group",
                    "list-users",
                    "--group",
                    "admin",
                ]
            } else {
                request = request.and(query_param("match", "alice"));
                vec!["bzr", "--output", "table", "user", "search", "alice"]
            };
            if detailed {
                argv.push("--details");
            }
            request
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "users": [{"id": 1, "name": "alice", "can_login": true}]
                })))
                .expect(1)
                .mount(&mock)
                .await;
            let (result, table) = dispatch_cli_with_output(Some(&config), &argv).await;
            result.unwrap();
            assert!(table.contains("alice"), "{table}");
            assert_eq!(table.contains("CAN LOGIN"), detailed, "{table}");
        }
    }
}

// ── CLI parsing: --version / --help exit paths ───────────────────────

#[test]
fn cli_version_flag_exits_with_display_version() {
    let result = bzr::cli::Cli::try_parse_from(["bzr", "--version"]);
    let Err(err) = result else {
        unreachable!("--version should not produce a parsed Cli");
    };
    assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
}

#[test]
fn cli_help_flag_exits_with_display_help() {
    let result = bzr::cli::Cli::try_parse_from(["bzr", "--help"]);
    let Err(err) = result else {
        unreachable!("--help should not produce a parsed Cli");
    };
    assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp);
}

#[test]
fn cli_missing_subcommand_errors() {
    let result = bzr::cli::Cli::try_parse_from(["bzr"]);
    let Err(err) = result else {
        unreachable!("bzr without a subcommand should require one");
    };
    assert_eq!(
        err.kind(),
        clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
}

#[tokio::test]
async fn bug_list_issue_158_mixed_positive_and_negation_reaches_wire() {
    // End-to-end: --product P (positive), --resolution '!FIXED'
    // (notequals), --whiteboard '!wip' (notsubstring) all reach the
    // wire correctly. Exercises the full pipeline:
    // BugAction → SearchParams → REST encoder → wiremock.
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "P"))
        .and(HasBooleanChartTriples::new(&[
            ("status_whiteboard", "notsubstring", "wip"),
            ("resolution", "notequals", "FIXED"),
        ]))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let result = dispatch_cli(
        Some(&config_path),
        &[
            "bzr",
            "bug",
            "list",
            "--product",
            "P",
            "--whiteboard",
            "!wip",
            "--resolution",
            "!FIXED",
        ],
    )
    .await;
    assert!(result.is_ok(), "bug list should succeed: {result:?}");
    // wiremock's `expect(1)` enforces that exactly one request matched
    // every matcher above; if any operator or value were wrong, the matcher
    // would miss and the response would be a 404, causing `result` to be `Err`.
}

/// Guards the #206 `--json` prose against misleading phrasings. `--json` now
/// trims output to the selected fields, but the older marketing-style
/// "trims the payload" wordings should not reappear in the CLI help or manual.
#[test]
fn cli_and_docs_avoid_misleading_trim_phrasing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let forbidden = [
        "trims the payload",
        "trim the response payload",
        "trims JSON output",
        "JSON: fields to return",
        "JSON: fields to exclude",
    ];

    let mut files = vec![root.join("docs/bzr-cli.md")];
    for entry in std::fs::read_dir(root.join("src/cli")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }

    for file in &files {
        let content = std::fs::read_to_string(file).unwrap();
        for phrase in forbidden {
            assert!(
                !content.contains(phrase),
                "{}: remove misleading phrase {phrase:?}",
                file.display()
            );
        }
    }
}

fn push_files_with_extension(
    dir: &std::path::Path,
    extension: &str,
    files: &mut Vec<std::path::PathBuf>,
) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            push_files_with_extension(&path, extension, files);
        } else if path.extension().is_some_and(|e| e == extension) {
            files.push(path);
        }
    }
}

fn check_stale_flag_line(
    path: &std::path::Path,
    line_no: usize,
    line: &str,
    forbidden: &[(&str, &str)],
    findings: &mut Vec<String>,
) {
    for (old, replacement) in forbidden {
        if line.contains(old) {
            findings.push(format!(
                "{}:{line_no}: replace {old:?} with {replacement:?}",
                path.display()
            ));
        }
    }
}

#[test]
fn docs_and_help_comments_use_current_long_flags() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let forbidden = [
        ("--is-patch", "--patch"),
        ("--format json", "--json or --output json"),
        ("--ndjson", "--output ndjson"),
    ];
    let mut findings = Vec::new();

    let mut prose_files = vec![root.join("README.md"), root.join("docs/bzr-cli.md")];
    push_files_with_extension(&root.join("agent-skills"), "md", &mut prose_files);
    push_files_with_extension(&root.join("schemas"), "json", &mut prose_files);
    prose_files.sort();

    for path in prose_files {
        let content = std::fs::read_to_string(&path).unwrap();
        for (idx, line) in content.lines().enumerate() {
            check_stale_flag_line(&path, idx + 1, line, &forbidden, &mut findings);
        }
    }

    let mut source_files = Vec::new();
    push_files_with_extension(&root.join("src"), "rs", &mut source_files);
    source_files.sort();
    for path in source_files {
        let content = std::fs::read_to_string(&path).unwrap();
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("///") || trimmed.starts_with("//!") {
                check_stale_flag_line(&path, idx + 1, line, &forbidden, &mut findings);
            }
        }
    }

    assert!(
        findings.is_empty(),
        "stale CLI flag references:\n{}",
        findings.join("\n")
    );
}

// ── #206 --json field trimming ───────────────────────────────────────

fn json_keys(value: &serde_json::Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

/// An all-unknown `--fields` value under `--json` exits 7 before any network
/// I/O — measured against the full field universe, not the table defaults.
#[tokio::test]
async fn e2e_bug_list_json_all_unknown_fields_exits_7() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let (result, _out, _err) = dispatch_cli_with_io(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "bug",
            "list",
            "--product",
            "Firefox",
            "--fields",
            "not_a_field,also_not_a_field",
        ],
    )
    .await;

    let err = result.unwrap_err();
    assert_eq!(
        err.exit_code(),
        7,
        "all-unknown --fields under --json exits 7"
    );
}

/// A partial-unknown selection warns once on stderr and projects the array to
/// the known fields.
#[tokio::test]
async fn e2e_bug_list_json_partial_unknown_warns_and_projects() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 7, "summary": "boom", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, out, err) = dispatch_cli_with_io(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "bug",
            "list",
            "--product",
            "Firefox",
            "--fields",
            "summary,not_a_field",
        ],
    )
    .await;

    assert!(result.is_ok(), "partial-unknown should succeed: {result:?}");
    assert!(
        err.contains("ignoring unknown field(s): not_a_field"),
        "stderr warning: {err:?}"
    );
    let parsed = bzr::test_helpers::json_envelope_data(&out);
    assert_eq!(
        json_keys(&parsed[0]),
        vec!["summary"],
        "projected to summary only:\n{out}"
    );
}

/// A custom `cf_*` field is a valid dynamic selection: it is requested from the
/// server and emitted when Bugzilla returns it.
#[tokio::test]
async fn e2e_bug_list_json_custom_field_is_emitted() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("include_fields", "id,cf_release"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 7, "summary": "boom", "cf_release": "9.6"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, out, err) = dispatch_cli_with_io(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "bug",
            "list",
            "--product",
            "Firefox",
            "--fields",
            "cf_release",
        ],
    )
    .await;

    assert!(
        result.is_ok(),
        "custom field selection should succeed: {result:?}"
    );
    assert!(err.is_empty(), "custom field should not warn: {err:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&out);
    assert_eq!(json_keys(&parsed[0]), vec!["cf_release"]);
    assert_eq!(parsed[0]["cf_release"], "9.6");
}

/// `bug view --json` with an all-unknown field stays lenient: exit 0, an empty
/// `{}` object, and a stderr warning so the typo isn't silent.
#[tokio::test]
async fn e2e_bug_view_json_all_unknown_is_lenient_with_warning() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "summary": "view", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, out, err) = dispatch_cli_with_io(
        Some(&config_path),
        &[
            "bzr", "--server", "test", "--json", "bug", "view", "42", "--fields", "sumary",
        ],
    )
    .await;

    assert!(result.is_ok(), "view stays lenient: {result:?}");
    assert!(
        err.contains("ignoring unknown field(s): sumary"),
        "stderr warning: {err:?}"
    );
    let parsed = bzr::test_helpers::json_envelope_data(&out);
    assert!(
        parsed.as_object().unwrap().is_empty(),
        "empty object for all-unknown view:\n{out}"
    );
}

/// Single-ID `bug view --json --fields` trims the bare object to the selected
/// fields.
#[tokio::test]
async fn e2e_bug_view_json_single_trims_object() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "summary": "view", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, out, _err) = dispatch_cli_with_io(
        Some(&config_path),
        &[
            "bzr", "--server", "test", "--json", "bug", "view", "42", "--fields", "summary",
        ],
    )
    .await;

    assert!(result.is_ok(), "single view: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&out);
    assert_eq!(
        json_keys(&parsed),
        vec!["summary"],
        "trimmed object:\n{out}"
    );
}

/// Multi-ID `bug view --json --fields summary` trims each entry in `bugs`
/// while the `{"bugs": [...], "failed": [...]}` wrapper stays intact.
#[tokio::test]
async fn e2e_multi_bug_view_json_trims_bugs_keeps_wrapper() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "alpha", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 2, "summary": "beta", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;

    let (result, out, _err) = dispatch_cli_with_io(
        Some(&config_path),
        &[
            "bzr", "--server", "test", "--json", "bug", "view", "1", "2", "--fields", "summary",
        ],
    )
    .await;

    assert!(result.is_ok(), "multi view: {result:?}");
    let parsed = bzr::test_helpers::json_envelope_data(&out);
    let bugs = parsed["bugs"].as_array().unwrap();
    assert_eq!(bugs.len(), 2);
    for b in bugs {
        assert_eq!(json_keys(b), vec!["summary"], "each bug trimmed to summary");
    }
    assert!(
        parsed["failed"].as_array().unwrap().is_empty(),
        "failed wrapper key present and empty"
    );
}

/// End-to-end `--exclude-fields id --json` contract: the CLI drops `id` from
/// the output object, yet the bug still deserializes because `force_id_fields`
/// keeps `id` on the wire (the lone `id` exclude collapses to `None`, so no
/// `exclude_fields` query param is sent). The mock is gated on
/// `query_param_is_missing("exclude_fields")`, so a regression that forwarded
/// `exclude_fields=id` would miss the matcher → 404 → this test fails.
#[tokio::test]
async fn e2e_bug_list_json_exclude_id_drops_key_but_parses() {
    use wiremock::matchers::query_param_is_missing;
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param_is_missing("exclude_fields"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "keep me", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (result, out, _err) = dispatch_cli_with_io(
        Some(&config_path),
        &[
            "bzr",
            "--server",
            "test",
            "--json",
            "bug",
            "list",
            "--product",
            "Firefox",
            "--exclude-fields",
            "id",
        ],
    )
    .await;

    assert!(
        result.is_ok(),
        "exclude id should parse and succeed: {result:?}"
    );
    let parsed = bzr::test_helpers::json_envelope_data(&out);
    let keys = json_keys(&parsed[0]);
    assert!(!keys.contains(&"id"), "id dropped from output:\n{out}");
    assert_eq!(parsed[0]["summary"], "keep me", "summary retained:\n{out}");
}

// ── Completion command ────────────────────────────────────────────────

/// `bzr completion <shell>` must parse and dispatch end-to-end (not just
/// the `commands::completion::execute` helper) and emit a non-empty script
/// naming the binary. Guards the `Commands::Completion` variant and the
/// `dispatch()` arm against silent removal/misrouting. Local-only: no
/// server, config, or env mutation, so it needs no `ENV_LOCK`.
#[tokio::test]
async fn completion_bash_parses_and_dispatches() {
    let cli = bzr::cli::Cli::try_parse_from(["bzr", "completion", "bash"])
        .expect("completion bash should parse");

    let mut __io = bzr::test_helpers::CapturedIo::new();
    let result =
        bzr::test_helpers::dispatch(&cli, bzr::types::OutputFormat::Table, &mut __io.writers())
            .await;
    assert!(
        result.is_ok(),
        "completion dispatch should succeed: {result:?}"
    );

    let script = __io.out_str();
    assert!(
        !script.is_empty(),
        "bash completion script should not be empty"
    );
    assert!(
        script.contains("bzr"),
        "bash completion script should name the bzr binary:\n{script}"
    );
    assert!(
        script.contains("complete"),
        "bash completion script should register a completion function:\n{script}"
    );
}

// ── JSON envelope invariant ──────────────────────────────────────────

/// Assert raw `--json` stdout is a single top-level object whose key set is
/// exactly the command-specific keys with the current `schema_version` — guards
/// against a missing, doubled, or nested envelope from any command.
fn assert_single_envelope(raw: &str, has_metadata: bool) {
    let parsed: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    let obj = parsed.as_object().expect("not a top-level object");
    let expected: std::collections::BTreeSet<_> = if has_metadata {
        ["data", "meta", "schema_version"].into_iter().collect()
    } else {
        ["data", "schema_version"].into_iter().collect()
    };
    assert_eq!(
        json_keys(&parsed)
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        expected,
        "unexpected envelope key set:\n{raw}"
    );
    assert_eq!(
        obj["schema_version"].as_str().unwrap(),
        bzr::output::SCHEMA_VERSION
    );
}

/// Every `--json` family of output — a list, a single view, a mutation, and the
/// local `schema` list — carries exactly one versioned envelope.
#[tokio::test]
async fn json_output_carries_exactly_one_envelope() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "s", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "s", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 5})))
        .mount(&mock)
        .await;

    for args in [
        vec!["bzr", "bug", "list"],
        vec!["bzr", "bug", "view", "1"],
        vec!["bzr", "comment", "add", "1", "--body", "hi"],
        vec!["bzr", "schema"],
    ] {
        let (result, output) = dispatch_cli_with_output(Some(&config_path), &args).await;
        assert!(result.is_ok(), "{args:?} should succeed: {result:?}");
        assert_single_envelope(&output, args == ["bzr", "bug", "list"]);
    }
}

#[tokio::test]
async fn schema_cli_publishes_all_checked_in_documents() {
    let schema_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas");
    let mut expected_names = Vec::new();
    for entry in std::fs::read_dir(&schema_dir).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            expected_names.push(path.file_stem().unwrap().to_str().unwrap().to_owned());
        }
    }
    expected_names.sort_unstable();

    let (result, output) = dispatch_cli_with_output(None, &["bzr", "schema", "--json"]).await;
    result.expect("list the published schemas");
    let names: Vec<String> =
        serde_json::from_value(bzr::test_helpers::json_envelope_data(&output)).unwrap();
    assert_eq!(
        names,
        expected_names,
        "schema registry differs from the JSON files in {}",
        schema_dir.display()
    );

    for name in expected_names {
        let path = schema_dir.join(format!("{name}.json"));
        let expected_body = std::fs::read_to_string(&path).unwrap();
        let (result, body) = dispatch_cli_with_output(None, &["bzr", "schema", &name]).await;
        assert!(result.is_ok(), "schema {name} should succeed: {result:?}");
        assert_eq!(body, expected_body, "schema {name} differs from its file");
    }
}

/// An unknown shell name is rejected at parse time (clap value enum),
/// before any dispatch happens.
#[tokio::test]
async fn completion_rejects_unknown_shell() {
    let parsed = bzr::cli::Cli::try_parse_from(["bzr", "completion", "klingon"]);
    assert!(parsed.is_err(), "clap should reject an unknown shell name");
}

/// #323: the redundant `show` subcommand was removed. Bare `whoami` parses,
/// and `whoami show` is now rejected. (The parse routing to the `Whoami`
/// command variant is asserted in `src/cli/mod_tests.rs::parse_whoami`, which
/// can name the now crate-internal `Commands` type.)
#[tokio::test]
async fn whoami_bare_parses_and_show_subcommand_removed() {
    bzr::cli::Cli::try_parse_from(["bzr", "whoami"]).expect("bare whoami parses");

    let show = bzr::cli::Cli::try_parse_from(["bzr", "whoami", "show"]);
    assert!(show.is_err(), "`whoami show` should no longer be accepted");
}

async fn startup_process(
    args: &[impl AsRef<std::ffi::OsStr>],
    output_env: Option<&str>,
    extra_env: &[(&str, Option<&str>)],
) -> std::process::Output {
    let root = tempfile::tempdir().unwrap();
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"));
    command
        .args(args)
        .current_dir(root.path())
        .env("HOME", root.path())
        .env("XDG_CONFIG_HOME", root.path())
        .env_remove("BZR_OUTPUT")
        .env_remove("BZR_SERVER")
        .env_remove("BZR_TIMEOUT")
        .env("RUST_LOG", "off");
    if let Some(format) = output_env {
        command.env("BZR_OUTPUT", format);
    }
    for (name, value) in extra_env {
        if let Some(value) = value {
            command.env(name, value);
        } else {
            command.env_remove(name);
        }
    }
    let output = command.output().await.unwrap();
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    output
}

fn assert_startup_envelope(
    output: &std::process::Output,
    error_type: &str,
    code: i32,
    versioned: bool,
) {
    assert_eq!(output.status.code(), Some(code));
    assert!(output.stdout.is_empty(), "{:?}", output.stdout);
    let value = serde_json::from_slice::<serde_json::Value>(&output.stderr);
    assert!(value.is_ok(), "{}", String::from_utf8_lossy(&output.stderr));
    let value = value.unwrap();
    let expected_keys = if versioned { 2 } else { 1 };
    assert_eq!(value.as_object().unwrap().len(), expected_keys);
    assert_eq!(value.get("schema_version").is_some(), versioned);
    if versioned {
        assert_eq!(value["schema_version"], bzr::output::SCHEMA_VERSION);
    }
    let error = value["error"].as_object().unwrap();
    assert_eq!(error["type"], error_type);
    assert_eq!(error["exit_code"], code);
    assert!(error["message"]
        .as_str()
        .is_some_and(|text| !text.is_empty()));
    assert_eq!(error["transient"], false);
    assert_eq!(error["retryable"], false);
    assert_eq!(error.len(), 5);
}

#[tokio::test]
async fn structured_startup_errors_usage() {
    let cases: &[(&[&str], Option<&str>, bool)] = &[
        (&["--json", "--unknown"], None, true),
        (&["--output", "ndjson", "--unknown"], None, false),
        (&["schema", "--output=ndjson", "--unknown"], None, false),
        (&["--unknown"], Some("ndjson"), false),
        (&["--unknown"], None, true),
        (
            &["--json", "--output", "table", "--unknown"],
            Some("ndjson"),
            true,
        ),
        (&["--output", "invalid", "--unknown"], Some("ndjson"), true),
        (&["--output"], None, true),
        (&["--output", "json", "--retry", "99", "schema"], None, true),
        (
            &[
                "--server",
                "named",
                "schema",
                "--server-url",
                "https://example.test",
            ],
            None,
            true,
        ),
    ];
    for (args, env, versioned) in cases {
        let output = startup_process(args, *env, &[]).await;
        assert_startup_envelope(&output, "usage", 2, *versioned);
    }
}

#[tokio::test]
async fn structured_startup_errors_invalid_environment_format() {
    let output = startup_process(&["schema"], Some("invalid"), &[]).await;
    assert_startup_envelope(&output, "input", 7, true);
}

#[tokio::test]
async fn structured_startup_errors_missing_scope() {
    for (args, env, versioned) in [
        (
            vec!["--json", "skills", "install", "--agent", "codex"],
            None,
            true,
        ),
        (
            vec!["skills", "install", "--agent", "codex", "--output=ndjson"],
            None,
            false,
        ),
        (
            vec!["skills", "install", "--agent", "codex"],
            Some("json"),
            true,
        ),
        (
            vec!["skills", "install", "--agent", "codex"],
            Some("ndjson"),
            false,
        ),
        (vec!["skills", "install", "--agent", "codex"], None, true),
    ] {
        let output = startup_process(&args, env, &[]).await;
        assert_startup_envelope(&output, "input", 7, versioned);
    }
}

#[tokio::test]
async fn structured_startup_errors_preserve_table_help_and_version() {
    let output = startup_process(&["--output", "table", "--unknown"], Some("json"), &[]).await;
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Usage:"));
    assert!(serde_json::from_slice::<serde_json::Value>(&output.stderr).is_err());
    let output = startup_process(
        &["--output", "table", "skills", "install", "--agent", "codex"],
        None,
        &[],
    )
    .await;
    assert_eq!(output.status.code(), Some(7));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Examples:"));
    for flag in ["--help", "--version"] {
        let output = startup_process(&["--json", flag], Some("invalid"), &[]).await;
        assert!(output.status.success());
        assert!(!output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
}

#[tokio::test]
async fn structured_startup_errors_preserve_explicit_diagnostics() {
    let args = ["--json", "skills", "install", "--agent", "codex"];
    let mut progress_args = args.to_vec();
    progress_args.extend(["--progress", "ndjson"]);
    let output = startup_process(&progress_args, None, &[]).await;
    assert_eq!(output.status.code(), Some(7));
    let values: Vec<serde_json::Value> = serde_json::Deserializer::from_slice(&output.stderr)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(values.len(), 2);
    assert_eq!(values[0]["event"], "error");
    assert_eq!(values[1]["error"]["type"], "input");
    let output = startup_process(
        &args,
        None,
        &[
            ("BZR_TIMEOUT", Some("invalid")),
            ("RUST_LOG", Some("bzr=warn")),
        ],
    )
    .await;
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("ignoring invalid BZR_TIMEOUT"));
    let envelopes: Vec<serde_json::Value> = stderr
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    assert_eq!(envelopes.len(), 1);
    assert_eq!(envelopes[0]["error"]["type"], "input");
}

#[tokio::test]
async fn structured_startup_errors_preserve_default_combined_selector_warning() {
    let output = startup_process(
        &[
            "--json", "--output", "json", "skills", "install", "--agent", "codex",
        ],
        None,
        &[("RUST_LOG", None)],
    )
    .await;
    assert_eq!(output.status.code(), Some(7));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<_> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].contains("WARN"), "{stderr}");
    assert!(lines[0].contains("--json"), "{stderr}");
    assert!(lines[0].contains("--output"), "{stderr}");
    let envelope: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(envelope["schema_version"], bzr::output::SCHEMA_VERSION);
    assert_eq!(envelope["error"]["type"], "input");
    assert_eq!(envelope["error"]["exit_code"], 7);
}

#[cfg(any(unix, windows))]
#[tokio::test]
async fn structured_startup_errors_non_unicode_joined_output() {
    #[cfg(unix)]
    let invalid = {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![0xff])
    };
    #[cfg(windows)]
    let invalid = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0xd800])
    };
    let mut joined = std::ffi::OsString::from("--output=");
    joined.push(invalid);
    let args = [joined, "schema".into()];
    for env in ["table", "ndjson"] {
        let output = startup_process(&args, Some(env), &[]).await;
        assert_startup_envelope(&output, "usage", 2, true);
    }
}

#[tokio::test]
async fn saved_search_machine_cli() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for id in [42, 43] {
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("bug_id", id.to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "bugs": [{"id":id,"summary":"CLI result","status":"NEW"}]
            })))
            .expect(4)
            .mount(&mock)
            .await;
    }
    for output in ["json", "ndjson"] {
        let name = format!("cli-saved-{output}");
        for (count, id) in [(false, 42), (true, 43)] {
            let url = format!("{}/buglist.cgi?bug_id={id}", mock.uri());
            let mut args = vec![
                "bzr",
                "--output",
                output,
                "bug",
                "search",
                "--from-url",
                &url,
                "--save-as",
                &name,
            ];
            if count {
                args.push("--count");
            }
            let (result, out, err) = dispatch_cli_with_io(Some(&config_path), &args).await;
            result.unwrap();
            assert!(err.is_empty(), "{err}");
            let data = if output == "json" {
                assert_single_envelope(&out, !count);
                bzr::test_helpers::json_envelope_data(&out)
            } else {
                serde_json::from_str(&out).unwrap()
            };
            if count {
                assert_eq!(data, serde_json::json!({"count": 1}));
            } else if output == "json" {
                assert_eq!(data[0]["id"], id);
            } else {
                assert_eq!(data["id"], id);
            }
            let saved = bzr::test_helpers::load_config_at(&config_path);
            assert_eq!(
                saved.queries[&name].source_url.as_deref(),
                Some(url.as_str())
            );
            let (result, replay) = dispatch_cli_with_output(
                Some(&config_path),
                &["bzr", "--json", "query", "run", &name, "--fields", "id"],
            )
            .await;
            result.unwrap();
            assert_eq!(
                bzr::test_helpers::json_envelope_data(&replay),
                serde_json::json!([{"id":id}])
            );
        }
    }
}

#[test]
fn web_machine_cli() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config = write_config_to(
        &tmp,
        "default_server = 'public'\n[servers.public]\nurl = 'https://bugs.example.test'\n",
    );
    for format in ["json", "ndjson"] {
        for ids in [
            vec!["042"],
            vec!["alias&value", "042", "alias&value", "042"],
        ] {
            for quiet in [false, true] {
                let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_bzr"));
                command
                    .env_remove("BZR_SERVER")
                    .env_remove("BZR_TIMEOUT")
                    .env("RUST_LOG", "off")
                    .arg("--config")
                    .arg(&config)
                    .args(["--output", format]);
                if quiet {
                    command.arg("--quiet");
                }
                let output = command
                    .args(["bug", "view", "--web"])
                    .args(&ids)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{:?}", output.stderr);
                assert!(output.stderr.is_empty());
                if quiet {
                    assert!(output.stdout.is_empty());
                    continue;
                }
                let out = String::from_utf8(output.stdout).unwrap();
                let records: Vec<serde_json::Value> = if format == "json" {
                    assert_single_envelope(&out, false);
                    bzr::test_helpers::json_envelope_data(&out)
                        .as_array()
                        .unwrap()
                        .clone()
                } else {
                    out.lines()
                        .map(|s| serde_json::from_str(s).unwrap())
                        .collect()
                };
                let expected: Vec<_> = ids
                    .iter()
                    .map(|id| {
                        let encoded = if *id == "042" { "042" } else { "alias%26value" };
                        serde_json::json!({"id":id,
                        "url":format!("https://bugs.example.test/show_bug.cgi?id={encoded}")})
                    })
                    .collect();
                assert_eq!(records, expected);
            }
        }
    }
}

#[tokio::test]
async fn compound_update_recovery_distinguishes_primary_partial_and_success_receipt() {
    for format in ["json", "ndjson"] {
        for outcome in ["primary", "partial", "success"] {
            let (mock, _tmp, config_path) = setup_isolated_env().await;
            let rejected = serde_json::json!({"error":true,"code":999,"message":"write rejected"});
            let update = if outcome == "primary" {
                rejected.clone()
            } else {
                serde_json::json!({"bugs":[{
                    "id":42, "changes":{}, "last_change_time":"2026-02-03T04:05:06Z"
                }]})
            };
            Mock::given(method("PUT"))
                .and(path("/rest/bug/42"))
                .respond_with(ResponseTemplate::new(200).set_body_json(update))
                .expect(1)
                .mount(&mock)
                .await;
            Mock::given(method("GET"))
                .and(path("/rest/bug/42/comment"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "bugs":{"42":{"comments":[{"id":900,"count":1,"text":"posted once"}]}}
                })))
                .expect(u64::from(outcome != "primary"))
                .mount(&mock)
                .await;
            let tags = if outcome == "partial" {
                rejected
            } else {
                serde_json::json!(["triaged"])
            };
            Mock::given(method("PUT"))
                .and(path("/rest/bug/comment/900/tags"))
                .respond_with(ResponseTemplate::new(200).set_body_json(tags))
                .expect(u64::from(outcome != "primary"))
                .mount(&mock)
                .await;
            let (result, out, err) = dispatch_cli_with_io(
                Some(&config_path),
                &[
                    "bzr",
                    "--output",
                    format,
                    "bug",
                    "update",
                    "42",
                    "--comment",
                    "posted once",
                    "--comment-tag",
                    "triaged",
                ],
            )
            .await;
            if outcome == "primary" {
                assert_eq!(result.unwrap_err().exit_code(), 4);
                assert!(out.is_empty());
                assert!(err.is_empty());
                continue;
            }
            let data: serde_json::Value = if format == "json" {
                bzr::test_helpers::json_envelope_data(&out)
            } else {
                serde_json::from_str(&out).unwrap()
            };
            assert_eq!(data["id"], 42);
            assert_eq!(data["action"], "updated");
            assert_eq!(
                data["updates"],
                serde_json::json!([{"id":42,"outcome":"confirmed",
                "receipt":{"changes":{},"last_change_time":"2026-02-03T04:05:06Z"}}])
            );
            if outcome == "success" {
                assert!(result.is_ok());
                assert!(data.get("failed").is_none());
                assert!(err.is_empty());
            } else {
                assert_eq!(result.unwrap_err().exit_code(), 11);
                assert_eq!(data["failed"][0]["step"], "comment_tags");
                assert!(data["failed"][0]["error"]
                    .as_str()
                    .unwrap()
                    .contains("write rejected"));
                assert!(err.contains("warning:"));
                assert!(!out.contains("warning:"));
            }
        }
    }
}

#[tokio::test]
async fn compound_clone_recovery_distinguishes_primary_partial_and_success() {
    for format in ["json", "ndjson", "table"] {
        for outcome in ["primary", "partial", "success"] {
            let (mock, _tmp, config_path) = setup_isolated_env().await;
            let rejected = serde_json::json!({"error":true,"code":999,"message":"write rejected"});
            Mock::given(method("GET"))
                .and(path("/rest/bug/42"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "bugs":[{"id":42,"product":"TestProduct","component":"General",
                        "version":"1.0","summary":"source"}]
                })))
                .expect(1)
                .mount(&mock)
                .await;
            let created = if outcome == "primary" {
                rejected.clone()
            } else {
                serde_json::json!({"id":43})
            };
            Mock::given(method("POST"))
                .and(path("/rest/bug"))
                .respond_with(ResponseTemplate::new(200).set_body_json(created))
                .expect(1)
                .mount(&mock)
                .await;
            let comment = if outcome == "partial" {
                rejected
            } else {
                serde_json::json!({"id":900})
            };
            Mock::given(method("POST"))
                .and(path("/rest/bug/43/comment"))
                .respond_with(ResponseTemplate::new(200).set_body_json(comment))
                .expect(u64::from(outcome != "primary"))
                .mount(&mock)
                .await;
            let (result, out, err) = dispatch_cli_with_io(
                Some(&config_path),
                &[
                    "bzr",
                    "--output",
                    format,
                    "bug",
                    "clone",
                    "42",
                    "--description",
                    "source description",
                ],
            )
            .await;
            if outcome == "primary" {
                assert_eq!(result.unwrap_err().exit_code(), 4);
                assert!(out.is_empty());
                assert!(err.is_empty());
                continue;
            }
            if outcome == "success" {
                assert!(result.is_ok());
                assert!(err.is_empty());
            } else {
                assert_eq!(result.unwrap_err().exit_code(), 11);
                assert!(err.contains("warning:") && err.contains("43"));
                assert!(err.contains("write rejected"));
            }
            assert!(!out.contains("warning:"));
            if format == "table" {
                assert!(out.contains("Cloned bug #42 → #43"));
                continue;
            }
            let data: serde_json::Value = if format == "json" {
                bzr::test_helpers::json_envelope_data(&out)
            } else {
                serde_json::from_str(&out).unwrap()
            };
            assert_eq!(data["id"], 43);
            assert_eq!(data["action"], "created");
            if outcome == "success" {
                assert!(data.get("failed").is_none());
            } else {
                assert_eq!(data["failed"][0]["step"], "comment");
                assert!(data["failed"][0]["error"]
                    .as_str()
                    .unwrap()
                    .contains("write rejected"));
            }
        }
    }
}

#[tokio::test]
async fn recovery_dispatch_distinguishes_inline_reads_from_writes_in_both_formats() {
    for output in ["json", "ndjson"] {
        let (mock, _tmp, config) = setup_isolated_env().await;
        Mock::given(method("GET"))
            .and(path("/rest/version"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.2.0"})),
            )
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/42"))
            .respond_with(
                ResponseTemplate::new(503)
                    .insert_header("Retry-After", "70")
                    .set_body_json(
                        serde_json::json!({"error": true, "code": 12345, "message": "temporary"}),
                    ),
            )
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("PUT")).and(path("/rest/bug/42"))
            .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "70")
                .set_body_json(serde_json::json!({"error": true, "code": 12345, "message": "temporary test-key"})))
            .expect(1).mount(&mock).await;
        let uri = mock.uri();
        let read = dispatch_cli(
            Some(&config),
            &[
                "bzr",
                "--output",
                output,
                "--api",
                "rest",
                "--server-url",
                &uri,
                "bug",
                "view",
                "42",
            ],
        )
        .await
        .unwrap_err();
        let write = dispatch_cli(
            Some(&config),
            &[
                "bzr",
                "--output",
                output,
                "bug",
                "update",
                "42",
                "--summary",
                "fixture",
            ],
        )
        .await
        .unwrap_err();
        for (error, safe) in [(read, true), (write, false)] {
            let detail = error.structured_detail();
            assert_eq!(error.exit_code(), 4, "safe={safe}: {error}");
            assert_eq!(detail["transient"], true);
            assert_eq!(detail["retryable"], safe);
            assert_eq!(detail["retry_after_secs"], 70);
            assert_eq!(detail["status"], 503);
            assert!(!error.to_string().contains("test-key"));
        }
    }
}

#[tokio::test]
async fn recovery_dispatch_keeps_url_and_saved_queries_non_retryable() {
    for output in ["json", "ndjson"] {
        let (mock, _tmp, config) = setup_isolated_env().await;
        let mut saved = bzr::test_helpers::load_config_at(&config);
        let mut simple = bzr::types::SavedQuery::default();
        simple.product.push("Widget".into());
        let mut opaque = simple.clone();
        opaque
            .raw_params
            .push(("extension_filter".into(), "fixture".into()));
        saved.queries.insert("simple".into(), simple);
        saved.queries.insert("opaque".into(), opaque);
        std::fs::write(&config, toml::to_string(&saved).unwrap()).unwrap();
        Mock::given(method("GET"))
            .and(path("/rest/version"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.2.0"})),
            )
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .respond_with(ResponseTemplate::new(503).set_body_string("temporary refusal"))
            .expect(5)
            .mount(&mock)
            .await;
        let uri = mock.uri();
        let opaque_url = format!("{uri}/buglist.cgi?extension_filter=fixture");
        let simple_url = format!("{uri}/buglist.cgi?product=Widget");
        let cases: &[(&str, &[&str], bool)] = &[
            (
                "opaque URL",
                &["bug", "search", "--from-url", &opaque_url],
                false,
            ),
            (
                "simple URL",
                &["bug", "search", "--from-url", &simple_url],
                false,
            ),
            ("opaque saved query", &["query", "run", "opaque"], false),
            ("simple saved query", &["query", "run", "simple"], false),
            ("direct search", &["bug", "search", "term"], true),
        ];
        let mut failures = Vec::new();
        for (label, command, safe) in cases {
            let mut args = vec![
                "bzr",
                "--output",
                output,
                "--api",
                "rest",
                "--server-url",
                &uri,
            ];
            args.extend_from_slice(command);
            let error = dispatch_cli(Some(&config), &args).await.unwrap_err();
            failures.push((label, safe, error));
        }
        for (label, safe, error) in failures {
            assert_eq!(error.exit_code(), 5, "{label}: {error}");
            let detail = error.structured_detail();
            assert_eq!(detail["status"], 503, "{label}");
            assert_eq!(detail["transient"], true, "{label}");
            assert_eq!(detail["retryable"], *safe, "{label}");
        }
    }
}

async fn validation_field_output(
    config: &std::path::Path,
    format: &str,
    args: &[&str],
) -> std::process::Output {
    tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"))
        .env_remove("BZR_SERVER")
        .env_remove("BZR_TIMEOUT")
        .env_remove("BZR_OUTPUT")
        .env("RUST_LOG", "off")
        .env_remove("no_proxy")
        .env("NO_PROXY", "127.0.0.1,localhost")
        .arg("--config")
        .arg(config)
        .args(["--output", format])
        .args(args)
        .output()
        .await
        .unwrap()
}

fn validation_field_mismatch(
    output: &std::process::Output,
    field: Option<&str>,
    format: &str,
) -> Option<String> {
    let text = String::from_utf8_lossy(&output.stderr);
    let value: serde_json::Value = match serde_json::from_slice(&output.stderr) {
        Ok(value) => value,
        Err(error) => return Some(format!("invalid envelope: {error}: {text}")),
    };
    let error = &value["error"];
    if output.status.code() != Some(7)
        || error["type"] != "input"
        || error["exit_code"] != 7
        || error["field"].as_str() != field
        || error.get("value").is_some()
        || !output.stdout.is_empty()
        || value.get("schema_version").is_some() != (format == "json")
    {
        return Some(format!(
            "expected {field:?}, got {value}; exit {:?}",
            output.status.code()
        ));
    }
    None
}

const VALIDATION_CLI_CASES: &[(&[&str], Option<&str>)] = &[
    (&["--dry-run", "server", "info"], Some("--dry-run")),
    (&["bug", "view", "1", "--permissive"], Some("permissive")),
    (
        &["comment", "list", "1", "--permissive"],
        Some("permissive"),
    ),
    (
        &[
            "bug",
            "create",
            "--description",
            "body",
            "--component",
            "C",
            "--summary",
            "S",
        ],
        Some("product"),
    ),
    (
        &[
            "bug",
            "create",
            "--description",
            "body",
            "--product",
            "P",
            "--summary",
            "S",
        ],
        Some("component"),
    ),
    (
        &[
            "bug",
            "create",
            "--description",
            "body",
            "--product",
            "P",
            "--component",
            "C",
        ],
        Some("summary"),
    ),
    (&["bug", "resolve", "1", "--status", " "], Some("--status")),
    (&["bug", "close", "1", "--status", " "], Some("--status")),
    (&["bug", "reopen", "1", "--status", " "], Some("--status")),
    (
        &[
            "component",
            "update",
            "--product",
            " ",
            "--component",
            "C",
            "--description",
            "x",
        ],
        Some("--product"),
    ),
    (
        &[
            "component",
            "update",
            "--product",
            "P",
            "--component",
            " ",
            "--description",
            "x",
        ],
        Some("--component"),
    ),
    (
        &[
            "bug",
            "external-bug",
            "remove",
            "1",
            "--tracker",
            "7",
            "--external-id",
            " ",
        ],
        Some("--external-id"),
    ),
    (&["bug", "update", "1", "--cc-add", " "], Some("--cc-add")),
    (
        &[
            "bug",
            "update",
            "1",
            "2",
            "--alias",
            "synthetic-sensitive-alias",
        ],
        Some("--alias"),
    ),
    (
        &[
            "attachment",
            "download",
            "1",
            "2",
            "--out",
            "synthetic-file",
        ],
        Some("--out"),
    ),
    (&["bug", "tag", "1"], None),
    (&["comment", "tag", "1"], None),
];

#[tokio::test]
async fn validation_field_cli_machine_formats() {
    let (_mock, _root, config) = setup_isolated_env().await;
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        for (args, field) in VALIDATION_CLI_CASES {
            let output = validation_field_output(&config, format, args).await;
            if let Some(error) = validation_field_mismatch(&output, *field, format) {
                failures.push(format!("{args:?} {format}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_field_json_machine_formats() {
    let (_mock, root, config) = setup_isolated_env().await;
    let input = root.path().join("validation.json");
    let cases: &[(&[&str], &str, Option<&str>)] = &[
        (&["component", "create"], "[]", Some("--from-json")),
        (
            &["component", "create"],
            r#"{"product":"P","name":"C","description":"D"}"#,
            Some("default_assignee"),
        ),
        (&["bug", "create"], "[]", Some("--from-json")),
        (&["bug", "update"], "[]", Some("--from-json")),
        (&["bug", "update"], "[{\"summary\":\"x\"}]", Some("id")),
        (
            &["bug", "update"],
            "{\"id\":1,\"cc_add\":[\" \"]}",
            Some("cc_add"),
        ),
        (
            &["bug", "update"],
            "{\"id\":1,\"comment\":\" \"}",
            Some("comment"),
        ),
        (
            &["bug", "update", "1", "2"],
            "{\"alias\":\"synthetic-secret\"}",
            Some("alias"),
        ),
        (
            &["bug", "update"],
            "{\"id\":1,\"comment_file\":\"-\"}",
            Some("comment_file"),
        ),
        (&["bug", "update"], "false", Some("--from-json")),
        (&["bug", "update"], "{", Some("--from-json")),
        (
            &["bug", "update", "1"],
            "{\"id\":2,\"summary\":\"x\"}",
            None,
        ),
    ];
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        for (args, body, field) in cases {
            std::fs::write(&input, body).unwrap();
            let mut args = args.to_vec();
            args.extend(["--from-json", input.to_str().unwrap()]);
            let output = validation_field_output(&config, format, &args).await;
            if let Some(error) = validation_field_mismatch(&output, *field, format) {
                failures.push(format!("{args:?} {body} {format}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_field_explicit_bodies_and_credentialless() {
    let root = tempfile::tempdir().unwrap();
    let config = write_config_to(&root, "");
    let body = root.path().join("empty-body");
    std::fs::write(&body, " \n\t").unwrap();
    let cases: &[(&[&str], Option<&str>)] = &[
        (&["--dry-run", "server", "info"], Some("--dry-run")),
        (
            &["comment", "list", "1", "--permissive"],
            Some("permissive"),
        ),
        (&["comment", "add", "1", "--body", " "], Some("--body")),
        (
            &["comment", "add", "1", "--body-file", body.to_str().unwrap()],
            Some("--body-file"),
        ),
        (&["comment", "tag", "1"], None),
        (&["bug", "tag", "1"], None),
    ];
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        for (args, field) in cases {
            let output = validation_field_output(&config, format, args).await;
            if let Some(error) = validation_field_mismatch(&output, *field, format) {
                failures.push(format!("{args:?} {format}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_field_search_sources_and_overrides() {
    let (mock, _root, config) = setup_isolated_env().await;
    let url = format!("{}/buglist.cgi?limit=4294967295", mock.uri());
    let save = validation_field_output(
        &config,
        "json",
        &[
            "query",
            "save",
            "huge",
            "--product",
            "P",
            "--limit",
            "4294967295",
        ],
    )
    .await;
    assert!(
        save.status.success(),
        "{}",
        String::from_utf8_lossy(&save.stderr)
    );
    let cases: &[(&[&str], Option<&str>)] = &[
        (&["bug", "list", "--limit", "4294967295"], Some("--limit")),
        (&["bug", "search", "--from-url", &url], Some("--from-url")),
        (
            &["bug", "search", "--from-url", &url, "--limit", "4294967295"],
            Some("--limit"),
        ),
        (&["query", "run", "huge"], None),
        (
            &["query", "run", "huge", "--limit", "4294967295"],
            Some("--limit"),
        ),
        (
            &["bug", "search", "--from-url", "not-a-url"],
            Some("--from-url"),
        ),
        (
            &["bug", "list", "--fields", "synthetic-unknown-field"],
            Some("--fields"),
        ),
        (
            &["bug", "list", "--fields", "id", "--exclude-fields", "id"],
            None,
        ),
    ];
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        for (args, field) in cases {
            let output = validation_field_output(&config, format, args).await;
            if let Some(error) = validation_field_mismatch(&output, *field, format) {
                failures.push(format!("{args:?} {format}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_field_local_settings_and_sensitive_input() {
    let (_mock, root, config) = setup_isolated_env().await;
    let project = root.path().join("missing-project");
    let setup = [
        &["template", "save", "t", "--product", "P"][..],
        &["query", "save", "q", "--product", "P"][..],
    ];
    for args in setup {
        let output = validation_field_output(&config, "json", args).await;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let cases: &[(&[&str], Option<&str>)] = &[
        (
            &["template", "update", "t", "--clear", "invalid"],
            Some("--clear"),
        ),
        (
            &["query", "update", "q", "--clear", "invalid"],
            Some("--clear"),
        ),
        (&["config", "migrate-to-keyring", "test"], Some("--yes")),
        (
            &[
                "config",
                "set-server",
                "s",
                "--url",
                "https://example.invalid",
                "--api-key-command",
                "synthetic-private-key",
            ],
            Some("--api-key-command"),
        ),
        (
            &[
                "skills",
                "install",
                "--agent",
                "codex",
                "--project",
                project.to_str().unwrap(),
            ],
            Some("--project"),
        ),
    ];
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        for (args, field) in cases {
            let output = validation_field_output(&config, format, args).await;
            if let Some(error) = validation_field_mismatch(&output, *field, format) {
                failures.push(format!("{args:?} {format}: {error}"));
            }
            if args.contains(&"synthetic-private-key") {
                assert!(!String::from_utf8_lossy(&output.stderr).contains("synthetic-private-key"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_field_merged_lists_and_scalar_origins() {
    let (_mock, root, config) = setup_isolated_env().await;
    let input = root.path().join("validation.json");
    let fields = [
        ("comment_tags", "--comment-tag"),
        ("keywords_add", "--keywords-add"),
        ("keywords_remove", "--keywords-remove"),
        ("cc_add", "--cc-add"),
        ("cc_remove", "--cc-remove"),
        ("groups_add", "--groups-add"),
        ("groups_remove", "--groups-remove"),
        ("see_also_add", "--see-also-add"),
        ("see_also_remove", "--see-also-remove"),
    ];
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        for (member, flag) in fields {
            let body = serde_json::json!({"id":1,"comment":"synthetic-body",member:[" "]});
            std::fs::write(&input, body.to_string()).unwrap();
            for overridden in [false, true] {
                let mut args = vec!["bug", "update", "--from-json", input.to_str().unwrap()];
                if overridden {
                    args.extend([flag, " "]);
                }
                let field = if overridden { flag } else { member };
                let output = validation_field_output(&config, format, &args).await;
                if let Some(error) = validation_field_mismatch(&output, Some(field), format) {
                    failures.push(format!("{member} override={overridden} {format}: {error}"));
                }
            }
        }
        std::fs::write(
            &input,
            r#"{"id":1,"summary":"x","expect_unchanged_since":"bad"}"#,
        )
        .unwrap();
        let output = validation_field_output(
            &config,
            format,
            &["bug", "update", "--from-json", input.to_str().unwrap()],
        )
        .await;
        if let Some(error) =
            validation_field_mismatch(&output, Some("expect_unchanged_since"), format)
        {
            failures.push(error);
        }
        std::fs::write(
            &input,
            serde_json::json!({"product":"P","component":"C","summary":"S",
                "description":"body","comment_tags":[" "]})
            .to_string(),
        )
        .unwrap();
        let output = validation_field_output(
            &config,
            format,
            &["bug", "create", "--from-json", input.to_str().unwrap()],
        )
        .await;
        if let Some(error) = validation_field_mismatch(&output, Some("comment_tags"), format) {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_field_inline_auth_requires_named_server() {
    let root = tempfile::tempdir().unwrap();
    let config = write_config_to(&root, "");
    for format in ["json", "ndjson"] {
        let output = validation_field_output(
            &config,
            format,
            &["--server-url", "https://example.invalid", "auth", "logout"],
        )
        .await;
        assert_eq!(
            validation_field_mismatch(&output, Some("--server-url"), format),
            None
        );
    }
}

#[tokio::test]
async fn validation_field_review_projection_sources() {
    let (mock, _root, config) = setup_isolated_env().await;
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/bug.json")).unwrap();
    let mut projection_fields: Vec<_> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    projection_fields.push("tags".to_string());
    let excluded = projection_fields.join(",");
    let include_url = format!("{}/buglist.cgi?fields=synthetic_unknown", mock.uri());
    let exclude_url = format!("{}/buglist.cgi?exclude_fields={excluded}", mock.uri());
    let cases: &[(&[&str], Option<&str>)] = &[
        (
            &[
                "bug",
                "search",
                "--from-url",
                &include_url,
                "--fields",
                " ,\t,",
            ],
            Some("--from-url"),
        ),
        (
            &[
                "bug",
                "search",
                "--from-url",
                &exclude_url,
                "--exclude-fields",
                ",",
            ],
            Some("--from-url"),
        ),
        (
            &[
                "bug",
                "list",
                "--fields",
                ",",
                "--exclude-fields",
                &excluded,
            ],
            Some("--exclude-fields"),
        ),
        (
            &["bug", "list", "--fields", "id", "--exclude-fields", "id"],
            None,
        ),
        (
            &[
                "bug",
                "search",
                "--from-url",
                &include_url,
                "--fields",
                "other_unknown",
            ],
            Some("--fields"),
        ),
    ];
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        for (args, field) in cases {
            let output = validation_field_output(&config, format, args).await;
            if let Some(error) = validation_field_mismatch(&output, *field, format) {
                failures.push(format!("{args:?} {format}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Run bzr, check that nothing prints a part of the made-up URLs, and return output and exit code.
async fn run_without_url_secrets(
    config: &std::path::Path,
    format: &str,
    args: &[&str],
) -> (String, Option<i32>) {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"))
        .env_remove("BZR_SERVER")
        .env_remove("no_proxy")
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("RUST_LOG", "trace")
        .arg("--config")
        .arg(config)
        .args(["--no-input", "--output", format])
        .args(args)
        .output()
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    for secret in ["USR", "PWD", "VVNSOlBXRA", "QRY"] {
        assert!(!text.contains(secret), "{args:?} {format}: {text}");
    }
    (text.into_owned(), output.status.code())
}

#[tokio::test]
async fn stored_server_login_is_sent_but_never_printed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .and(header("Authorization", "Basic VVNSOlBXRA=="))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.3"})),
        )
        .expect(6..)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .and(header("Authorization", "Basic VVNSOlBXRA=="))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"extensions": {}})),
        )
        .expect(6..)
        .mount(&server)
        .await;
    let host = server.address().to_string();
    let url = format!("http://USR:PWD@{host}");
    let root = tempfile::tempdir().unwrap();
    let config = write_config_to(&root, &format!("[servers.old]\nurl = \"{url}\"\n"));

    for format in ["table", "json", "ndjson"] {
        for args in [
            &["config", "show"][..],
            &[
                "config",
                "update-server",
                "old",
                "--email",
                "a@example.test",
            ],
            &["config", "set-default", "old"],
            &["bug", "view", "1", "--web"],
            &["config", "rename-server", "old", "new"],
            &["config", "rename-server", "new", "old"],
            &["--api", "rest", "server", "info"],
            &["--server-url", &url, "--api", "rest", "server", "info"],
            &["--server-url", &url, "bug", "view", "1", "--web"],
        ] {
            let (shown, code) = run_without_url_secrets(&config, format, args).await;
            assert_eq!(code, Some(0), "{args:?} {format}: {shown}");
            if args.contains(&"--web") || args.contains(&"show") {
                assert_eq!(shown.matches(&format!("http://{host}")).count(), 1);
            }
        }
    }
    let saved = std::fs::read_to_string(&config).unwrap();
    assert!(saved.contains(&url));
}

#[tokio::test]
async fn server_url_query_and_fragment_are_sent_as_before_but_never_printed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/bz"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let root = tempfile::tempdir().unwrap();
    for (extra, mark) in [
        ("?token=QRY", "/bz?..."),
        ("#QRY", "/bz#..."),
        ("?token=QRY#QRY", "/bz?...#..."),
    ] {
        let url = format!("{}/bz{extra}", server.uri());
        let config = write_config_to(
            &root,
            &format!("default_server = \"old\"\n[servers.old]\nurl = \"{url}\"\n"),
        );
        for format in ["table", "json"] {
            let args = ["config", "show"];
            let (shown, code) = run_without_url_secrets(&config, format, &args).await;
            assert_eq!(code, Some(0), "{shown}");
            assert!(shown.contains(mark), "{shown}");
            for target in [&[][..], &["--server-url", &url]] {
                let args = [target, &["--api", "rest", "--retry", "0", "server", "info"]].concat();
                let (shown, code) = run_without_url_secrets(&config, format, &args).await;
                assert_ne!(code, Some(0), "{shown}");
                assert!(shown.contains(mark), "{shown}");
            }
        }
        let sent = server.received_requests().await.unwrap();
        let query = extra.starts_with('?');
        assert!(
            sent.last()
                .unwrap()
                .url
                .query()
                .is_some_and(|q| q.starts_with("token=QRY"))
                == query
        );
    }
}

#[tokio::test]
async fn unusable_server_logins_are_never_printed() {
    let root = tempfile::tempdir().unwrap();
    for url in [
        "http://%FFUSR:PWD@127.0.0.1:1",
        "http://:PWD%FF@127.0.0.1:1",
        "http://USR:PWD@127.0.0.1:port",
        "http://USR:PWD%40127.0.0.1:1",
        "USR@ex.test:PWD%40127.0.0.1:1",
        "USR:PWD@127.0.0.1:1",
        "htps:///USR:PWD@127.0.0.1:1",
        // A second host part, without a name to look up.
        "http://localhost:1//USR:PWD@h.test",
        r"http://localhost:1//USR:PWD\D@h.test/../x",
    ] {
        let config = write_config_to(
            &root,
            &format!("default_server = \"old\"\n[servers.old]\nurl = '{url}'\n"),
        );
        for api in ["rest", "xmlrpc"] {
            for command in [
                &["bug", "view", "1"][..],
                &["bug", "view", "1", "--web"],
                &["server", "info"],
                &["config", "show"],
            ] {
                let named = [&["--api", api][..], command].concat();
                let inline = [&["--server-url", url][..], &named].concat();
                for format in ["table", "json", "ndjson"] {
                    run_without_url_secrets(&config, format, &named).await;
                    run_without_url_secrets(&config, format, &inline).await;
                }
            }
        }
    }
}

#[tokio::test]
async fn validation_field_review_selected_document() {
    let root = tempfile::tempdir().unwrap();
    let config = write_config_to(&root, "");
    let selected = root.path().join("selected-bugzillarc");
    let cases = [
        "[DEFAULT]\napi_key=synthetic-key\n",
        "[DEFAULT]\nurl=invalid\n",
        "[http:///]\napi_key=synthetic-key\n",
        "[https://synthetic:synthetic@bugs.example.test]\napi_key=synthetic-key\n",
    ];
    for format in ["json", "ndjson"] {
        for body in cases {
            std::fs::write(&selected, body).unwrap();
            let output = validation_field_output(
                &config,
                format,
                &[
                    "config",
                    "import-bugzillarc",
                    "--path",
                    selected.to_str().unwrap(),
                ],
            )
            .await;
            assert_eq!(
                validation_field_mismatch(&output, Some("--path"), format),
                None
            );
            assert_eq!(std::fs::read_to_string(&config).unwrap(), "");
        }
        std::fs::write(&selected, "[unclosed\n").unwrap();
        let output = validation_field_output(
            &config,
            format,
            &[
                "config",
                "import-bugzillarc",
                "--path",
                selected.to_str().unwrap(),
            ],
        )
        .await;
        let value: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(value["error"]["type"], "config");
        assert!(value["error"].get("field").is_none());
        assert!(value["error"].get("value").is_none());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "");
    }
}

#[tokio::test]
async fn validation_field_review_shared_projection_cli() {
    let root = tempfile::tempdir().unwrap();
    let config = write_config_to(&root, "");
    let cases: &[(&[&str], Option<&str>)] = &[
        (
            &["field", "list", "--exclude-fields", "name,source"],
            Some("--exclude-fields"),
        ),
        (
            &[
                "field",
                "list",
                "--fields",
                ",",
                "--exclude-fields",
                "name,source",
            ],
            Some("--exclude-fields"),
        ),
        (
            &[
                "field",
                "list",
                "--fields",
                "name",
                "--exclude-fields",
                "name",
            ],
            None,
        ),
    ];
    for format in ["json", "ndjson"] {
        for (args, expected) in cases {
            let output = validation_field_output(&config, format, args).await;
            assert_eq!(validation_field_mismatch(&output, *expected, format), None);
        }
    }
}

#[tokio::test]
async fn validation_field_review_scalar_and_create_overrides() {
    let (_mock, root, config) = setup_isolated_env().await;
    let input = root.path().join("overlay.json");
    let mut failures = Vec::new();
    for format in ["json", "ndjson"] {
        std::fs::write(
            &input,
            serde_json::json!({"id":1,"summary":"x",
                "expect_unchanged_since":"2026-01-01T00:00:00Z"})
            .to_string(),
        )
        .unwrap();
        let output = validation_field_output(
            &config,
            format,
            &[
                "bug",
                "update",
                "--from-json",
                input.to_str().unwrap(),
                "--expect-unchanged-since",
                "bad",
            ],
        )
        .await;
        if let Some(error) =
            validation_field_mismatch(&output, Some("--expect-unchanged-since"), format)
        {
            failures.push(format!("CLI timestamp {format}: {error}"));
        }
        let cases = [
            (true, false, " ", "comment_tags"),
            (false, true, "synthetic-tag", "--comment-tag"),
            (true, true, "synthetic-tag", "--comment-tag"),
        ];
        for (array, overridden, tag, field) in cases {
            let body = serde_json::json!({"product":"P","component":"C","summary":"S",
                "description":"body","comment_tags":[tag]});
            let body = if array {
                serde_json::json!([body])
            } else {
                body
            };
            std::fs::write(&input, body.to_string()).unwrap();
            let mut args = vec!["bug", "create", "--from-json", input.to_str().unwrap()];
            if overridden {
                args.extend(["--comment-tag", " "]);
            }
            let output = validation_field_output(&config, format, &args).await;
            if let Some(error) = validation_field_mismatch(&output, Some(field), format) {
                failures.push(format!(
                    "array={array} override={overridden} {format}: {error}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_field_review_real_comment_file_sources() {
    let root = tempfile::tempdir().unwrap();
    let config = write_config_to(&root, "");
    let input = root.path().join("comment.json");
    let comment_file = root.path().join("blank-comment.txt");
    std::fs::write(&comment_file, " \t\n").unwrap();
    for format in ["json", "ndjson"] {
        for overridden in [false, true] {
            let body = if overridden {
                serde_json::json!({"id":1,"comment":"synthetic valid comment"})
            } else {
                serde_json::json!({"id":1,"comment_file":comment_file})
            };
            std::fs::write(&input, body.to_string()).unwrap();
            let mut args = vec!["bug", "update", "--from-json", input.to_str().unwrap()];
            if overridden {
                args.extend(["--comment-file", comment_file.to_str().unwrap()]);
            }
            let expected = if overridden {
                "--comment-file"
            } else {
                "comment_file"
            };
            let output = validation_field_output(&config, format, &args).await;
            assert_eq!(
                validation_field_mismatch(&output, Some(expected), format),
                None
            );
        }
    }
    assert_eq!(std::fs::read_to_string(&config).unwrap(), "");
    assert_eq!(std::fs::read_to_string(&comment_file).unwrap(), " \t\n");
}

#[path = "integration/bug_input_sources.rs"]
mod bug_input_sources;

#[path = "integration/attachment_previews.rs"]
mod attachment_previews;
#[path = "integration/small_mutation_previews.rs"]
mod small_mutation_previews;

fn component_update_json_process(
    config: &std::path::Path,
    source: &str,
    input: &str,
    extra: &[&str],
) -> std::process::Output {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    let mut child = Command::new(env!("CARGO_BIN_EXE_bzr"))
        .arg("--config")
        .arg(config)
        .args([
            "--json",
            "--dry-run",
            "component",
            "update",
            "--from-json",
            source,
            "--is-active",
            "false",
        ])
        .args(extra)
        .env_remove("BZR_CONFIG")
        .env_remove("BZR_SERVER")
        .env_remove("BZR_OUTPUT")
        .env_remove("BZR_NO_INPUT")
        .env_remove("BZR_TIMEOUT")
        .env("RUST_LOG", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let written = if source == "-" {
        stdin.write_all(input.as_bytes())
    } else {
        Ok(())
    };
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(
        written.is_ok(),
        "{written:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn component_update_json_cli_file_and_stdin_contracts() {
    let (tmp, config) = setup_empty_isolated_env();
    let file = tmp.path().join("input.json");
    let json = r#"{"product":"P","component":"C","is_active":true}"#;
    for from_file in [true, false] {
        for (input, flags, code) in [
            (json, Vec::new(), 0),
            (json, vec!["--product", "P", "--component", "C"], 0),
            (json, vec!["--component", "other"], 7),
            ("{", Vec::new(), 7),
        ] {
            std::fs::write(&file, input).unwrap();
            let source = if from_file {
                file.to_str().unwrap()
            } else {
                "-"
            };
            let output = component_update_json_process(&config, source, input, &flags);
            assert_eq!(
                output.status.code(),
                Some(code),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            if code == 0 {
                let data = bzr::test_helpers::json_envelope_data(
                    std::str::from_utf8(&output.stdout).unwrap(),
                );
                assert_eq!(data["product"], "P");
                assert_eq!(data["component"], "C");
                assert_eq!(
                    data["changes"],
                    serde_json::json!({
                        "description":null,"default_assignee":null,"is_active":false
                    })
                );
            } else {
                let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
                assert_eq!(error["error"]["type"], "input");
                assert!(output.stdout.is_empty());
            }
        }
    }
}

/// Run `attachment update --from-json` in the binary, with `input` on stdin.
/// Only the server that `globals` names can supply a configuration.
async fn attachment_update_json_process(
    home: &std::path::Path,
    globals: &[&str],
    source: &str,
    input: &str,
) -> std::process::Output {
    use tokio::io::AsyncWriteExt as _;
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"));
    for name in ["BZR_CONFIG", "BZR_SERVER", "BZR_OUTPUT", "BZR_TIMEOUT"] {
        command.env_remove(name);
    }
    let mut child = command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home)
        .args(globals)
        .args(["--json", "attachment", "update", "--from-json", source])
        .args(["--no-private", "--summary", "cli"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // The process may exit without reading stdin when the source is a file.
    let _ = stdin.write_all(input.as_bytes()).await;
    drop(stdin);
    child.wait_with_output().await.unwrap()
}

#[tokio::test]
async fn attachment_update_json_file_and_stdin_reach_the_request() {
    let (mock, tmp, config) = setup_isolated_env().await;
    let body = serde_json::json!({
        "summary": "cli",
        "is_obsolete": false,
        "is_private": false,
        "flags": [{"name": "review", "status": "+"}],
    });
    Mock::given(method("PUT"))
        .and(path("/rest/bug/attachment/77"))
        .and(wiremock::matchers::body_json(&body))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": [{"id": 77, "changes": {}}]
        })))
        .expect(2)
        .mount(&mock)
        .await;
    let json = r#"{"id":77,"summary":"json","is_obsolete":false,"is_private":true,
        "flags":["review+"]}"#;
    let file = tmp.path().join("update.json");
    std::fs::write(&file, json).unwrap();
    let config = config.to_str().unwrap();
    let home = tmp.path().join("home");
    for (source, input) in [(file.to_str().unwrap(), ""), ("-", json)] {
        let online = ["--config", config];
        let output = attachment_update_json_process(&home, &online, source, input).await;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        let data = bzr::test_helpers::json_envelope_data(&String::from_utf8_lossy(&output.stdout));
        assert_eq!(data["id"], 77);
        assert_eq!(data["action"], "updated");

        let offline = ["--server-url", "http://127.0.0.1:9", "--dry-run"];
        let output = attachment_update_json_process(&home, &offline, source, input).await;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        let data = bzr::test_helpers::json_envelope_data(&String::from_utf8_lossy(&output.stdout));
        assert_eq!(data["ids"], serde_json::json!([77]));
        assert_eq!(data["changes"], body);
    }
}

#[tokio::test]
async fn skills_list_binary_is_offline_and_preserves_isolated_roots() {
    let temporary = tempfile::TempDir::new().unwrap();
    let config = temporary.path().join("malformed.toml");
    let malformed = b"not = [valid toml\n";
    std::fs::write(&config, malformed).unwrap();
    let home = temporary.path().join("absent-home");
    let mut expected = None;
    for format in ["json", "ndjson", "table"] {
        let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"));
        command
            .env_clear()
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("XDG_CONFIG_HOME", &home)
            .env("BZR_CONFIG", &config)
            .current_dir(temporary.path())
            .args([
                "--server-url",
                "http://127.0.0.1:9",
                "--output",
                format,
                "skills",
                "list",
            ]);
        if let Some(profile_file) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile_file);
        }
        let output = command.output().await.unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8(output.stdout).unwrap();
        if format == "json" {
            let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
            assert_eq!(value["schema_version"], bzr::output::SCHEMA_VERSION);
            let records = value["data"].as_array().unwrap();
            assert!(!records.is_empty());
            for record in records {
                assert_eq!(record.as_object().unwrap().len(), 6);
                assert_eq!(record["installations"], serde_json::json!([]));
                assert!(!record["description"].as_str().unwrap().is_empty());
                assert_eq!(record["source_version"], env!("CARGO_PKG_VERSION"));
            }
            expected = Some(value["data"].clone());
        } else if format == "ndjson" {
            let records: Vec<serde_json::Value> = stdout
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(
                serde_json::to_value(records).unwrap(),
                expected.clone().unwrap()
            );
        } else {
            assert!(stdout.contains("SHA-256") && stdout.contains("bzr-reference"));
        }
        assert_eq!(std::fs::read(&config).unwrap(), malformed);
        assert!(!home.exists());
        assert_eq!(std::fs::read_dir(temporary.path()).unwrap().count(), 1);
    }
}

#[tokio::test]
async fn receipt_cli_primary_error_stays_on_stderr() {
    for format in ["json", "ndjson"] {
        let (mock, _tmp, config_path) = setup_isolated_env().await;
        Mock::given(method("PUT"))
            .and(path("/rest/bug/42"))
            .respond_with(
                ResponseTemplate::new(503)
                    .insert_header("Retry-After", "2")
                    .set_body_json(serde_json::json!({
                        "error":true,"code":100_500,"message":"internal"
                    })),
            )
            .expect(1)
            .mount(&mock)
            .await;
        let config = config_path.to_str().unwrap();
        let output = startup_process(
            &[
                "--config",
                config,
                "--output",
                format,
                "--retry",
                "3",
                "bug",
                "update",
                "42",
                "--comment",
                "post only once",
            ],
            None,
            &[],
        )
        .await;
        assert_eq!(output.status.code(), Some(4), "{output:?}");
        assert!(output.stdout.is_empty());
        let body: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(body.get("schema_version").is_some(), format == "json");
        assert_eq!(body["error"]["type"], "api");
        assert_eq!(body["error"]["status"], 503);
        assert_eq!(body["error"]["retry_after_secs"], 2);
        assert_eq!(body["error"]["retryable"], false);
        assert_eq!(
            body["error"]["updates"],
            serde_json::json!([
                {"id":42,"outcome":"unknown","receipt":null}
            ])
        );
    }
}

const SNAPSHOT: &str = "2026-06-19T10:00:00Z";
const EDITED: &str = "2026-06-19T11:00:00Z";

async fn mount_collision(mock: &MockServer, failure: Option<u16>) {
    use serde_json::json;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(mock)
        .await;
    for (id, stamp) in [(1, SNAPSHOT), (42, EDITED)] {
        Mock::given(path(format!("/rest/bug/{id}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"bugs":[{"id":id,"last_change_time":stamp}]})),
            )
            .mount(mock)
            .await;
    }
    let history = json!({"bugs":[{"id":42,"history":[
        {"who":"earlier","when":SNAPSHOT,"changes":[{"field_name":"priority"}]},
        {"who":"editor","when":EDITED,"changes":[
            {"field_name":"summary","removed":"old","added":"new\u{1b}\u{202e}"},
            {"field_name":"assigned_to","added":"owner"}
        ]}
    ]}]});
    let comments = json!({"comments":[
        {"id":6,"creator":"earlier","creation_time":SNAPSHOT},
        {"id":7,"creator":"writer","creation_time":EDITED,"text":"PRIVATE_SENTINEL"}
    ]});
    let responses = if failure.is_some() {
        [
            json!({"error":true,"code":102,"message":"denied Bugzilla_api_key=example1234"}),
            json!({"comments":[{"text":"PRIVATE_SENTINEL"}]}),
        ]
    } else {
        [history, comments]
    };
    for (route, body) in ["history", "comment"].into_iter().zip(responses) {
        Mock::given(path(format!("/rest/bug/42/{route}")))
            .and(query_param("new_since", SNAPSHOT))
            .respond_with(ResponseTemplate::new(failure.unwrap_or(200)).set_body_json(body))
            .mount(mock)
            .await;
    }
}

fn check_collision_entries(evidence: &serde_json::Value) {
    use serde_json::json;
    assert_eq!(
        evidence["fields"],
        json!({"status":"available","entries":[
            {"who":"editor","when":EDITED,"field":"summary","removed":"old","added":"new\u{1b}\u{202e}"},
            {"who":"editor","when":EDITED,"field":"assigned_to","removed":null,"added":"owner"}
        ]})
    );
    assert_eq!(
        evidence["comments"],
        json!({"status":"available","entries":[
            {"who":"writer","when":EDITED,"id":7}
        ]})
    );
}

fn check_collision_output(format: &str, code: i32, malformed: bool, err: &str, stdout: &str) {
    use serde_json::{json, Value};
    for text in [err, stdout] {
        for hidden in [
            "PRIVATE_SENTINEL",
            "earlier",
            "example1234",
            "\u{1b}",
            "\u{202e}",
        ] {
            assert!(!text.contains(hidden), "{text}");
        }
    }
    if format == "table" {
        assert!(stdout.is_empty());
        let tokens: &[&str] = if malformed {
            &["unavailable", "denied", "102"]
        } else {
            &[
                "editor", "summary", "old", "new", "writer", "7", EDITED, "unknown",
            ]
        };
        for token in tokens {
            assert!(err.contains(token), "{err}");
        }
        return;
    }
    let result: Value = serde_json::from_str(err).unwrap();
    assert_eq!(
        result.get("schema_version"),
        (format == "json").then_some(&json!("4.0.26"))
    );
    let evidence = if code == 11 {
        assert!(result["error"].get("evidence").is_none());
        let result: Value = serde_json::from_str(stdout).unwrap();
        let data = result.get("data").unwrap_or(&result);
        assert_eq!(data["succeeded"], json!([]));
        assert_eq!(data["failed"][0]["id"], 42);
        assert_eq!(data["failed"][0]["exit_code"], 14);
        assert_eq!(data["failed"][1]["id"], 99);
        assert!(data["failed"][1].get("evidence").is_none());
        data["failed"][0]["evidence"].clone()
    } else {
        assert!(stdout.is_empty());
        assert_eq!(result["error"]["if_match_token"], SNAPSHOT);
        result["error"]["evidence"].clone()
    };
    if malformed {
        assert_eq!(evidence["comments"]["status"], "unavailable");
        assert_eq!(evidence["fields"]["status"], "unavailable");
        assert!(evidence["fields"]["reason"]
            .as_str()
            .unwrap()
            .contains("102"));
    } else {
        check_collision_entries(&evidence);
    }
}

#[tokio::test]
async fn collision_evidence_cli_channels_and_refusal() {
    use serde_json::json;
    for failure in [None, Some(200), Some(400)] {
        let (mock, tmp, config) = setup_isolated_env().await;
        mount_collision(&mock, failure).await;
        let receipt = tmp.path().join("receipt.jsonl");
        let input = tmp.path().join("input.json");
        let row = json!({"id":42,"summary":"stale","expect_unchanged_since":SNAPSHOT});
        let batch = json!([{"id":1,"summary":"skip"},row,{"id":99,"summary":"missing",
            "expect_unchanged_since":SNAPSHOT}]);
        for format in ["json", "ndjson", "table"] {
            for (payload, code) in [(None, 14), (Some(&row), 14), (Some(&batch), 11)] {
                let mut args = vec![
                    "--config",
                    config.to_str().unwrap(),
                    "--output",
                    format,
                    "--yes",
                    "bug",
                    "update",
                    "--receipt-file",
                    receipt.to_str().unwrap(),
                ];
                if let Some(value) = payload {
                    std::fs::write(&input, value.to_string()).unwrap();
                    args.extend(["--from-json", input.to_str().unwrap()]);
                } else {
                    args.extend([
                        "1",
                        "42",
                        "--summary",
                        "stale",
                        "--expect-unchanged-since",
                        SNAPSHOT,
                    ]);
                }
                let out = startup_process(&args, None, &[]).await;
                assert_eq!(out.status.code(), Some(code), "{out:?}");
                assert!(!receipt.exists());
                let err = String::from_utf8(out.stderr).unwrap();
                let stdout = String::from_utf8(out.stdout).unwrap();
                check_collision_output(format, code, failure.is_some(), &err, &stdout);
                if failure == Some(400) {
                    assert!(format!("{err}{stdout}").contains("HTTP 400"));
                }
            }
        }
    }
}

#[tokio::test]
async fn collision_evidence_verbose_logs_omit_comment_text() {
    for failure in [None, Some(200), Some(400)] {
        let (mock, _tmp, config) = setup_isolated_env().await;
        mount_collision(&mock, failure).await;
        let out = startup_process(
            &[
                "-vvv",
                "--config",
                config.to_str().unwrap(),
                "bug",
                "update",
                "42",
                "--summary",
                "stale",
                "--expect-unchanged-since",
                SNAPSHOT,
            ],
            None,
            &[("RUST_LOG", None)],
        )
        .await;
        assert_eq!(out.status.code(), Some(14));
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("TRACE"), "{err}");
        assert!(!err.contains("PRIVATE_SENTINEL"), "{err}");
    }
}

#[tokio::test]
async fn collision_evidence_partial_history_preserves_comments_and_refusal() {
    use serde_json::json;
    let (mock, tmp, config) = setup_isolated_env().await;
    mount_collision(&mock, None).await;
    Mock::given(path("/rest/bug/42/history"))
        .and(query_param("new_since", SNAPSHOT))
        .respond_with(ResponseTemplate::new(206).set_body_json(json!({
            "bugs":[{"id":42,"history":[]}], "preview":"PRIVATE_SENTINEL"
        })))
        .with_priority(1)
        .expect(1)
        .mount(&mock)
        .await;

    let receipt = tmp.path().join("receipt.jsonl");
    let out = startup_process(
        &[
            "--config",
            config.to_str().unwrap(),
            "--json",
            "bug",
            "update",
            "42",
            "--summary",
            "stale",
            "--expect-unchanged-since",
            SNAPSHOT,
            "--receipt-file",
            receipt.to_str().unwrap(),
        ],
        None,
        &[],
    )
    .await;
    assert_eq!(out.status.code(), Some(14));
    assert!(!receipt.exists());
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(!err.contains("PRIVATE_SENTINEL"));
    let result: serde_json::Value = serde_json::from_str(&err).unwrap();
    let evidence = &result["error"]["evidence"];
    assert_eq!(
        evidence["comments"],
        json!({
            "status":"available","entries":[{"who":"writer","when":EDITED,"id":7}]
        })
    );
    assert_eq!(evidence["fields"]["status"], "unavailable");
    assert!(
        evidence["fields"]["reason"]
            .as_str()
            .unwrap()
            .contains("HTTP 206"),
        "{err}"
    );
}

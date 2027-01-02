#![expect(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::error::BzrError;
use crate::test_helpers::{setup_isolated_env, write_config_to};
use crate::ENV_LOCK;

use super::test_helpers::{load_config, mount_detection_mocks, write_config, CACHED_SERVER};

/// A JSON-format command context pointed at an explicit config path, so connect
/// resolves config without `XDG_CONFIG_HOME` and the test needs no `ENV_LOCK`.
fn ctx_at(
    config_path: &Path,
    api: Option<crate::types::ApiMode>,
) -> crate::commands::runtime::invocation::CommandContext {
    crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::OutputFormat::Json,
        api,
    )
    .with_config_path_override(Some(config_path.to_path_buf()))
}

fn write_credentialless_config(tmp: &tempfile::TempDir, server_url: &str, extra: &str) -> PathBuf {
    let config_content = format!(
        r#"
default_server = "test"

[servers.test]
url = "{server_url}"
{extra}
"#,
    );
    write_config_to(tmp, &config_content)
}

#[tokio::test]
async fn connect_client_returns_client() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    // whoami endpoint used by auth detection (already cached in the config
    // `setup_isolated_env` writes)
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&mock)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn connect_client_with_email_config_succeeds() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        "auth_method = \"header\"\napi_mode = \"rest\"\nemail = \"user@example.com\"",
    );

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&mock)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "connect_client with email config should succeed"
    );
}

#[tokio::test]
async fn connect_client_api_override_applies() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&mock)
        .await;

    // Override with XmlRpc mode — connect should still succeed
    let result =
        super::connect_and_configure(&ctx_at(&config_path, Some(crate::types::ApiMode::XmlRpc)))
            .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn connect_client_missing_server_fails() {
    let tmp = tempfile::TempDir::new().unwrap();
    // Config with no servers.
    let config_path = write_config_to(&tmp, "");

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(result.is_err());
}

/// Exercises the full orchestration: no cached auth -> probes server -> persists result.
#[tokio::test]
async fn uncached_auth_detects_and_persists() {
    let server = MockServer::start().await;

    // whoami succeeds with header auth -> detects Header auth method
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&server)
        .await;

    // version endpoint -> detects REST mode
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .mount(&server)
        .await;

    // Set up a real config file (uncached: no auth_method/api_mode) so detection
    // runs and update_locked persists back to it.
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &server.uri(), "");

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(result.is_ok(), "connect_client should succeed");

    // Verify persistence: reload from disk
    let reloaded = load_config(&config_path);
    assert_eq!(
        reloaded.servers["test"].reusable_auth_method(),
        Some(crate::types::AuthMethod::Header)
    );
    assert_eq!(
        reloaded.servers["test"].discovered_mode(),
        Some(crate::types::ApiMode::Rest)
    );
    assert_eq!(
        reloaded.servers["test"]
            .discovery_for(&server.uri())
            .unwrap()
            .server_version
            .as_deref(),
        Some("5.1.2")
    );
}

#[tokio::test]
async fn credentialless_named_server_persists_api_mode_without_auth_method() {
    let server = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_credentialless_config(&tmp, &server.uri(), "");

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "credentialless named server should connect anonymously: {:?}",
        result.err()
    );

    let reloaded = load_config(&config_path);
    let srv = &reloaded.servers["test"];
    assert_eq!(srv.auth_method, None);
    assert_eq!(
        srv.discovered_mode().or(srv.api_mode),
        Some(crate::types::ApiMode::Rest)
    );
    assert_eq!(
        srv.discovery_for(&srv.url)
            .unwrap()
            .server_version
            .as_deref(),
        Some("5.1.2")
    );

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0]
        .headers
        .get(crate::bugzilla_auth::AUTH_HEADER_NAME)
        .is_none());
    assert!(requests[0]
        .url
        .query_pairs()
        .all(|(name, _)| name != crate::bugzilla_auth::AUTH_QUERY_PARAM));
}

#[tokio::test]
async fn token_server_detects_without_auth_and_uses_rest() {
    let server = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config_to(
        &tmp,
        &format!(
            "default_server = \"token\"\n\n[servers.token]\nurl = \"{}\"\ntoken = \"login-token\"\n",
            server.uri()
        ),
    );
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;

    let client = super::connect_and_configure(&ctx_at(&config_path, None))
        .await
        .unwrap();
    assert_eq!(client.auth_mode(), crate::types::AuthMode::Token);
    let reloaded = load_config(&config_path);
    assert_eq!(
        reloaded.servers["token"].discovered_mode(),
        Some(crate::types::ApiMode::Rest)
    );
    assert!(reloaded.servers["token"].auth_method.is_none());
}

#[tokio::test]
async fn token_server_rejects_xmlrpc_override_before_network() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config_to(
        &tmp,
        "default_server = \"token\"\n\n[servers.token]\nurl = \"http://127.0.0.1:1\"\ntoken = \"login-token\"\n",
    );

    let result =
        super::connect_and_configure(&ctx_at(&config_path, Some(crate::types::ApiMode::XmlRpc)))
            .await;
    assert!(
        matches!(result.as_ref().map_err(BzrError::underlying), Err(BzrError::Config(ref message)) if message.contains("REST only")
        )
    );
}

#[tokio::test]
async fn credentialless_cached_mode_builds_anonymous_client() {
    let server = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_credentialless_config(&tmp, &server.uri(), "api_mode = \"rest\"");

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "credentialless cached mode should build an anonymous client: {:?}",
        result.err()
    );
    // A plain-HTTP cached endpoint is never probed (ADR 0141).
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn connect_client_resolves_env_backed_api_key() {
    // Retains ENV_LOCK: this test mutates the process-global BZR_TEST_API_KEY
    // that api_key_env resolution reads. Config itself is selected by explicit
    // path, so no XDG_CONFIG_HOME mutation is needed.
    let _lock = ENV_LOCK.lock().await;
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_content = format!(
        r#"
default_server = "test"

[servers.test]
url = "{}"
api_key_env = "BZR_TEST_API_KEY"
auth_method = "header"
api_mode = "rest"
"#,
        mock.uri()
    );
    let config_path = write_config_to(&tmp, &config_content);
    // SAFETY: Tests are serialized via ENV_LOCK; no other threads read this var concurrently.
    unsafe {
        std::env::set_var("BZR_TEST_API_KEY", "test-key");
    }

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&mock)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(result.is_ok(), "env-backed config should succeed");
}

/// #314 acceptance: a complete connect against an inline `--server-url` server
/// works with NO config file present, and writes none to disk.
#[tokio::test]
async fn inline_server_connects_without_config_and_persists_nothing() {
    // Retains ENV_LOCK: this test mutates the process-global BZR_INLINE_TEST_KEY
    // that the inline api_key_env resolution reads.
    let _lock = ENV_LOCK.lock().await;
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // SAFETY: Tests are serialized via ENV_LOCK; no other threads read this var concurrently.
    unsafe {
        std::env::set_var("BZR_INLINE_TEST_KEY", "inline-secret");
    }
    mount_detection_mocks(&mock).await;

    let config_path = tmp.path().join("bzr").join("config.toml");
    let inline = crate::commands::runtime::invocation::InlineServer {
        url: mock.uri(),
        api_key_env: Some("BZR_INLINE_TEST_KEY".into()),
        email: None,
        tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
    };
    let ctx = ctx_at(&config_path, None).with_inline_server(Some(inline));
    let result = super::connect_and_configure(&ctx).await;

    assert!(
        result.is_ok(),
        "inline server should connect with no config file: {:?}",
        result.err()
    );
    assert!(
        !config_path.exists(),
        "an inline connect must not create or write the config file"
    );
}

#[tokio::test]
async fn inline_credentialless_server_connects_without_config() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let config_path = tmp.path().join("bzr").join("config.toml");
    let inline = crate::commands::runtime::invocation::InlineServer {
        url: mock.uri(),
        api_key_env: None,
        email: None,
        tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
    };
    let ctx = ctx_at(&config_path, None).with_inline_server(Some(inline));
    let result = super::connect_and_configure(&ctx).await;

    assert!(
        result.is_ok(),
        "inline credentialless server should connect with no config file: {:?}",
        result.err()
    );
    assert!(
        !config_path.exists(),
        "an inline connect must not create or write the config file"
    );

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0]
        .headers
        .get(crate::bugzilla_auth::AUTH_HEADER_NAME)
        .is_none());
    assert!(requests[0]
        .url
        .query_pairs()
        .all(|(name, _)| name != crate::bugzilla_auth::AUTH_QUERY_PARAM));
}

/// An inline server whose API-key env var is unset fails with a clear config
/// error naming the variable — not a panic or a silent empty key.
#[tokio::test]
async fn inline_server_missing_env_var_is_clean_error() {
    // Retains ENV_LOCK: this test mutates the process-global BZR_INLINE_ABSENT_KEY
    // (removing it) that the inline api_key_env resolution reads.
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // SAFETY: Tests are serialized via ENV_LOCK; no other threads read this var concurrently.
    unsafe {
        std::env::remove_var("BZR_INLINE_ABSENT_KEY");
    }

    let config_path = tmp.path().join("bzr").join("config.toml");
    let inline = crate::commands::runtime::invocation::InlineServer {
        url: "https://bugzilla.example.com".into(),
        api_key_env: Some("BZR_INLINE_ABSENT_KEY".into()),
        email: None,
        tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
    };
    let ctx = ctx_at(&config_path, None).with_inline_server(Some(inline));
    let result = super::connect_and_configure(&ctx).await;

    match result {
        Err(BzrError::Config(msg)) => {
            assert!(
                msg.contains("BZR_INLINE_ABSENT_KEY"),
                "error should name the missing env var: {msg}"
            );
        }
        Err(other) => panic!("expected a Config error for the unset env var, got {other:?}"),
        Ok(_) => panic!("expected an error for the unset env var, got a client"),
    }
}

/// `tls_insecure = true` should emit a warning and still complete the
/// connect flow, exercising the warn branch around the insecure flag.
#[tokio::test]
async fn connect_client_with_tls_insecure_warns_and_succeeds() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        "auth_method = \"header\"\napi_mode = \"rest\"\ntls_insecure = true",
    );
    mount_detection_mocks(&mock).await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(result.is_ok(), "tls_insecure should still build a client");
}

/// Mount a server whose live auth detection disagrees with a cached `header`:
/// header auth is rejected (401) and query-param auth accepted (200), which is
/// the stock Bugzilla 5.0/5.2 shape the differential probe of ADR-0056 started
/// resolving to `query_param`.
async fn mount_header_rejecting_mocks(mock: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(wiremock::matchers::header("X-BUGZILLA-API-KEY", "test-key"))
        .respond_with(ResponseTemplate::new(401))
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(wiremock::matchers::query_param(
            "Bugzilla_api_key",
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .mount(mock)
        .await;
}

/// The partial-cache branch must preserve a *trusted* cached `auth_method` even
/// when re-detection would have picked a different method. Re-detection runs to
/// fill in the missing `api_mode` only. The stamp is what makes it trusted
/// (ADR-0066); without one this same fixture re-detects instead, which is the
/// companion test below.
#[tokio::test]
async fn connect_client_partial_cache_preserves_stamped_auth_method() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // Cache says "header" and is stamped; live detection will reject header
    // (401) and accept query_param (200). The cached "header" must survive.
    let endpoint = mock.uri();
    let config_path = write_config(
        &tmp,
        &endpoint,
        &format!(
            "[servers.test.discovery]\nurl = '{endpoint}'\ngeneration = 1\n\
             auth_method = 'header'\nauth_method_source = 'differential-probe'"
        ),
    );
    mount_header_rejecting_mocks(&mock).await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "partial-cache with disagreeing detection should succeed: {:?}",
        result.err()
    );

    let reloaded = load_config(&config_path);
    let srv = &reloaded.servers["test"];
    assert_eq!(
        srv.reusable_auth_method(),
        Some(crate::types::AuthMethod::Header),
        "a stamped auth_method must not be overwritten by re-detection"
    );
    assert_eq!(
        srv.discovered_mode().or(srv.api_mode),
        Some(crate::types::ApiMode::Rest)
    );
    assert_eq!(
        srv.displayed_auth().1,
        Some(crate::config::AUTH_METHOD_SOURCE_DETECTED),
        "the stamp must survive a partial-cache re-detection that skips auth"
    );
}

/// Success criterion 1 (ADR-0066): the population this issue exists for. An
/// entry carrying `auth_method = "header"` with no stamp was written before the
/// differential probe, so the next credentialed connect must re-detect it,
/// persist the corrected method, and stamp the result — without the user
/// knowing to re-run anything.
#[tokio::test]
async fn connect_client_redetects_unstamped_auth_method_and_stamps_it() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // Identical fixture to the stamped case, minus the stamp. Both `auth_method`
    // and `api_mode` are cached, so before ADR-0066 this took the full-cache arm
    // and never contacted detection at all.
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        "auth_method = \"header\"\napi_mode = \"rest\"",
    );
    mount_header_rejecting_mocks(&mock).await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "an unstamped entry should re-detect and succeed: {:?}",
        result.err()
    );

    let reloaded = load_config(&config_path);
    let srv = &reloaded.servers["test"];
    assert_eq!(
        srv.reusable_auth_method(),
        Some(crate::types::AuthMethod::QueryParam),
        "an unstamped auth_method must be re-detected, not trusted"
    );
    assert_eq!(
        srv.displayed_auth().1,
        Some(crate::config::AUTH_METHOD_SOURCE_DETECTED),
        "re-detection must stamp the value so the next connect is cached"
    );
}

/// Make `dir` non-writable and report whether that actually took effect, so a
/// test running as root (where mode bits are advisory) skips rather than fails.
#[cfg(unix)]
fn deny_writes(dir: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    let probe = dir.join(".write-probe");
    let denied = std::fs::write(&probe, b"x").is_err();
    let _ = std::fs::remove_file(&probe);
    denied
}

#[cfg(unix)]
fn allow_writes(dir: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// A server that was fully cached before ADR-0066 connected without ever
/// writing to the config file. Routing it into re-detection must not make a
/// read-only config directory — an immutable image, a read-only mount — a hard
/// failure: the detected settings are usable in memory, and the only cost of
/// not recording them is detecting again next run.
#[cfg(unix)]
#[tokio::test]
async fn unwritable_config_does_not_break_a_previously_cached_server() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        "auth_method = \"header\"\napi_mode = \"rest\"",
    );
    mount_detection_mocks(&mock).await;

    let config_dir = config_path.parent().unwrap().to_path_buf();
    if !deny_writes(&config_dir) {
        allow_writes(&config_dir);
        return; // running as root: mode bits do not deny the write
    }
    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    allow_writes(&config_dir);

    assert!(
        result.is_ok(),
        "a stamp that cannot be written must not fail the connect: {:?}",
        result.err()
    );
}

/// The complement: a genuinely uncached server still fails on an unwritable
/// config, because there the write is how the detected setting survives at all.
/// Without this, the tolerance above would silently widen to every connect.
#[cfg(unix)]
#[tokio::test]
async fn unwritable_config_still_fails_an_uncached_server() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &mock.uri(), "");
    mount_detection_mocks(&mock).await;

    let config_dir = config_path.parent().unwrap().to_path_buf();
    if !deny_writes(&config_dir) {
        allow_writes(&config_dir);
        return;
    }
    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    allow_writes(&config_dir);

    assert!(
        result.is_err(),
        "an uncached server must still report that it could not persist detection"
    );
}

/// Success criterion 4 (ADR-0066): a deliberate `--auth-method` pin is stamped
/// `"pinned"`, so a connect against a server that disagrees neither re-detects
/// nor overwrites it. This is the case a value-triggered invalidation rule
/// could not distinguish from a stale detected value.
#[tokio::test]
async fn connect_client_never_overwrites_a_pinned_auth_method() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        "auth_method = \"header\"\napi_mode = \"rest\"\nauth_method_source = \"pinned\"",
    );
    mount_header_rejecting_mocks(&mock).await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(result.is_ok(), "a pinned entry should take the cached path");

    let reloaded = load_config(&config_path);
    let srv = &reloaded.servers["test"];
    assert_eq!(
        srv.reusable_auth_method(),
        Some(crate::types::AuthMethod::Header),
        "a pinned auth_method must never be re-detected"
    );
    assert_eq!(
        srv.auth_method_source.as_deref(),
        Some(crate::config::AUTH_METHOD_SOURCE_PINNED),
        "the pin marker must not be rewritten to the detection marker"
    );
}

/// Kill `ctx.api_key.is_none() → true` mutant (mod.rs:72): when a
/// credentialed server has `api_mode` cached but no `auth_method`, it must
/// take the detect path (hits whoami + version), NOT the anonymous probe path
/// (hits HEAD only). With the mutant, the guard is always `true`, so a
/// credentialed server would silently take the anonymous probe branch and skip
/// detection entirely.
#[tokio::test]
async fn credentialed_cached_mode_only_runs_detection_not_probe() {
    let server = wiremock::MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // Credentialed server: has api_key + api_mode, but NO auth_method.
    // Real code: api_key.is_none() == false → falls to catch-all → detect.
    // Mutant: api_key.is_none() replaced by true → takes anonymous probe branch.
    let config_path = write_config(
        &tmp,
        &server.uri(),
        // api_mode cached, no auth_method — partial cache with credentials.
        "api_mode = \"rest\"",
    );

    // Detection mocks: expect whoami (auth detection) and version to be hit.
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    // Probe mock: must NOT be called when api_key is present.
    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(404))
        .expect(0)
        .mount(&server)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "credentialed server with only api_mode cached should detect and succeed: {:?}",
        result.err()
    );
}

/// `auth_method` cached but `api_mode` missing -> takes the partial-cache
/// branch in `connect_and_configure` (re-detects `api_mode`, persists
/// without overwriting `auth_method`).
#[tokio::test]
async fn connect_client_partial_cache_redetects_api_mode() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // auth_method present, api_mode missing -> partial cache branch
    let config_path = write_config(&tmp, &mock.uri(), "auth_method = \"header\"");
    mount_detection_mocks(&mock).await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "partial-cache path should re-detect api_mode and succeed"
    );

    // Verify api_mode + version got persisted but auth_method stayed Header
    let reloaded = load_config(&config_path);
    let srv = &reloaded.servers["test"];
    assert_eq!(
        srv.reusable_auth_method(),
        Some(crate::types::AuthMethod::Header)
    );
    assert_eq!(
        srv.discovered_mode().or(srv.api_mode),
        Some(crate::types::ApiMode::Rest)
    );
    assert_eq!(
        srv.discovery_for(&srv.url)
            .unwrap()
            .server_version
            .as_deref(),
        Some("5.1.2")
    );
}

/// A plain-HTTP cached endpoint performs no handshake, so the probe could
/// never reach a trust decision and is skipped (ADR 0141).
#[tokio::test]
async fn cached_http_path_skips_probe_with_default_trust() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &mock.uri(), CACHED_SERVER);

    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(404))
        .expect(0)
        .mount(&mock)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "cached http path with default trust should succeed without a probe"
    );
}

/// A saved pin on a plain-HTTP endpoint is never consulted by a handshake, so
/// the cached path skips the probe there too.
#[tokio::test]
async fn cached_http_path_skips_probe_when_pinned() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        &format!(
            "{CACHED_SERVER}\ntls_pin_sha256 = \"sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\""
        ),
    );

    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(404))
        .expect(0)
        .mount(&mock)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "cached http path with a saved pin should succeed without a probe"
    );
}

/// Cached-path with default trust where the probe fails on a non-TLS
/// transport error: the connect call should still succeed (returning
/// the cached client) because non-TLS probe failures are silent.
#[tokio::test]
async fn cached_path_proceeds_when_probe_fails_on_non_tls_error() {
    let tmp = tempfile::TempDir::new().unwrap();
    // Point the configured server at an unreachable port so probe_tls
    // returns Err with a non-TLS connection error. classify_and_handle
    // _tls_failure should return Ok(None) for that, and the cached
    // path should fall through to building the client with cached
    // settings.
    let config_path = write_config(&tmp, "https://127.0.0.1:1", CACHED_SERVER);

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "non-TLS probe failures must not block the cached path"
    );
}

/// Cached-path connect should NOT probe when verification is explicitly
/// disabled — there is no TLS error class to surface in that mode.
#[tokio::test]
async fn cached_path_skips_probe_when_insecure() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        &format!("{CACHED_SERVER}\ntls_insecure = true"),
    );

    // Assert HEAD never reaches the server when verification is off.
    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    assert!(
        result.is_ok(),
        "cached path with insecure flag should skip probe"
    );
}

/// On a cached `https` endpoint the probe runs only where it can change trust
/// (ADR 0141). The listener never answers, so a probe times out as a non-TLS
/// failure and connect proceeds; a connection left in the accept queue is the
/// evidence that the probe reached the configured endpoint.
#[tokio::test]
async fn cached_https_path_probes_only_where_trust_can_change() {
    let tmp = tempfile::TempDir::new().unwrap();
    let ca_path = tmp.path().join("ca.pem");
    let ca = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_owned()]).unwrap();
    std::fs::write(&ca_path, ca.cert.pem()).unwrap();
    let cases = [
        ("default trust", String::new(), true),
        (
            "leaf pin",
            "tls_pin_sha256 = \"sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\"".to_owned(),
            true,
        ),
        (
            "custom CA",
            format!("tls_ca_cert = {:?}", ca_path.display().to_string()),
            false,
        ),
        ("insecure", "tls_insecure = true".to_owned(), false),
    ];
    for (name, extra, expect_probe) in cases {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!(
            "https://127.0.0.1:{}",
            listener.local_addr().unwrap().port()
        );
        let case_dir = tempfile::TempDir::new().unwrap();
        let config_path = write_config(&case_dir, &url, &format!("{CACHED_SERVER}\n{extra}"));
        let ctx =
            ctx_at(&config_path, None).with_request_timeout(std::time::Duration::from_millis(200));

        let result = super::connect_and_configure(&ctx).await;

        assert!(
            result.is_ok(),
            "{name}: cached connect failed: {:?}",
            result.err()
        );
        assert_eq!(
            listener.accept().is_ok(),
            expect_probe,
            "{name}: probe connection presence"
        );
    }
}

#[tokio::test]
async fn tls_insecure_acknowledgment_warning_contract() {
    for acknowledged in [
        "",
        "tls_insecure_acknowledged = false",
        "tls_insecure_acknowledged = true",
    ] {
        let mock = MockServer::start().await;
        let tmp = tempfile::TempDir::new().unwrap();
        let config_path = write_config(&tmp, &mock.uri(), &format!(
            "auth_method = \"header\"\nauth_method_source = \"pinned\"\ntls_insecure = true\n{acknowledged}"
        ));
        mount_detection_mocks(&mock).await;
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
        super::connect_and_configure(&ctx_at(&config_path, None))
            .await
            .unwrap();
        assert_eq!(
            load_config(&config_path).servers["test"].tls_insecure_acknowledged,
            acknowledged.ends_with("true")
        );
        let output = capture.output();
        assert!(
            output.contains("API key will be sent in plaintext"),
            "{output}"
        );
        assert_eq!(
            output.contains("TLS certificate verification disabled"),
            !acknowledged.ends_with("true"),
            "{output}"
        );
        assert!(
            output.contains("auth_method cached but api_mode missing"),
            "{output}"
        );
    }
}

#[tokio::test]
async fn tls_insecure_acknowledgment_anonymous_warning_contract() {
    for acknowledged in [false, true] {
        let tmp = tempfile::TempDir::new().unwrap();
        let config_path = write_credentialless_config(
            &tmp,
            "https://example.com",
            &format!(
            "api_mode = \"rest\"\ntls_insecure = true\ntls_insecure_acknowledged = {acknowledged}"
        ),
        );
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
        super::connect_and_configure(&ctx_at(&config_path, None))
            .await
            .unwrap();
        let output = capture.output();
        assert_eq!(
            output.contains("TLS certificate verification disabled"),
            !acknowledged,
            "{output}"
        );
        assert!(output.contains("created Bugzilla client"), "{output}");
    }
}

#[tokio::test]
async fn rest_alternate_connection_policy_respects_pins_and_base_routes() {
    use crate::client::UserDetailLevel;
    use crate::config::{AUTH_METHOD_SOURCE_DETECTED, AUTH_METHOD_SOURCE_PINNED};

    for (method_name, source, base_suffix, alternate) in [
        ("header", AUTH_METHOD_SOURCE_PINNED, "", false),
        ("query_param", AUTH_METHOD_SOURCE_PINNED, "", false),
        (
            "query_param",
            AUTH_METHOD_SOURCE_DETECTED,
            "?fixture=1",
            false,
        ),
        (
            "query_param",
            AUTH_METHOD_SOURCE_DETECTED,
            "#fixture",
            false,
        ),
        (
            "query_param",
            AUTH_METHOD_SOURCE_DETECTED,
            "/bugzilla",
            true,
        ),
    ] {
        let mock = MockServer::start().await;
        let tmp = tempfile::TempDir::new().unwrap();
        let endpoint = format!("{}{base_suffix}", mock.uri());
        let (pin, discovered) = if source == AUTH_METHOD_SOURCE_PINNED {
            (
                format!("auth_method = '{method_name}'\nauth_method_source = '{source}'\n"),
                String::new(),
            )
        } else {
            (
                String::new(),
                format!("auth_method = '{method_name}'\nauth_method_source = '{source}'\n"),
            )
        };
        let config = write_config(
            &tmp,
            &endpoint,
            &format!(
                "{pin}tls_insecure = true\n[servers.test.discovery]\nurl = '{endpoint}'\n\
                 generation = 1\napi_mode = 'rest'\nserver_version = '5.2'\n{discovered}",
            ),
        );
        Mock::given(path("/bugzilla/rest/user"))
            .and(wiremock::matchers::header(
                crate::bugzilla_auth::AUTH_HEADER_NAME,
                "test-key",
            ))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"users": []})),
            )
            .expect(u64::from(alternate))
            .with_priority(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&mock)
            .await;
        let client = super::connect_and_configure(&ctx_at(&config, None))
            .await
            .unwrap();
        let result = client.search_users("fixture", UserDetailLevel::Basic).await;
        if alternate {
            assert!(result.unwrap().is_empty());
        } else {
            assert!(matches!(
                result.as_ref().map_err(BzrError::underlying),
                Err(BzrError::HttpStatus { status: 401, .. })
            ));
        }
    }
}

#[tokio::test]
async fn discovery_legacy_read_only_survives_an_unrelated_canonical_write() {
    let mock = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let config_path = write_credentialless_config(
        &tmp,
        &mock.uri(),
        "api_mode = 'rest'\nserver_version = '5.2'",
    );
    crate::config::Config::update_locked_at(Some(&config_path), |config| {
        config.default_server = Some("test".into());
        Ok(())
    })
    .unwrap();

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version":"5.2"})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let before = std::fs::read(&config_path).unwrap();
    let (capture, guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    crate::config::set_fail_after_temp(true);
    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;
    crate::config::set_fail_after_temp(false);
    drop(guard);

    assert!(result.is_ok(), "{:?}", result.err());
    assert!(capture
        .output()
        .contains("could not record re-detected auth or version settings"));
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}

#[tokio::test]
async fn discovery_connection_policy_refreshes_version_with_a_pin() {
    use crate::types::{ApiMode, AuthMethod};

    let mock = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let config_path = write_config(
        &tmp,
        &mock.uri(),
        "api_mode = 'rest'\nserver_version = '5.2'\n\
         auth_method = 'header'\nauth_method_source = 'pinned'",
    );
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .and(wiremock::matchers::header("X-BUGZILLA-API-KEY", "test-key"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version":"5.2"})),
        )
        .expect(1)
        .mount(&mock)
        .await;

    super::connect_and_configure(&ctx_at(&config_path, None))
        .await
        .unwrap();
    let saved = load_config(&config_path);
    let profile = &saved.servers["test"];
    assert_eq!(profile.pinned_auth_method(), Some(AuthMethod::Header));
    let discovery = profile.discovery_for(&mock.uri()).unwrap();
    assert_eq!(discovery.version(), Some((ApiMode::Rest, "5.2")));
    assert_eq!(discovery.auth_method, None);
}

#[tokio::test]
async fn sign_in_failure_leaves_the_saved_profile_unchanged() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&mock)
        .await;
    for saved in ["", "auth_method = \"header\"\napi_mode = \"rest\""] {
        let tmp = tempfile::TempDir::new().unwrap();
        let config_path = write_config(&tmp, &mock.uri(), saved);
        let before = std::fs::read(&config_path).unwrap();

        let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;

        let Err(error) = result else {
            panic!("detection must fail")
        };
        assert_eq!(error.exit_code(), 5, "{error}");
        assert_eq!(std::fs::read(&config_path).unwrap(), before);
    }
}

#[tokio::test]
async fn temporary_query_auth_leaves_version_but_retries_header_next_time() {
    use crate::bugzilla_auth::{AUTH_HEADER_NAME, AUTH_QUERY_PARAM};
    use crate::types::AuthMethod;
    use wiremock::matchers::{header, query_param};

    let mock = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let config = write_config(&tmp, &mock.uri(), "");
    Mock::given(path("/rest/whoami"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(path("/rest/whoami"))
        .and(query_param(AUTH_QUERY_PARAM, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":1}"#))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(path("/rest/version"))
        .and(query_param(AUTH_QUERY_PARAM, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"version":"5.3"}"#))
        .expect(2)
        .mount(&mock)
        .await;

    let first = super::connect_and_configure(&ctx_at(&config, None))
        .await
        .unwrap();
    first.server_version().await.unwrap();
    let saved = load_config(&config);
    let discovery = saved.servers["test"].discovery_for(&mock.uri()).unwrap();
    assert_eq!(discovery.auth_method, None);
    assert_eq!(discovery.auth_method_source, None);
    assert_eq!(discovery.server_version.as_deref(), Some("5.3"));
    assert!(discovery.api_mode.is_some());
    assert_eq!(mock.received_requests().await.unwrap().len(), 4);

    Mock::given(path("/rest/whoami"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":1}"#))
        .expect(1)
        .mount(&mock)
        .await;
    super::connect_and_configure(&ctx_at(&config, None))
        .await
        .unwrap();
    let recovered = load_config(&config);
    assert_eq!(
        recovered.servers["test"].reusable_auth_method(),
        Some(AuthMethod::Header)
    );
}

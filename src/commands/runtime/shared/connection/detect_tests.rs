#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::tls::TlsConfig;

use super::super::test_helpers::{
    connect_context, load_config, mount_detection_mocks, write_config,
};

const PROFILE_URL: &str = "https://example.test";

#[tokio::test]
async fn detect_with_tofu_fallback_normal_path() {
    let server = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &server.uri(), "");

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .mount(&server)
        .await;

    let tls_config = TlsConfig::default();
    let ctx = connect_context("test", &server.uri(), None, Some(config_path));
    let result = super::detect_with_tofu_fallback(&ctx, &tls_config).await;
    assert!(result.is_ok(), "normal path should succeed");
}

#[tokio::test]
async fn detection_profile_missing_name_preserves_other_profiles() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, PROFILE_URL, "# keep the other profile");
    let before = std::fs::read(&config_path).unwrap();

    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(crate::types::AuthMethod::Header),
        api_mode: crate::types::ApiMode::Rest,
        server_version: Some("5.1".into()),
        auth_method_probed: true,
    };
    let result = connect_context("nonexistent", PROFILE_URL, None, Some(config_path.clone()))
        .persist_settings(&settings, true);
    assert!(result.is_ok());

    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}

#[test]
fn detection_profile_repointed_path_preserves_bytes_and_skips_auth_warning() {
    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(
        &tmp,
        "https://example.test/replacement",
        "auth_method = 'header' # keep the replacement settings",
    );
    let before = std::fs::read(&path).unwrap();
    let ctx = connect_context(
        "test",
        "https://example.test/original",
        None,
        Some(path.clone()),
    );
    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(crate::types::AuthMethod::QueryParam),
        auth_method_probed: true,
        api_mode: crate::types::ApiMode::Rest,
        server_version: Some("5.2".into()),
    };
    let (capture, guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    ctx.persist_settings(&settings, true).unwrap();
    drop(guard);

    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(!capture.output().contains("re-detected auth method"));
}

#[test]
fn detection_profile_trailing_slashes_preserve_eligible_updates() {
    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(&tmp, "https://example.test/bugs/", "");
    let ctx = connect_context(
        "test",
        "https://example.test/bugs//",
        None,
        Some(path.clone()),
    );
    let settings = crate::client::DetectedServerSettings {
        auth_method: None,
        auth_method_probed: false,
        api_mode: crate::types::ApiMode::Rest,
        server_version: Some("5.2".into()),
    };

    ctx.persist_settings(&settings, false).unwrap();

    let config = load_config(&path);
    let srv = &config.servers["test"];
    assert_eq!(srv.discovered_mode(), Some(crate::types::ApiMode::Rest));
    assert_eq!(
        srv.discovery_for(&srv.url).unwrap().server_version,
        settings.server_version
    );
}

/// When the version probe failed (`server_version` is `None`), persistence
/// must NOT overwrite a previously-cached `api_mode` — a transient version
/// blip must not clobber a known-good mode. Only `auth_method` (when
/// `persist_auth`) may be written. Locks the "persist only when intended"
/// invariant in `persist_detected_settings`.
#[tokio::test]
async fn persist_skips_api_mode_when_version_probe_failed() {
    let tmp = tempfile::TempDir::new().unwrap();
    // Seed config with a known-good cached api_mode.
    let config_path = write_config(&tmp, PROFILE_URL, "api_mode = \"rest\"");

    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(crate::types::AuthMethod::Header),
        // Hybrid is the fallback mode produced when the version probe fails; it
        // would clobber the cached Rest mode if persisted.
        api_mode: crate::types::ApiMode::Hybrid,
        server_version: None,
        auth_method_probed: false,
    };
    connect_context("test", PROFILE_URL, None, Some(config_path.clone()))
        .persist_settings(&settings, false)
        .unwrap();

    let reloaded = load_config(&config_path);
    let srv = &reloaded.servers["test"];
    assert_eq!(
        srv.api_mode,
        Some(crate::types::ApiMode::Rest),
        "cached api_mode must survive a failed version probe"
    );
    assert_eq!(
        srv.auth_method, None,
        "persist_auth=false must not write an auth_method"
    );
}

// ── provenance stamp and change warning (ADR-0066) ────────────────

/// Persist `detected` over a `[servers.test]` entry carrying `extra`, and
/// return the reloaded entry plus everything the run logged at `warn`.
fn persist_and_capture(
    extra: &str,
    detected: Option<crate::types::AuthMethod>,
    persist_auth: bool,
) -> (crate::config::ServerConfig, String) {
    persist_and_capture_with_version(extra, detected, persist_auth, Some("5.2".into()), true)
}

/// As [`persist_and_capture`], with control over `server_version` — the local
/// signal for whether detection actually reached the server.
fn persist_and_capture_with_version(
    extra: &str,
    detected: Option<crate::types::AuthMethod>,
    persist_auth: bool,
    server_version: Option<String>,
    probed: bool,
) -> (crate::config::ServerConfig, String) {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, PROFILE_URL, extra);
    let settings = crate::client::DetectedServerSettings {
        auth_method: detected,
        api_mode: crate::types::ApiMode::Rest,
        server_version,
        auth_method_probed: probed,
    };

    let (capture, guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    connect_context("test", PROFILE_URL, None, Some(config_path.clone()))
        .persist_settings(&settings, persist_auth)
        .unwrap();
    drop(guard);

    let reloaded = load_config(&config_path);
    (reloaded.servers["test"].clone(), capture.output())
}

#[test]
fn persist_detected_stamps_the_detection_marker() {
    let (srv, _) = persist_and_capture("", Some(crate::types::AuthMethod::QueryParam), true);
    assert_eq!(
        srv.reusable_auth_method(),
        Some(crate::types::AuthMethod::QueryParam)
    );
    assert_eq!(
        srv.displayed_auth().1,
        Some(crate::config::AUTH_METHOD_SOURCE_DETECTED),
        "a persisted detection must stamp its provenance, or the next connect re-detects again"
    );
    assert!(
        srv.auth_method_is_trusted(),
        "the stamp it writes must be one it trusts on the next load"
    );
}

#[test]
fn persist_detected_warns_only_when_the_method_changed() {
    let (srv, changed) = persist_and_capture(
        "auth_method = \"header\"",
        Some(crate::types::AuthMethod::QueryParam),
        true,
    );
    assert_eq!(
        srv.reusable_auth_method(),
        Some(crate::types::AuthMethod::QueryParam)
    );
    assert!(
        changed.contains("query_param") && changed.contains("header"),
        "the warn must name both the new and the old method: {changed}"
    );
    assert!(
        changed.contains("--auth-method header"),
        "the warn must name the command that pins the old method back: {changed}"
    );
    assert_eq!(
        changed.matches("re-detected auth method").count(),
        1,
        "exactly one warn per change: {changed}"
    );

    // Confirming the cached value is the common case and must stay quiet.
    let (_, unchanged) = persist_and_capture(
        "auth_method = \"header\"",
        Some(crate::types::AuthMethod::Header),
        true,
    );
    assert!(
        !unchanged.contains("re-detected auth method"),
        "re-detection that confirms the value must not warn: {unchanged}"
    );

    // Nor must a server's first-ever detection, which overturns nothing.
    let (_, first) = persist_and_capture("", Some(crate::types::AuthMethod::QueryParam), true);
    assert!(
        !first.contains("re-detected auth method"),
        "a first detection must not warn: {first}"
    );
}

#[test]
fn persist_detected_leaves_the_stamp_alone_when_auth_is_not_persisted() {
    // The partial-cache arm re-detects only to fill in `api_mode`. It must not
    // restamp, or a `"pinned"` marker would silently become a detected one.
    let (srv, _) = persist_and_capture(
        "auth_method = \"header\"\nauth_method_source = \"pinned\"",
        Some(crate::types::AuthMethod::QueryParam),
        false,
    );
    assert_eq!(srv.auth_method, Some(crate::types::AuthMethod::Header));
    assert_eq!(
        srv.auth_method_source.as_deref(),
        Some(crate::config::AUTH_METHOD_SOURCE_PINNED)
    );
}

#[test]
fn persist_detected_does_not_stamp_an_unreachable_server() {
    // `detect_auth_method` answers `header` without probing when the server is
    // unreachable, so stamping it would mark a guess as probe-derived and
    // permanently trust it — re-creating the stale-header state ADR-0066 ends.
    // A failed version probe is the local signal that this happened.
    let (srv, _) = persist_and_capture_with_version(
        "auth_method = \"header\"",
        Some(crate::types::AuthMethod::Header),
        true,
        None,
        false,
    );
    assert_eq!(
        srv.displayed_auth().1,
        None,
        "a fallback method from an unreachable server must stay unstamped"
    );
    assert!(
        !srv.auth_method_is_trusted(),
        "leaving it unstamped is what makes the next connect retry detection"
    );
}

/// A genuinely probed method is stamped even when the version probe failed — the
/// gate is `auth_method_probed`, not `server_version` (ADR-0069).
#[test]
fn probed_method_without_version_is_stamped() {
    let (srv, _) = persist_and_capture_with_version(
        "",
        Some(crate::types::AuthMethod::QueryParam),
        true,
        None,
        true,
    );
    assert_eq!(
        srv.displayed_auth().1,
        Some(crate::config::AUTH_METHOD_SOURCE_DETECTED),
        "a genuinely probed method must be stamped even when the version probe failed"
    );
}

/// A transport-fallback method is NOT stamped even when a version is present —
/// the dangerous case ADR-0066 left open, now closed by the probe-outcome gate.
#[test]
fn fallback_method_with_version_is_not_stamped() {
    let (srv, _) = persist_and_capture_with_version(
        "",
        Some(crate::types::AuthMethod::Header),
        true,
        Some("5.1".into()),
        false,
    );
    assert_eq!(
        srv.displayed_auth().1, None,
        "a fallback method must stay unstamped even when a version is present, or it is permanently trusted"
    );
    assert!(
        !srv.auth_method_is_trusted(),
        "leaving it unstamped is what makes the next connect retry detection"
    );
}

/// A pre-stamped (trusted) entry that re-detects with a transport fallback is
/// CLEARED of its stamp — a fallback must never sit under a stale trusted marker
/// (the TOFU/pin-rotation clobber path, ADR-0069).
#[test]
fn unprobed_fallback_clears_a_stale_trusted_stamp() {
    for existing in [
        crate::config::AUTH_METHOD_SOURCE_DETECTED,
        crate::config::AUTH_METHOD_SOURCE_PINNED,
    ] {
        let (srv, _) = persist_and_capture_with_version(
            &format!("auth_method_source = \"{existing}\"\n"),
            Some(crate::types::AuthMethod::Header),
            true,
            Some("5.1".into()),
            false,
        );
        assert_eq!(
            srv.displayed_auth().1, None,
            "a transport fallback must clear a stale {existing} stamp, or it is permanently trusted"
        );
        assert!(!srv.auth_method_is_trusted());
    }
}

#[test]
fn persist_detected_leaves_the_stamp_alone_for_an_anonymous_detection() {
    // Credentialless detection yields no auth method; it must not stamp a
    // provenance for a value it did not produce.
    let (srv, _) = persist_and_capture("", None, true);
    assert_eq!(srv.auth_method, None);
    assert_eq!(srv.auth_method_source, None);
}

/// `detect_and_build_client` is the shared tail of the TOFU/rotation
/// flows: detect → persist → construct client. Drive it with a real
/// wiremock to cover lines 211-231.
#[tokio::test]
async fn detect_and_build_client_persists_and_returns_client() {
    let server = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &server.uri(), "");
    mount_detection_mocks(&server).await;

    let tls_config = TlsConfig::default();
    let ctx = connect_context("test", &server.uri(), None, Some(config_path.clone()));
    let result = super::detect_and_build_client(&ctx, &tls_config).await;
    assert!(result.is_ok(), "detect_and_build_client should succeed");

    // Verify the settings were persisted.
    let reloaded = load_config(&config_path);
    let srv = &reloaded.servers["test"];
    assert_eq!(
        srv.reusable_auth_method(),
        Some(crate::types::AuthMethod::Header)
    );
    assert_eq!(srv.discovered_mode(), Some(crate::types::ApiMode::Rest));
}

/// `detect_and_build_client` should honor an `api_override` even when the
/// server's detected mode would be different.
#[tokio::test]
async fn detect_and_build_client_respects_api_override() {
    let server = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &server.uri(), "");
    mount_detection_mocks(&server).await;

    let tls_config = TlsConfig::default();
    let ctx = connect_context(
        "test",
        &server.uri(),
        Some(crate::types::ApiMode::XmlRpc),
        Some(config_path),
    );
    let result = super::detect_and_build_client(&ctx, &tls_config).await;
    assert!(result.is_ok(), "api_override should still produce a client");
}

/// `detect_with_tofu_fallback` should propagate non-TLS errors as-is
/// (covers the catch-all `Err(e) => Err(e)` branch around line 281).
#[tokio::test]
async fn detect_with_tofu_fallback_propagates_auth_errors() {
    let server = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &server.uri(), "");

    // No mocks mounted -> wiremock returns 404 for every request.
    // detect_auth_method will exhaust whoami + valid_login (no email)
    // and return BzrError::Auth, which is not a TLS error -> propagates.
    let tls_config = TlsConfig::default();
    let ctx = connect_context("test", &server.uri(), None, Some(config_path));
    let result = super::detect_with_tofu_fallback(&ctx, &tls_config).await;
    assert!(result.is_err(), "auth failure should propagate");
}

#[test]
fn conditional_config_equal_detection_preserves_bytes_and_absent_target() {
    let tmp = tempfile::TempDir::new().unwrap();
    let path = write_config(
        &tmp,
        PROFILE_URL,
        &format!(
            "[servers.test.discovery]\nurl = '{PROFILE_URL}'\ngeneration = 1\n\
             api_mode = 'rest'\nserver_version = '5.1' # preserve this note"
        ),
    );
    let original = std::fs::read(&path).unwrap();
    let settings = crate::client::DetectedServerSettings {
        auth_method: None,
        api_mode: crate::types::ApiMode::Rest,
        server_version: Some("5.1".into()),
        auth_method_probed: false,
    };
    connect_context("test", PROFILE_URL, None, Some(path.clone()))
        .persist_settings(&settings, false)
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), original);

    let absent = tmp.path().join("absent.toml");
    connect_context("test", PROFILE_URL, None, Some(absent.clone()))
        .persist_settings(&settings, false)
        .unwrap();
    assert!(!absent.exists());
}

#[test]
fn conditional_config_writes_provenance_only_change() {
    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(
        &tmp,
        PROFILE_URL,
        "auth_method = 'header'\napi_mode = 'rest'\nserver_version = '5.1'",
    );
    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(crate::types::AuthMethod::Header),
        auth_method_probed: true,
        api_mode: crate::types::ApiMode::Rest,
        server_version: Some("5.1".into()),
    };

    connect_context("test", PROFILE_URL, None, Some(path.clone()))
        .persist_settings(&settings, true)
        .unwrap();
    assert_eq!(
        load_config(&path).servers["test"].displayed_auth().1,
        Some(crate::config::AUTH_METHOD_SOURCE_DETECTED)
    );

    let commented = format!(
        "# retain this note\n{}",
        std::fs::read_to_string(&path).unwrap()
    );
    std::fs::write(&path, &commented).unwrap();
    connect_context("test", PROFILE_URL, None, Some(path.clone()))
        .persist_settings(&settings, true)
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), commented);
}

async fn resolve_profile_for_detection(
    config_path: &std::path::Path,
) -> super::super::target::ConnectContext {
    use crate::commands::runtime::invocation::CommandContext;

    let command = CommandContext::new(None, crate::types::OutputFormat::Json, None)
        .with_config_path_override(Some(config_path.to_owned()));
    super::super::target::resolve_connect_target(&command)
        .await
        .unwrap()
        .ctx
}

#[tokio::test]
async fn explicit_auth_persistence_keeps_changed_pin_and_updates_version() {
    use crate::types::{ApiMode, AuthMethod};

    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(
        &tmp,
        PROFILE_URL,
        "auth_method = 'header'\nauth_method_source = 'pinned'",
    );
    let ctx = resolve_profile_for_detection(&path).await;
    write_config(
        &tmp,
        PROFILE_URL,
        "auth_method = 'query_param'\nauth_method_source = 'pinned'",
    );
    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(AuthMethod::Header),
        auth_method_probed: false,
        api_mode: ApiMode::Rest,
        server_version: Some("5.2".into()),
    };
    let (capture, guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    ctx.persist_settings(&settings, true).unwrap();
    drop(guard);

    let config = load_config(&path);
    let srv = &config.servers["test"];
    assert_eq!(srv.auth_method, Some(AuthMethod::QueryParam));
    assert_eq!(srv.auth_method_source.as_deref(), Some("pinned"));
    assert_eq!(srv.discovered_mode(), Some(ApiMode::Rest));
    assert_eq!(
        srv.discovery_for(&srv.url).unwrap().server_version,
        settings.server_version
    );
    assert!(!capture.output().contains("re-detected auth method"));
}

#[tokio::test]
async fn explicit_auth_persistence_keeps_new_provenance_without_rewriting() {
    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(
        &tmp,
        PROFILE_URL,
        "auth_method = 'header'\nauth_method_source = 'differential-probe'",
    );
    let ctx = resolve_profile_for_detection(&path).await;
    write_config(
        &tmp,
        PROFILE_URL,
        "auth_method = 'header'\nauth_method_source = 'pinned' # retain",
    );
    let before = std::fs::read(&path).unwrap();
    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(crate::types::AuthMethod::Header),
        auth_method_probed: true,
        api_mode: crate::types::ApiMode::Hybrid,
        server_version: None,
    };

    ctx.persist_settings(&settings, true).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn explicit_auth_persistence_preserves_an_existing_pin() {
    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(
        &tmp,
        PROFILE_URL,
        "auth_method = 'query_param'\nauth_method_source = 'pinned'",
    );
    let ctx = resolve_profile_for_detection(&path).await;
    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(crate::types::AuthMethod::Header),
        auth_method_probed: false,
        api_mode: crate::types::ApiMode::Hybrid,
        server_version: None,
    };

    ctx.persist_settings(&settings, true).unwrap();
    let config = load_config(&path);
    assert_eq!(
        config.servers["test"].auth_method,
        Some(crate::types::AuthMethod::QueryParam)
    );
    assert_eq!(
        config.servers["test"].auth_method_source.as_deref(),
        Some("pinned")
    );
}

#[test]
fn discovery_observation_consumers_preserve_legacy_warning_until_confirmed_auth() {
    use crate::types::{ApiMode, AuthMethod};

    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(
        &tmp,
        PROFILE_URL,
        "auth_method = 'header'\nauth_method_source = 'differential-probe'",
    );
    crate::config::Config::update_locked_at(Some(&path), |config| {
        config.default_server = Some("test".into());
        Ok(())
    })
    .unwrap();
    let ctx = connect_context("test", PROFILE_URL, None, Some(path.clone()));
    assert!(!load_config(&path).servers["test"].auth_method_is_trusted());

    let mut result = crate::client::DetectedServerSettings {
        auth_method: Some(AuthMethod::QueryParam),
        auth_method_probed: false,
        api_mode: ApiMode::Rest,
        server_version: Some("5.2".into()),
    };
    ctx.persist_settings(&result, true).unwrap();
    let saved = load_config(&path);
    let cache = saved.servers["test"].discovery_for(PROFILE_URL).unwrap();
    assert_eq!(cache.legacy_auth_method, Some(AuthMethod::Header));
    assert_eq!(cache.confirmed_auth(), None);

    result.auth_method_probed = true;
    result.server_version = None;
    let (capture, guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    ctx.persist_settings(&result, true).unwrap();
    drop(guard);
    assert!(capture.output().contains("query_param (was header)"));
    let saved = load_config(&path);
    let cache = saved.servers["test"].discovery_for(PROFILE_URL).unwrap();
    assert_eq!(cache.legacy_auth_method, None);
    assert_eq!(cache.confirmed_auth(), Some(AuthMethod::QueryParam));
    assert_eq!(cache.version(), Some((ApiMode::Rest, "5.2")));
}

#[test]
fn discovery_locked_merge_keeps_confirmed_auth_in_both_completion_orders() {
    use crate::types::{ApiMode, AuthMethod};

    for fallback_first in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let path = write_config(&tmp, PROFILE_URL, "");
        let first = connect_context("test", PROFILE_URL, None, Some(path.clone()));
        let second = connect_context("test", PROFILE_URL, None, Some(path.clone()));
        let confirmed = crate::client::DetectedServerSettings {
            auth_method: Some(AuthMethod::QueryParam),
            auth_method_probed: true,
            api_mode: ApiMode::Rest,
            server_version: None,
        };
        let fallback = crate::client::DetectedServerSettings {
            auth_method: Some(AuthMethod::Header),
            auth_method_probed: false,
            api_mode: ApiMode::Rest,
            server_version: Some("5.2".into()),
        };
        let (first_result, second_result) = if fallback_first {
            (&fallback, &confirmed)
        } else {
            (&confirmed, &fallback)
        };
        first.persist_settings(first_result, true).unwrap();
        second.persist_settings(second_result, true).unwrap();
        let saved = load_config(&path);
        let cache = saved.servers["test"].discovery_for(PROFILE_URL).unwrap();
        assert_eq!(cache.confirmed_auth(), Some(AuthMethod::QueryParam));
        assert_eq!(cache.version(), Some((ApiMode::Rest, "5.2")));
    }
}

#[test]
fn discovery_connection_policy_uses_the_bound_mode_before_a_live_fallback() {
    use crate::types::ApiMode;

    let mut ctx = connect_context("test", PROFILE_URL, None, None);
    let mut result = crate::client::DetectedServerSettings {
        auth_method: None,
        auth_method_probed: false,
        api_mode: ApiMode::XmlRpc,
        server_version: None,
    };
    assert_eq!(ctx.mode_after_detection(&result), ApiMode::XmlRpc);
    ctx.bound_mode = Some(ApiMode::Rest);
    assert_eq!(ctx.mode_after_detection(&result), ApiMode::Rest);
    result.server_version = Some("4.4".into());
    assert_eq!(ctx.mode_after_detection(&result), ApiMode::XmlRpc);
    ctx.api_override = Some(ApiMode::Hybrid);
    assert_eq!(ctx.mode_after_detection(&result), ApiMode::Hybrid);
}

#[tokio::test]
async fn discovery_review_reports_changed_auth_when_the_migration_cannot_write() {
    use crate::types::{ApiMode, AuthMethod};

    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(&tmp, PROFILE_URL, "auth_method = 'header'");
    let ctx = resolve_profile_for_detection(&path).await;
    let before = std::fs::read(&path).unwrap();
    let settings = crate::client::DetectedServerSettings {
        auth_method: Some(AuthMethod::QueryParam),
        auth_method_probed: true,
        api_mode: ApiMode::Rest,
        server_version: None,
    };

    let (capture, guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    crate::config::set_fail_after_temp(true);
    let result = ctx.persist_settings(&settings, true);
    crate::config::set_fail_after_temp(false);
    drop(guard);

    assert!(result.is_ok());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(capture.output().contains("query_param (was header)"));
}

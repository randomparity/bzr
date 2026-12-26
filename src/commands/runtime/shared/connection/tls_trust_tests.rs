#![expect(clippy::unwrap_used, clippy::panic)]

use crate::error::BzrError;
use crate::tls::TlsConfig;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::super::test_helpers::{connect_context, write_config};

#[test]
fn should_offer_tofu_false_when_insecure() {
    let tls = TlsConfig {
        insecure: true,
        ..Default::default()
    };
    let err = BzrError::Config("test".into());
    assert!(!super::should_offer_tofu(&err, &tls));
}

#[test]
fn should_offer_tofu_false_when_pin_configured() {
    let tls = TlsConfig {
        pin_sha256: Some("sha256//test".into()),
        ..Default::default()
    };
    let err = BzrError::Config("test".into());
    assert!(!super::should_offer_tofu(&err, &tls));
}

#[test]
fn should_offer_tofu_false_when_ca_configured() {
    let tls = TlsConfig {
        ca_cert_path: Some("/path".into()),
        ..Default::default()
    };
    let err = BzrError::Config("test".into());
    assert!(!super::should_offer_tofu(&err, &tls));
}

#[test]
fn should_offer_tofu_false_for_non_http_error() {
    let tls = TlsConfig::default();
    let err = BzrError::Config("not an HTTP error".into());
    assert!(!super::should_offer_tofu(&err, &tls));
}

/// `handle_tofu` calls `probe_server_cert`, which must hit a real TLS
/// endpoint. Pointing it at an unreachable port exercises the early
/// failure path (`probe_server_cert` returns `Err`), covering the entry
/// of `handle_tofu`.
#[tokio::test]
async fn handle_tofu_returns_error_when_probe_fails() {
    let tmp = tempfile::TempDir::new().unwrap();
    // Use an unreachable HTTPS URL so probe_server_cert fails fast.
    let config_path = write_config(&tmp, "https://127.0.0.1:1", "");

    let ctx = connect_context("test", "https://127.0.0.1:1", None, Some(config_path));
    let result = super::handle_tofu(&ctx).await;
    assert!(
        result.is_err(),
        "handle_tofu should propagate probe failure"
    );
}

/// The request that reads the certificate carries no login; a request to the then trusted server
/// does.
#[tokio::test]
async fn trusted_certificate_requests_send_the_login() {
    let (url, pin, server) = crate::client::test_helpers::recording_tls_server(2);
    let url = format!("{}/bz", url.replace("://", "://USR:PWD@"));
    let ctx = connect_context("test", &url, None, None);
    let mut tls = TlsConfig::default();
    super::pin_current_cert_for_session(&ctx, &mut tls)
        .await
        .unwrap();
    assert_eq!(tls.pin_sha256.as_deref(), Some(pin.as_str()));
    super::probe_tls(&url, &tls, ctx.request_timeout)
        .await
        .unwrap();
    let heads = server.join().unwrap();
    assert!(heads[0].starts_with("HEAD / "), "{}", heads[0]);
    assert!(!heads[0].contains("VVNSOlBXRA=="), "{}", heads[0]);
    assert!(heads[1].starts_with("HEAD /bz "), "{}", heads[1]);
    assert!(heads[1].contains("Basic VVNSOlBXRA=="), "{}", heads[1]);
}

/// The probe requests the server URL itself, so its whole query is hidden.
#[tokio::test]
async fn probe_tls_error_never_holds_the_query() {
    let error = super::probe_tls(
        "https://USR:PWD@127.0.0.1:1/rest/x?token=SEC",
        &TlsConfig::default(),
        std::time::Duration::from_secs(5),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(error.contains("https://127.0.0.1:1/rest/x?...)"), "{error}");
}

/// `handle_pin_rotation` prompts the user; in non-interactive tests
/// `prompt_rotation` returns `false`, so the function must return a
/// "rotation rejected" config error covering lines 168-174.
#[tokio::test]
async fn handle_pin_rotation_rejects_in_noninteractive() {
    let tmp = tempfile::TempDir::new().unwrap();
    // `prompt_rotation` returns false non-interactively, so this errors before
    // any network/DNS — no name resolution, hence no ENV_LOCK.
    let config_path = write_config(
        &tmp,
        "https://example.test",
        "tls_pin_sha256 = \"sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\"\n\
         tls_pin_issuer = \"CN=Old\"",
    );

    let ctx = connect_context("test", "https://example.test", None, Some(config_path));
    let result = super::handle_pin_rotation(
        &ctx,
        "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "sha256//BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=",
        "CN=New",
    )
    .await;
    match result {
        Err(BzrError::Config(msg)) => {
            assert!(
                msg.contains("rotation rejected"),
                "should be rotation-rejected error: {msg}"
            );
        }
        Err(other) => panic!("expected Config error, got {other:?}"),
        Ok(_) => panic!("expected error, got Ok"),
    }
}

/// `should_offer_tofu` returns false for an `Http` error that does not
/// look like a TLS cert error. Construct a real reqwest error by
/// connecting plain HTTP to a wiremock URL with `connect_timeout` set
/// to a tiny value, then asserting on the predicate.
#[tokio::test]
async fn should_offer_tofu_false_for_non_tls_http_error() {
    // Build a real reqwest::Error by failing to connect to an
    // unreachable address. This is not a TLS error (plain HTTP), so
    // is_tls_cert_error should be false.
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_millis(50))
        .build()
        .unwrap();
    let err = client
        .get("http://127.0.0.1:1/unreachable")
        .send()
        .await
        .unwrap_err();
    let bzr_err = BzrError::Http(err);
    let tls = TlsConfig::default();
    assert!(!super::should_offer_tofu(&bzr_err, &tls));
}

#[test]
fn tls_uses_default_trust_true_for_default_config() {
    assert!(super::tls_uses_default_trust(&TlsConfig::default()));
}

#[test]
fn tls_uses_default_trust_false_when_insecure() {
    let tls = TlsConfig {
        insecure: true,
        ..Default::default()
    };
    assert!(!super::tls_uses_default_trust(&tls));
}

#[test]
fn tls_uses_default_trust_false_when_ca_cert_set() {
    let tls = TlsConfig {
        ca_cert_path: Some("/path/to/ca.pem".into()),
        ..Default::default()
    };
    assert!(!super::tls_uses_default_trust(&tls));
}

#[test]
fn tls_uses_default_trust_false_when_pin_set() {
    let tls = TlsConfig {
        pin_sha256: Some("sha256//AAAA".into()),
        ..Default::default()
    };
    assert!(!super::tls_uses_default_trust(&tls));
}

/// `classify_and_handle_tls_failure` must silently pass through non-TLS
/// transport errors so the cached-path probe doesn't block on transient
/// network issues. The actual command will surface the same error with
/// full request context.
#[tokio::test]
async fn classify_and_handle_tls_failure_returns_none_for_non_tls_error() {
    // Build a real reqwest::Error from a connection failure — error
    // chain contains no TLS markers, so all three predicates miss.
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_millis(50))
        .build()
        .unwrap();
    let err = client
        .get("http://127.0.0.1:1/unreachable")
        .send()
        .await
        .unwrap_err();
    let bzr_err = BzrError::Http(err);

    let tls_config = TlsConfig::default();
    let ctx = connect_context("test", "http://127.0.0.1:1/unreachable", None, None);
    let result = super::classify_and_handle_tls_failure(&bzr_err, &ctx, &tls_config).await;
    match result {
        Ok(None) => {}
        Ok(Some(_)) => panic!("expected Ok(None) for non-TLS error, got Some(client)"),
        Err(e) => panic!("expected Ok(None) for non-TLS error, got Err: {e}"),
    }
}

/// `probe_tls` must return `Err` (wrapped in `BzrError::Http`) when the
/// underlying request fails on transport. The cached-path branch then
/// delegates to `classify_and_handle_tls_failure`, which for non-TLS
/// errors returns `Ok(None)` and the cached values flow through.
#[tokio::test]
async fn probe_tls_returns_err_on_unreachable_address() {
    let tls_config = TlsConfig::default();
    let result = super::probe_tls(
        "http://127.0.0.1:1/unreachable",
        &tls_config,
        crate::http::REQUEST_TIMEOUT,
    )
    .await;
    match result {
        Err(BzrError::Http(_)) => {}
        Err(other) => panic!("expected Http error, got {other:?}"),
        Ok(()) => panic!("expected probe to fail against unreachable address"),
    }
}

#[test]
fn conditional_config_pin_writes_only_changed_fields() {
    use crate::config::{ConfigChange, ServerConfig};
    let mut server = ServerConfig::default();
    let pin = "fixture-pin";
    let issuer = "fixture-issuer";
    assert_eq!(
        super::set_first_use_pin(&mut server, pin.into(), issuer.into(), Some("first".into())),
        ConfigChange::Write
    );
    assert_eq!(
        super::set_first_use_pin(&mut server, pin.into(), issuer.into(), Some("first".into())),
        ConfigChange::Skip
    );
    assert_eq!(
        super::set_first_use_pin(&mut server, pin.into(), issuer.into(), None),
        ConfigChange::Write
    );
    assert!(server.tls_pin_issuer_der.is_none());
    server.tls_pin_issuer_der = Some("retained".into());
    assert_eq!(
        super::set_pin(&mut server, pin.into(), "rotated".into()),
        ConfigChange::Write
    );
    assert_eq!(server.tls_pin_issuer_der.as_deref(), Some("retained"));
    assert_eq!(
        super::set_pin(&mut server, pin.into(), "rotated".into()),
        ConfigChange::Skip
    );
}

#[test]
fn conditional_config_writes_fingerprint_only_change() {
    use crate::config::{ConfigChange, ServerConfig};
    let mut server = ServerConfig {
        tls_pin_sha256: Some("old-fingerprint".into()),
        tls_pin_issuer: Some("fixture-issuer".into()),
        tls_pin_issuer_der: Some("fixture-der".into()),
        ..ServerConfig::default()
    };

    let change = super::set_pin(
        &mut server,
        "new-fingerprint".into(),
        "fixture-issuer".into(),
    );

    assert_eq!(change, ConfigChange::Write);
    assert_eq!(server.tls_pin_sha256.as_deref(), Some("new-fingerprint"));
    assert_eq!(server.tls_pin_issuer_der.as_deref(), Some("fixture-der"));
    assert_eq!(server.tls_pin_issuer.as_deref(), Some("fixture-issuer"));
    assert_eq!(
        super::set_pin(
            &mut server,
            "new-fingerprint".into(),
            "fixture-issuer".into()
        ),
        ConfigChange::Skip
    );
}

const ROTATED_PIN: &str = "sha256//AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";

#[test]
fn persist_rotated_pin_keeps_matching_issuer_and_is_idempotent() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        "https://example.com/bugs/",
        "tls_pin_issuer_der = \"matching issuer DER\"",
    );
    let ctx = connect_context(
        "test",
        "https://example.com/bugs",
        None,
        Some(config_path.clone()),
    );
    let issuer = super::persist_rotated_pin(&ctx, ROTATED_PIN, "rotated issuer").unwrap();
    assert_eq!(issuer.as_deref(), Some("matching issuer DER"));
    let config = crate::config::Config::load_at(Some(&config_path)).unwrap();
    let server = &config.servers["test"];
    assert_eq!(server.tls_pin_sha256.as_deref(), Some(ROTATED_PIN));
    assert_eq!(server.tls_pin_issuer.as_deref(), Some("rotated issuer"));
    assert_eq!(server.tls_pin_issuer_der, issuer);
    let contents = std::fs::read_to_string(&config_path).unwrap();
    std::fs::write(
        &config_path,
        format!("# Preserve retry formatting\n{contents}"),
    )
    .unwrap();
    let before = std::fs::read(&config_path).unwrap();
    assert_eq!(
        super::persist_rotated_pin(&ctx, ROTATED_PIN, "rotated issuer").unwrap(),
        issuer
    );
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}

#[test]
fn persist_rotated_pin_does_not_borrow_replacement_issuer() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        "https://replacement.example.com/bugs",
        "# Replacement metadata\ntls_pin_issuer_der = \"replacement issuer DER\"",
    );
    let ctx = connect_context(
        "test",
        "https://example.com/bugs",
        None,
        Some(config_path.clone()),
    );
    let before = std::fs::read(&config_path).unwrap();
    assert_eq!(
        super::persist_rotated_pin(&ctx, ROTATED_PIN, "old endpoint issuer").unwrap(),
        None
    );
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}

#[test]
fn persist_rotated_pin_skips_removed_profile() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        "# Profile removed\n[servers.other]\nurl = \"https://other.example.com\"\n",
    );
    let ctx = connect_context(
        "test",
        "https://example.com",
        None,
        Some(config_path.clone()),
    );
    let before = std::fs::read(&config_path).unwrap();
    assert_eq!(
        super::persist_rotated_pin(&ctx, ROTATED_PIN, "accepted issuer").unwrap(),
        None
    );
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}

#[test]
fn persist_rotated_pin_inline_does_not_read_or_write_config() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(
        &tmp,
        "https://example.com",
        "tls_pin_issuer_der = \"saved issuer DER\"",
    );
    let mut ctx = connect_context(
        "test",
        "https://example.com",
        None,
        Some(config_path.clone()),
    );
    ctx.persist = false;
    let before = std::fs::read(&config_path).unwrap();
    assert_eq!(
        super::persist_rotated_pin(&ctx, ROTATED_PIN, "accepted issuer").unwrap(),
        None
    );
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
    ctx.config_path_override = Some(tmp.path().join("absent/config.toml"));
    assert_eq!(
        super::persist_rotated_pin(&ctx, ROTATED_PIN, "accepted issuer").unwrap(),
        None
    );
    assert!(!tmp.path().join("absent").exists());
}

#[test]
fn persist_rotated_pin_propagates_config_errors() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(&tmp, "malformed TOML");
    let ctx = connect_context("test", "https://example.com", None, Some(config_path));
    assert!(super::persist_rotated_pin(&ctx, ROTATED_PIN, "accepted issuer").is_err());
}

#[test]
fn cached_probe_can_decide_trust_matches_trust_inputs() {
    let default = TlsConfig::default();
    let pinned = TlsConfig {
        pin_sha256: Some("sha256//test".into()),
        ..Default::default()
    };
    let custom_ca = TlsConfig {
        ca_cert_path: Some("/path/ca.pem".into()),
        ..Default::default()
    };
    let insecure = TlsConfig {
        insecure: true,
        ..Default::default()
    };
    let cases = [
        ("https://bz.example", &default, true),
        ("https://bz.example", &pinned, true),
        ("https://bz.example", &custom_ca, false),
        ("https://bz.example", &insecure, false),
        ("http://bz.example", &default, false),
        ("HTTP://bz.example", &pinned, false),
        ("not a url", &default, true),
    ];
    for (url, tls, expected) in cases {
        assert_eq!(
            super::cached_probe_can_decide_trust(url, tls),
            expected,
            "{url} with {tls:?}"
        );
    }
}

/// The probe must not follow redirects: a 301 to another host would make a
/// first-use or rotation prompt describe one endpoint while trusting another.
#[tokio::test]
async fn probe_tls_does_not_follow_redirects() {
    let primary = MockServer::start().await;
    let secondary = MockServer::start().await;
    Mock::given(method("HEAD"))
        .respond_with(
            ResponseTemplate::new(301).insert_header("Location", secondary.uri().as_str()),
        )
        .expect(1)
        .mount(&primary)
        .await;
    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&secondary)
        .await;

    let result = super::probe_tls(
        &primary.uri(),
        &TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .await;

    assert!(result.is_ok(), "a 301 completes the probe: {result:?}");
}

#[tokio::test]
async fn no_input_cached_pin_refusals_keep_config_unchanged() {
    for issuer_change in [false, true] {
        let (url, tls, thread) =
            crate::client::test_helpers::pin_refusal_server(false, issuer_change);
        let tmp = tempfile::tempdir().unwrap();
        let config = write_config(&tmp, &url, "");
        let before = std::fs::read(&config).unwrap();
        let mut ctx = connect_context("test", &url, None, Some(config.clone()));
        ctx.no_input = true;
        let error = super::probe_cached_connection(&ctx, &tls)
            .await
            .err()
            .unwrap();
        thread.join().unwrap();
        assert_eq!(error.exit_code(), 13);
        assert_eq!(std::fs::read(config).unwrap(), before);
    }
}

#[tokio::test]
async fn no_input_cached_certificate_failure_stays_original() {
    let (url, _pin, thread) = crate::client::test_helpers::pin_refusal_server(false, false);
    let tmp = tempfile::tempdir().unwrap();
    let path = write_config(&tmp, &url, "");
    let before = std::fs::read(&path).unwrap();
    let mut ctx = connect_context("test", &url, None, Some(path.clone()));
    ctx.no_input = true;
    let result = super::probe_cached_connection(&ctx, &TlsConfig::default()).await;
    thread.join().unwrap();
    let error = result.err().unwrap();
    assert_eq!(error.exit_code(), 5);
    let BzrError::Http(error) = error else {
        panic!("original HTTP error was replaced");
    };
    assert!(crate::tls::is_tls_cert_error(&error));
    assert_eq!(std::fs::read(path).unwrap(), before);
}

#[tokio::test]
async fn no_input_tls_default_profile_token_discovery_keeps_resolved_server_and_state() {
    use crate::client::test_helpers::{TlsRefusal, TlsSequence};
    let fixture = TlsSequence::new(vec![], TlsRefusal::Pin);
    let tmp = tempfile::tempdir().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        &format!(
            "default_server = 'resolved-profile'\n[servers.resolved-profile]\nurl = '{}'\n\
         token = 'synthetic-token'\ntls_pin_sha256 = '{}'\n",
            fixture.url,
            fixture.tls.pin_sha256.as_deref().unwrap(),
        ),
    );
    let before = std::fs::read(&config_path).unwrap();
    let ctx = crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::OutputFormat::Json,
        None,
    )
    .with_config_path_override(Some(config_path.clone()))
    .with_no_input(true)
    .with_retry_max(1);
    let error = super::super::connect_and_configure(&ctx)
        .await
        .err()
        .unwrap();
    let BzrError::PinMismatch {
        server,
        expected,
        actual,
    } = error
    else {
        panic!("expected typed pin mismatch");
    };
    assert_eq!(server, "resolved-profile");
    assert_ne!(expected, actual);
    assert_eq!(fixture.attempts(), 1);
    assert_eq!(std::fs::read(config_path).unwrap(), before);
}

/// Without a server failure before it, a certificate error still offers first-use trust.
#[tokio::test]
async fn sign_in_certificate_error_still_offers_first_use_trust() {
    use crate::client::test_helpers::{TlsRefusal, TlsSequence};
    let fixture = TlsSequence::new(vec![], TlsRefusal::Certificate);
    let tls = TlsConfig::default();
    let error = crate::client::detect_server_settings(
        &fixture.url,
        "test-key",
        None,
        &tls,
        std::time::Duration::from_secs(3),
    )
    .await
    .unwrap_err();
    assert!(super::should_offer_tofu(&error, &tls), "{error}");
}

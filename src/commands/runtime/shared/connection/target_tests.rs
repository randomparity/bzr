#![expect(clippy::unwrap_used)]

use std::path::PathBuf;

fn make_ctx(
    email: Option<&str>,
    url: &str,
    persist: bool,
    config_path: Option<PathBuf>,
) -> super::ConnectContext {
    super::ConnectContext {
        server_name: "test".into(),
        url: url.into(),
        initial_auth_pin: None,
        initial_cached_auth: None,
        prior_auth_for_diagnostic: None,
        bound_mode: None,
        best_effort_settings: false,
        api_key: None,
        token: None,
        email: email.map(str::to_owned),
        api_override: None,
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
        config_path_override: config_path,
        persist,
        no_input: false,
    }
}

// ── email_hint accessor ───────────────────────────────────────────

#[test]
fn email_hint_returns_some_when_email_is_set() {
    // Kills `email_hint -> None` / `Some("")` / `Some("xyzzy")` mutants.
    let ctx = make_ctx(Some("user@example.com"), "https://example.com", false, None);
    assert_eq!(ctx.email_hint(), Some("user@example.com"));
}

#[test]
fn email_hint_returns_none_when_email_is_absent() {
    let ctx = make_ctx(None, "https://example.com", false, None);
    assert_eq!(ctx.email_hint(), None);
}

// ── hostname accessor ─────────────────────────────────────────────

#[test]
fn hostname_returns_extracted_host_not_constant() {
    // Kills `hostname -> String::new()` / `"xyzzy".into()` mutants: assert
    // different URLs yield different hostnames and match the real host part.
    let ctx_a = make_ctx(None, "https://bugzilla.example.com/", false, None);
    let ctx_b = make_ctx(None, "https://other.example.org:8080/", false, None);

    assert_eq!(ctx_a.hostname(), "bugzilla.example.com");
    assert_eq!(ctx_b.hostname(), "other.example.org");
    assert_ne!(ctx_a.hostname(), ctx_b.hostname());
    // Neither can be an empty string or the literal "xyzzy".
    assert!(!ctx_a.hostname().is_empty());
    assert_ne!(ctx_a.hostname(), "xyzzy");
}

// ── persist_pin_update ────────────────────────────────────────────────

#[test]
fn persist_pin_update_runs_mutator_when_persist_is_true() {
    // Kills `persist_pin_update -> Ok(())` mutant: verifies the mutator closure
    // actually executes and its change lands in the config file.
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        r#"
default_server = "test"

[servers.test]
url = "https://example.com"
api_key = "test-key"
auth_method = "header"
api_mode = "rest"
"#,
    );

    let ctx = make_ctx(None, "https://example.com", true, Some(config_path.clone()));

    // Use persist_pin_update to record an issuer.
    ctx.persist_pin_update(|srv| {
        srv.tls_pin_issuer = Some("CN=Example CA".into());
        crate::config::ConfigChange::Write
    })
    .unwrap();

    // Reload and confirm the mutator ran.
    let reloaded = crate::config::Config::load_at(Some(&config_path)).unwrap();
    assert_eq!(
        reloaded.servers["test"].tls_pin_issuer.as_deref(),
        Some("CN=Example CA"),
        "persist_pin_update must execute the mutator when persist=true"
    );
}

#[test]
fn persist_pin_update_skips_mutator_when_persist_is_false() {
    // A no-op when persist=false (inline servers): mutator must not fire.
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        r#"
default_server = "test"

[servers.test]
url = "https://example.com"
api_key = "test-key"
auth_method = "header"
api_mode = "rest"
"#,
    );

    let ctx = make_ctx(
        None,
        "https://example.com",
        false,
        Some(config_path.clone()),
    );

    ctx.persist_pin_update(|srv| {
        srv.tls_pin_issuer = Some("SHOULD_NOT_APPEAR".into());
        crate::config::ConfigChange::Write
    })
    .unwrap();

    let reloaded = crate::config::Config::load_at(Some(&config_path)).unwrap();
    assert_eq!(
        reloaded.servers["test"].tls_pin_issuer, None,
        "persist_pin_update must not run the mutator when persist=false"
    );
}

// ── resolve_connect_target email field ───────────────────────────

#[tokio::test]
async fn resolve_connect_target_inline_server_carries_email() {
    // Kills the `delete field email from ServerConfig` mutant in
    // `resolve_connect_target`: asserts that an inline server's email flows
    // into the ConnectContext so it reaches email_hint().
    let inline = crate::commands::runtime::invocation::InlineServer {
        url: "https://bugzilla.example.com".into(),
        api_key_env: None,
        email: Some("user@example.com".into()),
        tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
    };
    let ctx_cmd = crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::OutputFormat::Json,
        None,
    )
    .with_inline_server(Some(inline));

    let target = super::resolve_connect_target(&ctx_cmd).await.unwrap();
    assert_eq!(
        target.ctx.email_hint(),
        Some("user@example.com"),
        "email from inline server must appear in ConnectContext.email_hint()"
    );
}

#[tokio::test]
async fn resolve_connect_target_inline_server_is_ephemeral_and_uncached() {
    let inline = crate::commands::runtime::invocation::InlineServer {
        url: "https://bugzilla.example.com".into(),
        api_key_env: None,
        email: Some("user@example.com".into()),
        tls: crate::commands::runtime::invocation::InlineTlsOptions {
            pin_now: true,
            ..Default::default()
        },
    };
    let ctx_cmd = crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::OutputFormat::Json,
        Some(crate::types::ApiMode::Rest),
    )
    .with_config_path_override(Some(PathBuf::from("/tmp/must-not-be-read.toml")))
    .with_inline_server(Some(inline));

    let target = super::resolve_connect_target(&ctx_cmd).await.unwrap();

    assert!(!target.ctx.persist);
    assert!(target.ctx.config_path_override.is_none());
    assert_eq!(target.ctx.api_override, Some(crate::types::ApiMode::Rest));
    assert_eq!(target.cached_auth, None);
    assert_eq!(target.cached_mode, None);
    assert!(target.pin_current_cert);
}

#[tokio::test]
async fn resolve_connect_target_config_server_is_persistent_and_uses_cached_modes() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        r#"
default_server = "test"

[servers.test]
url = "https://bugzilla.example.com"
api_key = "test-key"
api_mode = "rest"

[servers.test.discovery]
url = "https://bugzilla.example.com"
generation = 1
auth_method = "header"
auth_method_source = "differential-probe"
"#,
    );
    let ctx_cmd = crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::OutputFormat::Json,
        None,
    )
    .with_config_path_override(Some(config_path.clone()));

    let target = super::resolve_connect_target(&ctx_cmd).await.unwrap();

    assert!(target.ctx.persist);
    assert_eq!(
        target.ctx.config_path_override.as_deref(),
        Some(config_path.as_path())
    );
    assert_eq!(target.cached_auth, Some(crate::types::AuthMethod::Header));
    assert_eq!(target.cached_mode, Some(crate::types::ApiMode::Rest));
    assert!(!target.pin_current_cert);
}

// ── cached_auth gating on the provenance stamp (ADR-0066) ────────

/// Resolve a config target whose `[servers.test]` entry carries `extra`,
/// returning the cached auth method and whether the target was flagged as
/// needing a stamp refresh.
async fn resolve_with(extra: &str) -> (Option<crate::types::AuthMethod>, bool) {
    let target = target_for(extra).await;
    (target.cached_auth, target.ctx.best_effort_settings)
}

/// Resolve a config target whose `[servers.test]` entry carries `extra`.
async fn cached_auth_for(extra: &str) -> Option<crate::types::AuthMethod> {
    target_for(extra).await.cached_auth
}

async fn target_for(extra: &str) -> super::ConnectTarget {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        &format!(
            r#"
default_server = "test"

[servers.test]
url = "https://bugzilla.example.com"
api_key = "test-key"
auth_method = "header"
api_mode = "rest"
{extra}
"#
        ),
    );
    let ctx_cmd = crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::OutputFormat::Json,
        None,
    )
    .with_config_path_override(Some(config_path));

    super::resolve_connect_target(&ctx_cmd).await.unwrap()
}

#[tokio::test]
async fn resolve_config_target_flags_only_an_unstamped_entry_for_a_stamp_refresh() {
    // The flag marks a server that connected without touching config before the
    // stamp existed, so its stamp write may fail without failing the command.
    // It must not be set for an entry that is already trusted, or a real
    // persistence failure on a normal detect would be swallowed.
    assert_eq!(resolve_with("").await, (None, true));
    assert_eq!(
        resolve_with("auth_method_source = \"from-the-future\"").await,
        (None, true)
    );
    assert_eq!(
        resolve_with("auth_method_source = \"differential-probe\"").await,
        (None, true)
    );
    assert_eq!(
        resolve_with("auth_method_source = \"pinned\"").await,
        (Some(crate::types::AuthMethod::Header), false)
    );
}

#[tokio::test]
async fn resolve_config_target_reports_no_cached_auth_for_an_unstamped_entry() {
    // The two calls differ only in the stamp, so the assertion isolates it.
    assert_eq!(
        cached_auth_for("").await,
        None,
        "an unstamped auth_method must be reported as a cache miss"
    );
    assert_eq!(
        cached_auth_for("auth_method_source = \"differential-probe\"").await,
        None,
        "a legacy stamp without an endpoint is reported as a cache miss"
    );
}

#[tokio::test]
async fn resolve_config_target_reports_cached_auth_for_a_pinned_entry() {
    assert_eq!(
        cached_auth_for("auth_method_source = \"pinned\"").await,
        Some(crate::types::AuthMethod::Header)
    );
}

#[tokio::test]
async fn resolve_config_target_treats_an_unknown_stamp_as_a_cache_miss() {
    // A marker written by a newer bzr must load, then be distrusted — not
    // fail the config load for every command.
    assert_eq!(
        cached_auth_for("auth_method_source = \"from-the-future\"").await,
        None
    );
}

#[tokio::test]
async fn resolve_config_target_reports_no_cached_auth_without_a_credential() {
    // A credentialless entry never reaches the stamp check: `auth_method` is
    // only read when an API key resolves, so a stamp cannot change its answer.
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        r#"
default_server = "test"

[servers.test]
url = "https://bugzilla.example.com"
auth_method = "header"
api_mode = "rest"
auth_method_source = "differential-probe"
"#,
    );
    let ctx_cmd = crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::OutputFormat::Json,
        None,
    )
    .with_config_path_override(Some(config_path));

    let target = super::resolve_connect_target(&ctx_cmd).await.unwrap();
    assert_eq!(target.cached_auth, None);
    assert_eq!(target.cached_mode, Some(crate::types::ApiMode::Rest));
    assert!(
        !target.ctx.best_effort_settings,
        "a credentialless entry has no auth method in play, so nothing to re-stamp"
    );
}

#[test]
fn server_tls_config_copies_persisted_tls_fields() {
    let server = crate::config::ServerConfig {
        url: "https://bugzilla.example.com".into(),
        tls_ca_cert: Some(PathBuf::from("/tmp/example-ca.pem")),
        tls_pin_sha256: Some("sha256//pin-value".into()),
        tls_pin_issuer_der: Some("issuer-der".into()),
        ..crate::config::ServerConfig::default()
    };

    let tls_config = super::server_tls_config(&server, "prod");

    assert!(!tls_config.insecure);
    assert_eq!(
        tls_config.ca_cert_path.as_deref(),
        Some(std::path::Path::new("/tmp/example-ca.pem"))
    );
    assert_eq!(tls_config.pin_sha256.as_deref(), Some("sha256//pin-value"));
    assert_eq!(tls_config.pin_issuer_der.as_deref(), Some("issuer-der"));
    assert_eq!(tls_config.server_name.as_deref(), Some("prod"));
}

#[test]
fn extract_hostname_parses_url() {
    assert_eq!(
        super::extract_hostname("https://example.com/path"),
        "example.com"
    );
}

#[test]
fn extract_hostname_with_port() {
    assert_eq!(
        super::extract_hostname("https://example.com:8443/path"),
        "example.com"
    );
}

#[test]
fn extract_hostname_returns_raw_on_invalid() {
    assert_eq!(super::extract_hostname("not-a-url"), "not-a-url");
}

#[tokio::test]
async fn tls_insecure_acknowledgment_target_contract() {
    use crate::commands::runtime::invocation::{CommandContext, InlineServer, InlineTlsOptions};
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        r#"
default_server = "ack"
[servers.ack]
url = "https://example.com"
tls_insecure = true
tls_insecure_acknowledged = true
[servers.other]
url = "https://example.org"
tls_insecure = true
"#,
    );
    for (name, expected) in [(None, true), (Some("other"), false)] {
        let ctx = CommandContext::new(name, crate::types::OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone()));
        assert_eq!(
            super::resolve_connect_target(&ctx)
                .await
                .unwrap()
                .tls_insecure_acknowledged,
            expected
        );
    }
    let inline = InlineServer {
        url: "https://example.com".into(),
        api_key_env: None,
        email: None,
        tls: InlineTlsOptions {
            insecure: true,
            ..InlineTlsOptions::default()
        },
    };
    let ctx = CommandContext::new(None, crate::types::OutputFormat::Json, None)
        .with_config_path_override(Some(config_path))
        .with_inline_server(Some(inline));
    assert!(
        !super::resolve_connect_target(&ctx)
            .await
            .unwrap()
            .tls_insecure_acknowledged
    );
}

#[test]
fn persist_pin_update_skips_replaced_endpoint_without_rewriting() {
    for replacement in [
        "http://example.com/bugs",
        "https://other.example.com/bugs",
        "https://example.com:8443/bugs",
        "https://example.com/other",
        "https://example.com/bugs?instance=other",
    ] {
        let tmp = tempfile::TempDir::new().unwrap();
        let config_path = super::super::test_helpers::write_config(
            &tmp,
            replacement,
            "# Preserve replacement formatting\ntls_pin_issuer = \"replacement issuer\"",
        );
        let ctx = make_ctx(
            None,
            "https://example.com/bugs",
            true,
            Some(config_path.clone()),
        );
        let before = std::fs::read(&config_path).unwrap();
        let mut called = false;
        ctx.persist_pin_update(|server| {
            called = true;
            server.tls_pin_issuer = Some("old endpoint issuer".into());
            crate::config::ConfigChange::Write
        })
        .unwrap();
        assert!(!called, "must skip replacement {replacement}");
        assert_eq!(std::fs::read(&config_path).unwrap(), before);
    }
}

#[test]
fn persist_pin_update_preserves_removed_profile() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(
        &tmp,
        "# Removed profile\n[servers.other]\nurl = \"https://other.example.com\"\n",
    );
    let ctx = make_ctx(None, "https://example.com", true, Some(config_path.clone()));
    let before = std::fs::read(&config_path).unwrap();
    let mut called = false;
    ctx.persist_pin_update(|_| {
        called = true;
        crate::config::ConfigChange::Write
    })
    .unwrap();
    assert!(!called);
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}

#[test]
fn persist_pin_update_matches_trailing_slash_convention() {
    for (saved, captured) in [
        ("https://example.com/bugs///", "https://example.com/bugs"),
        ("https://example.com/bugs", "https://example.com/bugs/"),
    ] {
        let tmp = tempfile::TempDir::new().unwrap();
        let config_path = super::super::test_helpers::write_config(&tmp, saved, "");
        let ctx = make_ctx(None, captured, true, Some(config_path.clone()));
        ctx.persist_pin_update(|server| {
            server.tls_pin_issuer = Some("accepted issuer".into());
            crate::config::ConfigChange::Write
        })
        .unwrap();
        let config = crate::config::Config::load_at(Some(&config_path)).unwrap();
        assert_eq!(
            config.servers["test"].tls_pin_issuer.as_deref(),
            Some("accepted issuer")
        );
    }
}

#[test]
fn persist_pin_update_inline_never_creates_config_directory() {
    let tmp = tempfile::TempDir::new().unwrap();
    let directory = tmp.path().join("absent");
    let ctx = make_ctx(
        None,
        "https://example.com",
        false,
        Some(directory.join("config.toml")),
    );
    let mut called = false;
    ctx.persist_pin_update(|_| {
        called = true;
        crate::config::ConfigChange::Write
    })
    .unwrap();
    assert!(!called);
    assert!(!directory.exists());
}

#[test]
fn persist_pin_update_propagates_unreadable_config() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = crate::test_helpers::write_config_to(&tmp, "malformed TOML");
    let ctx = make_ctx(None, "https://example.com", true, Some(config_path));
    let mut called = false;
    let result = ctx.persist_pin_update(|_| {
        called = true;
        crate::config::ConfigChange::Write
    });
    assert!(result.is_err());
    assert!(!called);
}

#[tokio::test]
async fn quicksearch_connection_preserves_explicit_selection() {
    use crate::types::{ApiMode, OutputFormat, SearchParams};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    for (cached, explicit, profile_pin) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/version"))
            .respond_with(ResponseTemplate::new(404))
            .expect(u64::from(!(cached || profile_pin)))
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
            .expect(1)
            .mount(&mock)
            .await;
        let tmp = tempfile::TempDir::new().unwrap();
        let url = mock.uri();
        let discovery = if cached {
            format!(
                "[servers.test.discovery]\nurl = '{url}'\ngeneration = 1\n\
                 api_mode = 'xmlrpc'\nserver_version = '4.4.13'\n"
            )
        } else {
            String::new()
        };
        let profile_mode = if profile_pin {
            "api_mode = 'xmlrpc'\n"
        } else {
            ""
        };
        let config = crate::test_helpers::write_config_to(
            &tmp,
            &format!(
                "default_server = 'test'\n[servers.test]\nurl = '{url}'\n{profile_mode}{discovery}"
            ),
        );
        let ctx = crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Json,
            explicit.then_some(ApiMode::XmlRpc),
        )
        .with_config_path_override(Some(config));
        let client = super::super::connect_and_configure(&ctx).await.unwrap();
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
        assert!(client
            .search_bugs(&SearchParams {
                quicksearch: Some("missing".into()),
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty());
        assert_eq!(
            capture.output().contains("quicksearch requires REST API"),
            explicit || profile_pin
        );
        assert!(mock
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|request| request.method.as_str() != "POST"));
    }
}

#[tokio::test]
async fn pinned_header_hint_requires_explicit_pin_and_initial_401_102() {
    use crate::types::transport::AuthMethod;

    let cases = [
        (Some(AuthMethod::Header), AuthMethod::Header, 401, 102, true),
        (None, AuthMethod::Header, 401, 102, false),
        (
            Some(AuthMethod::QueryParam),
            AuthMethod::QueryParam,
            401,
            102,
            false,
        ),
        (
            Some(AuthMethod::Header),
            AuthMethod::QueryParam,
            401,
            102,
            false,
        ),
        (
            Some(AuthMethod::Header),
            AuthMethod::Header,
            403,
            102,
            false,
        ),
        (
            Some(AuthMethod::Header),
            AuthMethod::Header,
            200,
            102,
            false,
        ),
        (
            Some(AuthMethod::Header),
            AuthMethod::Header,
            401,
            101,
            false,
        ),
        (
            Some(AuthMethod::Header),
            AuthMethod::Header,
            401,
            410,
            false,
        ),
        (
            Some(AuthMethod::Header),
            AuthMethod::Header,
            401,
            306,
            false,
        ),
        (
            Some(AuthMethod::Header),
            AuthMethod::Header,
            401,
            120,
            false,
        ),
    ];
    for (pin, effective, status, code, hint) in cases {
        assert_pinned_header_hint_case(pin, effective, status, code, hint).await;
    }
}

async fn assert_pinned_header_hint_case(
    pin: Option<crate::types::transport::AuthMethod>,
    effective: crate::types::transport::AuthMethod,
    status: u16,
    code: i64,
    hint: bool,
) {
    use crate::types::transport::ApiMode;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(
            ResponseTemplate::new(status).set_body_json(serde_json::json!({
                "error": true, "code": code, "message": "restricted bug"
            })),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let mut ctx = make_ctx(None, &mock.uri(), false, None);
    ctx.api_key = Some("test-key".into());
    ctx.initial_auth_pin = pin;
    let client = ctx
        .build_client(
            Some(effective),
            ApiMode::Rest,
            &crate::tls::TlsConfig::default(),
        )
        .unwrap();
    let error = client.get_bug("1", None, None).await.unwrap_err();
    assert_eq!(error.exit_code(), 4);
    assert_eq!(error.error_type(), "api");
    assert_eq!(error.structured_detail()["api_code"], code);
    let message = error.to_string();
    for expected in [
        "stock Bugzilla 5.0/5.2",
        "ignore the API-key header on REST",
        "auth_method = \"query_param\"",
        "auth_method_source = \"pinned\"",
    ] {
        assert_eq!(
            message.contains(expected),
            hint,
            "{pin:?}/{effective:?}/{status}/{code}: {message}"
        );
    }
    if !hint {
        assert_eq!(
            message,
            format!("Bugzilla API error: restricted bug (code {code})")
        );
    }
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[test]
fn displayed_hostname_never_holds_a_login() {
    assert_eq!(
        super::extract_hostname("https://USR:PWD@h.test/bz"),
        "h.test"
    );
    assert_eq!(super::extract_hostname("USR:PWD@h.test/bz"), "h.test/bz");
    assert_eq!(
        super::extract_hostname("h.test/bz?token=SEC"),
        "h.test/bz?..."
    );
}

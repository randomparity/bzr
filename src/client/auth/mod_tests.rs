#![expect(clippy::disallowed_methods, clippy::unwrap_used)]

use std::io::Read as _;
use std::net::TcpListener;
use std::sync::Arc;

use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::bugzilla_auth::AUTH_HEADER_NAME;
use crate::client::test_helpers::test_http_client;
use crate::error::BzrError;

fn assert_server_url_logs(base: &str, expected: &str) {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    warn_plaintext_auth(base);
    let client = crate::client::test_helpers::test_client_anon(base);
    assert_eq!(client.base_url(), base);

    let output = capture.output();
    for (event, field) in [
        ("server URL is not HTTPS", "url"),
        ("created Bugzilla client", "base_url"),
    ] {
        let line = output.lines().find(|line| line.contains(event)).unwrap();
        assert!(
            !line.contains("marker"),
            "{event} logged a private URL component"
        );
        assert!(line.contains(&format!("{field}=\"{expected}\"")), "{event}");
    }
}

#[test]
fn server_url_logs_hide_login_query_and_fragment() {
    assert_server_url_logs(
        "http://marker-user:marker-pass@example.test:8080/bugs?api_key=marker-key#marker-fragment",
        "http://example.test:8080/bugs?...#...",
    );
}

#[test]
fn server_url_logs_replace_invalid_input() {
    assert_server_url_logs("http://[marker-invalid", "<invalid URL>");
}

#[tokio::test]
async fn probe_transport_error_does_not_leak_the_api_key() {
    // reqwest's Display appends " for url (<url>)", and the query-parameter probe
    // legs carry the API key in that query string. A timeout, reset, or DNS
    // failure would otherwise write the key to stderr under `-vv`.
    let error = test_http_client()
        .get("http://127.0.0.1:1/rest/user")
        .query(&[
            ("names", "user@example.com"),
            (crate::bugzilla_auth::AUTH_QUERY_PARAM, "super-secret-key"),
        ])
        .send()
        .await
        .unwrap_err();

    let rendered = redacted_probe_error(&error).to_string();

    assert!(
        !rendered.contains("super-secret-key"),
        "probe error leaked the API key: {rendered}"
    );
    assert!(
        !rendered.contains(crate::bugzilla_auth::AUTH_QUERY_PARAM),
        "probe error leaked the auth query parameter: {rendered}"
    );
    assert!(
        rendered.contains("http://127.0.0.1:1/rest/user"),
        "probe error should keep the origin and path for diagnosis: {rendered}"
    );
}

/// Both callers assert `is_tls_cert_error`, so the connection must reach this
/// server and fail on the certificate — a refused connect surfaces a different
/// error and fails the assertion.
///
/// Keep the SAN and the returned URL on the same numeric address the listener
/// binds. A hostname would still connect — it resolves to `127.0.0.1` as well
/// as `::1`, and the client falls through to the address that answers — but it
/// runs libc `getaddrinfo`, which reads the environment outside std's env lock.
/// That read is the one ADR-0002 retained `ENV_LOCK` for, and pinning the
/// address is what lets this test hold no lock.
fn spawn_self_signed_https_server() -> (String, std::thread::JoinHandle<()>) {
    let params = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()]).unwrap();
    let key_pair = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&key_pair).unwrap();
    let cert_der = rustls::pki_types::CertificateDer::from(cert.der().to_vec());
    let key_der = rustls::pki_types::PrivateKeyDer::Pkcs8(
        rustls::pki_types::PrivatePkcs8KeyDer::from(key_pair.serialize_der()),
    );
    let server_config = rustls::ServerConfig::builder_with_provider(crate::tls::default_provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let Ok((tcp, _addr)) = listener.accept() else {
            return;
        };
        let Ok(connection) = rustls::ServerConnection::new(Arc::new(server_config)) else {
            return;
        };
        let mut stream = rustls::StreamOwned::new(connection, tcp);
        let _ = stream.read(&mut [0_u8; 1]);
    });

    (format!("https://127.0.0.1:{port}"), handle)
}

#[test]
fn trace_body_preview_caps_long_auth_probe_bodies() {
    let body = "x".repeat(AUTH_PROBE_BODY_TRACE_MAX_BYTES + 1);

    let preview =
        crate::http::redacted_body_excerpt(&body, AUTH_PROBE_BODY_TRACE_MAX_BYTES).to_string();

    assert_eq!(preview.len(), AUTH_PROBE_BODY_TRACE_MAX_BYTES);
    assert_eq!(preview, "x".repeat(AUTH_PROBE_BODY_TRACE_MAX_BYTES));
}

#[test]
fn trace_body_preview_stops_on_utf8_boundary() {
    let mut body = "a".repeat(AUTH_PROBE_BODY_TRACE_MAX_BYTES - 1);
    body.push('é');
    body.push_str("trailing");

    let preview =
        crate::http::redacted_body_excerpt(&body, AUTH_PROBE_BODY_TRACE_MAX_BYTES).to_string();

    assert_eq!(preview, "a".repeat(AUTH_PROBE_BODY_TRACE_MAX_BYTES - 1));
    assert!(preview.len() <= AUTH_PROBE_BODY_TRACE_MAX_BYTES);
}

#[tokio::test]
async fn header_auth_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 42})))
        .mount(&server)
        .await;

    let result =
        detect_auth_method_inner(&test_http_client(), &server.uri(), "test-key", None, false)
            .await
            .unwrap();
    assert_eq!(result.method, AuthMethod::Header);
}

#[tokio::test]
async fn falls_back_to_query_param() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 7})))
        .mount(&server)
        .await;

    let result =
        detect_auth_method_inner(&test_http_client(), &server.uri(), "test-key", None, false)
            .await
            .unwrap();
    assert_eq!(result.method, AuthMethod::QueryParam);
}

#[tokio::test]
async fn whoami_404_falls_back_to_valid_login_header() {
    let server = MockServer::start().await;
    // The query probe is skipped, so the key stays out of the URL.
    Mock::given(path("/rest/whoami"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(404))
        .with_priority(1)
        .expect(0)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": true})))
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("user@example.com"),
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.method, AuthMethod::Header);
}

#[tokio::test]
async fn valid_login_query_param_but_header_works_on_api() {
    for status in [200, 503] {
        assert_differential_header_confirmed(status).await;
    }
}

async fn assert_differential_header_confirmed(status: u16) {
    // Simulates IBM LTC-style servers: valid_login rejects header auth
    // but actual API endpoints accept it. Should prefer header.
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(
            ResponseTemplate::new(status).set_body_json(serde_json::json!({"result": false})),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": true})))
        .mount(&server)
        .await;

    // Header auth works on real API endpoints: the header leg gets the same
    // authenticated projection the query-param leg does, and both differ from
    // what an anonymous caller receives.
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"users": [{"id": 1, "real_name": "T", "groups": ["g"]}]}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"users": [{"id": 1, "real_name": "T", "groups": ["g"]}]}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"users": [{"id": 1, "real_name": "T"}]})),
        )
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("user@example.com"),
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.method, AuthMethod::Header);
    assert!(result.probed);
}

#[tokio::test]
async fn valid_login_query_param_and_header_fails_on_api() {
    // Server truly only supports query_param: valid_login and API
    // endpoints both reject header auth.
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": false})),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": true})))
        .mount(&server)
        .await;

    // Header auth rejected on real API endpoints: the credentialed header leg is
    // refused, so it cannot stand in for the authenticated response. Its body
    // deliberately equals what the query-param leg returns, so the refusal itself
    // is the only thing preventing a confirmation -- a bodiless 401 would fail
    // the comparison anyway and prove nothing about the guard.
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(401).set_body_json(
            serde_json::json!({"users": [{"id": 1, "real_name": "T", "groups": ["g"]}]}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"users": [{"id": 1, "real_name": "T", "groups": ["g"]}]}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"users": [{"id": 1, "real_name": "T"}]})),
        )
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("user@example.com"),
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.method, AuthMethod::QueryParam);
}

#[tokio::test]
async fn valid_login_query_param_survives_anonymously_readable_endpoint() {
    // Issue #713: a stock, header-unaware Bugzilla answers the verification
    // endpoint identically to every caller. The old probe read any 2xx as proof
    // that header auth worked and discarded the correct query-param result, so
    // every later REST read ran unauthenticated.
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": false})),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": true})))
        .mount(&server)
        .await;

    // The endpoint answers every caller the same way, header included.
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"users": [{"id": 1, "real_name": "T"}]})),
        )
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("user@example.com"),
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.method, AuthMethod::QueryParam);
}

#[tokio::test]
async fn whoami_401_no_email_gives_api_key_error() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let result =
        detect_auth_method_inner(&test_http_client(), &server.uri(), "test-key", None, false).await;
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("Check your API key"),
        "should mention API key, got: {err}"
    );
}

#[tokio::test]
async fn whoami_malformed_200_adds_parse_context_to_auth_error() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let result =
        detect_auth_method_inner(&test_http_client(), &server.uri(), "test-key", None, false).await;
    assert!(matches!(result, Err(BzrError::Auth(_))));
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("whoami"),
        "should name the malformed probe, got: {err}"
    );
    assert!(
        err.contains("header"),
        "should name the malformed auth method, got: {err}"
    );
    assert!(
        err.contains("malformed"),
        "should describe the malformed response, got: {err}"
    );
    assert!(
        err.contains("expected"),
        "should include the parser error, got: {err}"
    );
}

#[tokio::test]
async fn non_tls_network_error_defaults_to_header() {
    // A plain transport failure (connection refused — not a TLS cert error)
    // falls back to header auth rather than aborting: detection isn't retried,
    // and the real request (which is) may still succeed, so a transient
    // detection-time blip must not fail the whole invocation. TLS-certificate
    // failures take the opposite path (propagated so TOFU can fire) — exercised
    // via the connection layer's TLS classification tests.
    let result = detect_auth_method_inner(
        &test_http_client(),
        "https://127.0.0.1:1",
        "test-key",
        None,
        false,
    )
    .await;
    assert!(
        matches!(
            result,
            Ok(DetectedAuthMethod {
                method: AuthMethod::Header,
                ..
            })
        ),
        "non-TLS transport failure should default to header, got: {result:?}"
    );
}

#[tokio::test]
async fn anonymous_detection_propagates_tls_certificate_errors() {
    let (url, handle) = spawn_self_signed_https_server();

    let result = detect_server_settings_without_auth(
        &url,
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .await;
    handle.join().unwrap();

    assert!(
        matches!(&result, Err(BzrError::Http(_))),
        "expected TLS HTTP error from anonymous detection, got: {result:?}"
    );
    let Err(BzrError::Http(err)) = result else {
        return;
    };
    assert!(
        crate::tls::is_tls_cert_error(&err),
        "anonymous detection should surface TLS cert errors, got: {err:#}"
    );
}

#[tokio::test]
async fn credentialed_detection_propagates_tls_certificate_errors() {
    // Symmetric with `anonymous_detection_propagates_tls_certificate_errors`:
    // the credentialed path (`detect_server_settings` -> whoami probe) must also
    // surface TLS-cert failures as `BzrError::Http` so the connection layer can
    // offer TOFU / pin-rotation, rather than masking them as a header fallback.
    let (url, handle) = spawn_self_signed_https_server();

    let result = detect_server_settings(
        &url,
        "test-key",
        None,
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .await;
    handle.join().unwrap();

    assert!(
        matches!(&result, Err(BzrError::Http(_))),
        "expected TLS HTTP error from credentialed detection, got: {result:?}"
    );
    let Err(BzrError::Http(err)) = result else {
        return;
    };
    assert!(
        crate::tls::is_tls_cert_error(&err),
        "credentialed detection should surface TLS cert errors, got: {err:#}"
    );
}

#[tokio::test]
async fn malformed_whoami_preserved_over_later_valid_login_malformed() {
    // When BOTH endpoints return malformed 200s, the FIRST malformed probe
    // (whoami header) is preserved in the surfaced auth error. The diagnostic
    // must stay stable regardless of how many later probes also misbehave.
    let server = MockServer::start().await;

    // whoami: header probe -> malformed 200; query probe -> 401 (rejected).
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string("whoami-garbage"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    // valid_login: both probes -> malformed 200.
    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .respond_with(ResponseTemplate::new(200).set_body_string("valid-login-garbage"))
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("user@example.com"),
        false,
    )
    .await;
    assert!(matches!(result, Err(BzrError::Auth(_))));
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("whoami") && err.contains("malformed"),
        "the first malformed probe (whoami) must be preserved across endpoints, got: {err}"
    );
    assert!(
        !err.contains("valid_login"),
        "a later valid_login malformed must not displace the first diagnostic, got: {err}"
    );
}

#[tokio::test]
async fn whoami_404_no_email_suggests_email_flag() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let result =
        detect_auth_method_inner(&test_http_client(), &server.uri(), "test-key", None, false).await;
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("Bugzilla 5.0/5.2"),
        "unexpected version hint: {err}"
    );
    assert!(
        err.contains("5.3+/BMO-derived") && err.contains("native whoami"),
        "should name the native whoami arm, got: {err}"
    );
    assert!(
        err.contains("config set-server <name> --url <url> --email <email>")
            && err.contains("preserving its existing options"),
        "should suggest named-server recovery, got: {err}"
    );
    assert!(
        err.contains("--server-email") && err.contains("--server-url"),
        "should suggest inline recovery, got: {err}"
    );
}

#[tokio::test]
async fn valid_login_accepts_integer_result() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": 1})))
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("user@example.com"),
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.method, AuthMethod::Header);
}

#[tokio::test]
async fn valid_login_malformed_200_adds_parse_context_to_auth_error() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("user@example.com"),
        false,
    )
    .await;
    assert!(matches!(result, Err(BzrError::Auth(_))));
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("valid_login"),
        "should name the malformed probe, got: {err}"
    );
    assert!(
        err.contains("header"),
        "should name the malformed auth method, got: {err}"
    );
    assert!(
        err.contains("malformed"),
        "should describe the malformed response, got: {err}"
    );
    assert!(
        err.contains("expected"),
        "should include the parser error, got: {err}"
    );
}

#[tokio::test]
async fn both_methods_fail_with_email() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": false})),
        )
        .mount(&server)
        .await;

    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "test-key",
        Some("bad@example.com"),
        false,
    )
    .await;
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    // When email IS provided but valid_login still fails, the hint
    // must point at the credentials, NOT suggest --email.
    assert!(
        err.contains("valid_login did not confirm"),
        "expected 'valid_login did not confirm' message; got: {err}"
    );
    assert!(
        !err.contains("--email"),
        "should not suggest --email when email was already provided; got: {err}"
    );
}

#[tokio::test]
async fn whoami_id_zero_is_auth_rejected() {
    // Bugzilla returns `id: 0` for an anonymous (unauthenticated)
    // whoami response. It must not be treated as a successful
    // authentication.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 0})))
        .mount(&server)
        .await;
    let result =
        detect_auth_method_inner(&test_http_client(), &server.uri(), "test-key", None, false).await;
    assert!(result.is_err(), "id=0 must not authenticate");
}

/// Exercises `detect_server_settings`: probes auth and version without Config.
#[tokio::test]
async fn detect_server_settings_returns_all_fields() {
    let server = MockServer::start().await;

    // whoami succeeds with header auth
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&server)
        .await;

    // version endpoint returns 5.1.2 -> REST mode
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .mount(&server)
        .await;

    let detected = detect_server_settings(
        &server.uri(),
        "test-key",
        None,
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .await
    .unwrap();
    assert_eq!(detected.auth_method, Some(AuthMethod::Header));
    assert_eq!(detected.api_mode, ApiMode::Rest);
    assert_eq!(detected.server_version.as_deref(), Some("5.1.2"));
}

#[tokio::test]
async fn invalid_api_key_characters_are_rejected() {
    let server = MockServer::start().await;
    let result = detect_auth_method_inner(
        &test_http_client(),
        &server.uri(),
        "bad\nkey",
        Some("user@test"),
        false,
    )
    .await;
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("invalid API key characters"));
}

#[tokio::test]
async fn detect_server_settings_keeps_version_none_when_probe_fails() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .expect(1)
        .mount(&server)
        .await;

    let detected = detect_server_settings(
        &server.uri(),
        "test-key",
        None,
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .await
    .unwrap();
    assert_eq!(detected.auth_method, Some(AuthMethod::Header));
    assert_eq!(detected.api_mode, ApiMode::Hybrid);
    assert!(detected.server_version.is_none());
}

/// A genuinely probed method (whoami 200 with a valid body) sets
/// `auth_method_probed: true` — the gate the `auth_method_source` stamp keys on.
#[tokio::test]
async fn probed_auth_method_sets_probed_flag() {
    let server = MockServer::start().await;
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
    let detected = detect_server_settings(
        &server.uri(),
        "test-key",
        None,
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .await
    .unwrap();
    assert_eq!(detected.auth_method, Some(AuthMethod::Header));
    assert!(
        detected.auth_method_probed,
        "a method the auth probe genuinely determined must be marked probed"
    );
}

/// A transport fallback (unreachable host) yields `auth_method: Some(Header)` with
/// `auth_method_probed: false` — never stamped as probe-derived.
#[tokio::test]
async fn transport_fallback_clears_probed_flag() {
    let detected = detect_server_settings(
        "http://127.0.0.1:1",
        "test-key",
        None,
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .await
    .unwrap();
    assert_eq!(detected.auth_method, Some(AuthMethod::Header));
    assert!(
        !detected.auth_method_probed,
        "a transport fallback must not be marked probed, or it would be stamped and permanently trusted"
    );
}

#[tokio::test]
async fn no_input_checked_version_keeps_pin_refusals_after_successful_auth() {
    for issuer_change in [false, true] {
        for no_input in [false, true] {
            let (url, tls, thread) =
                crate::client::test_helpers::pin_refusal_server(true, issuer_change);
            let result = if no_input {
                detect_server_settings_checked(
                    &url,
                    "synthetic-key",
                    None,
                    &tls,
                    crate::http::REQUEST_TIMEOUT,
                )
                .await
            } else {
                detect_server_settings(
                    &url,
                    "synthetic-key",
                    None,
                    &tls,
                    crate::http::REQUEST_TIMEOUT,
                )
                .await
            };
            thread.join().unwrap();
            if no_input {
                let error = result.unwrap_err();
                assert!(
                    crate::tls::pin_failure::classify(&error).is_some(),
                    "{error}"
                );
                assert_eq!(
                    crate::tls::TlsErrorPolicy::Terminal
                        .map_error(error, "synthetic")
                        .exit_code(),
                    13
                );
            } else {
                let settings = result.unwrap();
                assert!(settings.server_version.is_none());
                assert_eq!(settings.api_mode, crate::types::ApiMode::XmlRpc);
            }
        }
    }
}

#[tokio::test]
async fn no_input_checked_version_keeps_refusals_in_other_lookups() {
    for issuer_change in [false, true] {
        for mode in ["anonymous", "pinned", "auth"] {
            let (url, tls, thread) =
                crate::client::test_helpers::pin_refusal_server(false, issuer_change);
            let result = if mode == "anonymous" {
                detect_server_settings_without_auth_no_input(
                    &url,
                    &tls,
                    crate::http::REQUEST_TIMEOUT,
                )
                .await
            } else if mode == "pinned" {
                detect_version_with_auth_method_no_input(
                    &url,
                    "synthetic",
                    crate::types::AuthMethod::Header,
                    &tls,
                    crate::http::REQUEST_TIMEOUT,
                )
                .await
            } else {
                detect_server_settings_checked(
                    &url,
                    "synthetic",
                    None,
                    &tls,
                    crate::http::REQUEST_TIMEOUT,
                )
                .await
            };
            thread.join().unwrap();
            let error = result.unwrap_err();
            assert_eq!(
                crate::tls::TlsErrorPolicy::Terminal
                    .map_error(error, "synthetic")
                    .exit_code(),
                13
            );
        }
    }
}

#[tokio::test]
async fn no_input_checked_version_retains_unrelated_transport_fallback() {
    let settings = detect_server_settings_checked(
        "http://127.0.0.1:1",
        "synthetic",
        None,
        &crate::tls::TlsConfig::default(),
        std::time::Duration::from_secs(2),
    )
    .await
    .unwrap();
    assert_eq!(settings.api_mode, crate::types::ApiMode::XmlRpc);
    assert_eq!(settings.auth_method, Some(crate::types::AuthMethod::Header));
    assert!(!settings.auth_method_probed);
}

/// The replies of the four sign-in probes, in the order in which they are sent.
struct ProbeReplies {
    whoami: [(u16, &'static str); 2],
    valid_login: [(u16, &'static str); 2],
}

impl ProbeReplies {
    fn all(reply: (u16, &'static str)) -> Self {
        Self {
            whoami: [reply; 2],
            valid_login: [reply; 2],
        }
    }

    /// Mock priority 1 catches the requests that carry the key in the query.
    async fn serve(&self) -> MockServer {
        let server = MockServer::start().await;
        for (endpoint, replies) in [("whoami", self.whoami), ("valid_login", self.valid_login)] {
            let reply = |(status, body): (u16, &str)| {
                ResponseTemplate::new(status)
                    .set_body_string(body)
                    .insert_header("Retry-After", "12")
            };
            Mock::given(path(format!("/rest/{endpoint}")))
                .and(query_param(
                    crate::bugzilla_auth::AUTH_QUERY_PARAM,
                    "test-key",
                ))
                .respond_with(reply(replies[1]))
                .with_priority(1)
                .mount(&server)
                .await;
            Mock::given(path(format!("/rest/{endpoint}")))
                .respond_with(reply(replies[0]))
                .mount(&server)
                .await;
        }
        server
    }
}

const SIGN_IN_EMAIL: Option<&str> = Some("someone@example.test");
const MISSING: (u16, &str) = (404, "");
const FAILING: (u16, &str) = (503, "outage page for someone@example.test");
const NOT_CONFIRMED: (u16, &str) = (200, r#"{"result": false}"#);
const INVALID_KEY: (u16, &str) = (
    400,
    r#"{"error": true, "code": 306, "message": "The API key you specified is invalid."}"#,
);

async fn sign_in(replies: ProbeReplies, email: Option<&str>) -> Result<DetectedAuthMethod> {
    let server = replies.serve().await;
    detect_auth_method_inner(&test_http_client(), &server.uri(), "test-key", email, false).await
}

fn valid_login_only(valid_login: [(u16, &'static str); 2]) -> ProbeReplies {
    ProbeReplies {
        whoami: [MISSING; 2],
        valid_login,
    }
}

fn whoami_only(whoami: [(u16, &'static str); 2]) -> ProbeReplies {
    ProbeReplies {
        whoami,
        valid_login: [MISSING; 2],
    }
}

const ALSO_UNCONFIRMED: &str = "Another sign-in request did not confirm the API key.";

/// Replies, email, and a part of the message.
type SignInCase = (ProbeReplies, Option<&'static str>, &'static str);

async fn assert_sign_in_errors(cases: Vec<SignInCase>, exit_code: i32, error_type: &str) {
    for (row, (replies, email, text)) in cases.into_iter().enumerate() {
        let error = sign_in(replies, email).await.unwrap_err();
        let message = error.to_string();
        assert_eq!(error.exit_code(), exit_code, "row {row}: {message}");
        assert_eq!(error.error_type(), error_type, "row {row}: {message}");
        assert!(message.contains(text), "row {row}: {message}");
        for private in ["example.test", "test-key", "127.0.0.1"] {
            assert!(!message.contains(private), "row {row}: {message}");
        }
        assert_eq!(
            message.contains(ALSO_UNCONFIRMED),
            text == ALSO_UNCONFIRMED,
            "row {row}: {message}"
        );
    }
}

/// ADR 0275: the outcomes that are not about the credentials.
#[tokio::test]
async fn sign_in_failures_of_the_server_are_http_errors() {
    let whoami_failed = "HTTP 503: rest/whoami failed during sign-in detection.";
    let valid_login_failed = "HTTP 503: rest/valid_login failed during sign-in detection.";
    let not_found = "HTTP 404: rest/valid_login was not found";
    let email = SIGN_IN_EMAIL;
    let cases = vec![
        // Three of the four rows of issue #1494.
        (valid_login_only([FAILING; 2]), email, valid_login_failed),
        (ProbeReplies::all(MISSING), email, not_found),
        (ProbeReplies::all(FAILING), email, whoami_failed),
        // A server failure outranks a refusal in either order.
        (
            valid_login_only([FAILING, INVALID_KEY]),
            email,
            ALSO_UNCONFIRMED,
        ),
        (
            valid_login_only([NOT_CONFIRMED, FAILING]),
            email,
            ALSO_UNCONFIRMED,
        ),
        (whoami_only([(401, ""), FAILING]), None, ALSO_UNCONFIRMED),
        // The first failure counts, and outranks a missing rest/valid_login.
        (valid_login_only([(500, ""), FAILING]), email, "HTTP 500: "),
        (ProbeReplies::all((429, "")), None, "HTTP 429: rest/whoami"),
        (whoami_only([FAILING; 2]), email, whoami_failed),
        // An unreadable reply neither confirms nor refuses the key.
        (whoami_only([(200, "not json"); 2]), email, not_found),
        (
            valid_login_only([MISSING, (200, "not json")]),
            email,
            not_found,
        ),
    ];
    assert_sign_in_errors(cases, 5, "http").await;
}

#[tokio::test]
async fn sign_in_refusals_stay_authentication_errors() {
    let refused = "did not confirm your credentials";
    let could_not = "could not authenticate";
    let email = SIGN_IN_EMAIL;
    let cases = vec![
        // The first row of issue #1494.
        (valid_login_only([NOT_CONFIRMED; 2]), email, refused),
        (ProbeReplies::all((401, "")), email, could_not),
        (ProbeReplies::all((403, "")), email, could_not),
        (ProbeReplies::all(INVALID_KEY), email, could_not),
        (valid_login_only([(401, ""); 2]), email, refused),
        (valid_login_only([(403, ""); 2]), email, refused),
        (
            valid_login_only([NOT_CONFIRMED, INVALID_KEY]),
            email,
            refused,
        ),
        (whoami_only([(200, r#"{"id": 0}"#); 2]), None, could_not),
        // A refusal outranks a missing rest/valid_login.
        (whoami_only([(401, ""); 2]), email, could_not),
        (whoami_only([(401, ""), MISSING]), email, refused),
        (valid_login_only([MISSING, INVALID_KEY]), email, refused),
        // Neither a refusal nor a server failure.
        (
            whoami_only([(200, "not json"); 2]),
            None,
            "malformed 200 response",
        ),
        // On Bugzilla 5.0 and 5.2 a missing rest/whoami is normal.
        (ProbeReplies::all(MISSING), None, "needs an email"),
    ];
    assert_sign_in_errors(cases, 9, "auth").await;
}

#[tokio::test]
async fn sign_in_continues_after_a_server_failure() {
    let signed_in = (200, r#"{"result": true}"#);
    let by_query = ProbeReplies {
        whoami: [FAILING, (200, r#"{"id": 7}"#)],
        valid_login: [MISSING; 2],
    };
    let by_valid_login = ProbeReplies {
        whoami: [FAILING; 2],
        valid_login: [signed_in; 2],
    };
    let by_second_valid_login = ProbeReplies {
        whoami: [MISSING; 2],
        valid_login: [FAILING, signed_in],
    };
    for (replies, method) in [
        (by_query, AuthMethod::QueryParam),
        (by_valid_login, AuthMethod::Header),
        (by_second_valid_login, AuthMethod::QueryParam),
    ] {
        let detected = sign_in(replies, SIGN_IN_EMAIL).await.unwrap();
        assert_eq!(detected.method, method);
    }
}

#[tokio::test]
async fn sign_in_server_failure_keeps_retry_guidance() {
    for (status, retry_after) in [(429, Some(12)), (503, Some(12)), (500, None)] {
        let error = sign_in(ProbeReplies::all((status, "")), None)
            .await
            .unwrap_err();
        let detail = error.structured_detail();
        assert_eq!(detail["status"], status);
        assert_eq!(detail["kind"], "request");
        assert_eq!(detail["transient"], true);
        assert_eq!(
            detail.get("retry_after_secs"),
            retry_after.map(serde_json::Value::from).as_ref()
        );
    }
    let missing = sign_in(ProbeReplies::all(MISSING), SIGN_IN_EMAIL)
        .await
        .unwrap_err();
    assert_eq!(missing.structured_detail()["status"], 404);
    assert_eq!(missing.structured_detail()["transient"], false);
}

/// Nothing is detected, so nothing may be saved (ADR 0275).
#[tokio::test]
async fn sign_in_server_failure_outranks_a_later_transport_error() {
    // The connection fails for the second rest/whoami probe, or for rest/valid_login.
    for (answered, email) in [(1, None), (2, SIGN_IN_EMAIL)] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            for _ in 0..answered {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0_u8; 1024]);
                let reply = b"HTTP/1.1 503 Down\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                std::io::Write::write_all(&mut stream, reply).unwrap();
            }
        });
        let error = detect_auth_method_inner(&test_http_client(), &url, "test-key", email, false)
            .await
            .unwrap_err();
        handle.join().unwrap();
        assert_eq!(error.http_status(), Some(503), "{error}");
    }
}

async fn sign_in_over_tls(
    before: Vec<(u16, &'static str)>,
    end: crate::client::test_helpers::TlsRefusal,
    no_input: bool,
) -> BzrError {
    let probes = before.len() + 1;
    let fixture = crate::client::test_helpers::TlsSequence::new(before, end);
    let http =
        crate::tls::build_tls_client(&fixture.tls, std::time::Duration::from_secs(3)).unwrap();
    let error = detect_auth_method_inner(&http, &fixture.url, "test-key", None, no_input)
        .await
        .unwrap_err();
    assert_eq!(fixture.attempts(), probes, "{end:?}");
    error
}

/// The trust prompts need the certificate error itself.
#[tokio::test]
async fn sign_in_certificate_refusal_outranks_an_earlier_server_failure() {
    use crate::client::test_helpers::TlsRefusal;
    for (refusal, text) in [
        (TlsRefusal::Pin, "PIN_MISMATCH"),
        (TlsRefusal::Issuer, "ISSUER_CHANGED"),
        (TlsRefusal::Certificate, "invalid peer certificate"),
        (TlsRefusal::WrongHost, "not valid for name"),
        (TlsRefusal::Expired, "expired"),
    ] {
        for no_input in [false, true] {
            let error = sign_in_over_tls(vec![(503, "")], refusal, no_input).await;
            assert!(matches!(&error, BzrError::Http(_)), "{refusal:?}: {error}");
            assert!(error.to_string().contains(text), "{refusal:?}: {error}");
        }
    }
}

/// No certificate was refused, so the outage is the answer (ADR 0275).
#[tokio::test]
async fn sign_in_interrupted_handshake_keeps_the_earlier_server_failure() {
    use crate::client::test_helpers::TlsRefusal;
    for end in [
        TlsRefusal::Closed,
        TlsRefusal::Reset,
        // handshake_failure, and bad_certificate: about a certificate of bzr, which sends none.
        TlsRefusal::Alert(40),
        TlsRefusal::Alert(42),
    ] {
        for no_input in [false, true] {
            let error = sign_in_over_tls(vec![(503, "")], end, no_input).await;
            assert_eq!(error.http_status(), Some(503), "{end:?}: {error}");
            assert_eq!(error.structured_detail()["transient"], true, "{end:?}");
        }
    }
}

#[tokio::test]
async fn temporary_query_auth_depends_on_header_evidence() {
    let user = (200, r#"{"id": 7}"#);
    let valid = (200, r#"{"result": true}"#);
    for failure in [FAILING, (429, ""), (200, "malformed")] {
        for (replies, confirmed) in [
            (whoami_only([failure, user]), false),
            (valid_login_only([failure, valid]), false),
            (
                ProbeReplies {
                    whoami: [failure, INVALID_KEY],
                    valid_login: [NOT_CONFIRMED, valid],
                },
                false,
            ),
            (
                ProbeReplies {
                    whoami: [INVALID_KEY, failure],
                    valid_login: [NOT_CONFIRMED, valid],
                },
                true,
            ),
        ] {
            let choice = sign_in(replies, SIGN_IN_EMAIL).await.unwrap();
            assert_eq!(choice.method, AuthMethod::QueryParam);
            assert_eq!(choice.probed, confirmed, "failure {failure:?}");
        }
    }
}

#[tokio::test]
async fn temporary_query_auth_distinguishes_malformed_negatives_from_refusal() {
    let user = (200, r#"{"id": 7}"#);
    let valid = (200, r#"{"result": true}"#);
    for (replies, confirmed) in [
        (whoami_only([(200, "[0]"), user]), false),
        (whoami_only([(200, r#"{"id":0}"#), user]), true),
        (valid_login_only([(200, "[false]"), valid]), false),
        (valid_login_only([(200, r#"{"result":0.5}"#), valid]), false),
        (valid_login_only([(200, r#"{"result":2}"#), valid]), false),
        (valid_login_only([(200, r#"{"result":0}"#), valid]), true),
        (valid_login_only([NOT_CONFIRMED, valid]), true),
    ] {
        let choice = sign_in(replies, SIGN_IN_EMAIL).await.unwrap();
        assert_eq!(choice.method, AuthMethod::QueryParam);
        assert_eq!(choice.probed, confirmed);
    }
}

#[tokio::test]
async fn temporary_query_auth_after_lossy_negative_reply() {
    for (endpoint, body) in [
        ("whoami", b"{\"id\":0,\"name\":\"\xff\"}".as_slice()),
        (
            "valid_login",
            b"{\"result\":false,\"name\":\"\xff\"}".as_slice(),
        ),
    ] {
        let query = if endpoint == "whoami" {
            whoami_only([MISSING, (200, r#"{"id":7}"#)])
        } else {
            valid_login_only([MISSING, (200, r#"{"result":true}"#)])
        };
        let server = query.serve().await;
        Mock::given(path(format!("/rest/{endpoint}")))
            .and(header(AUTH_HEADER_NAME, "test-key"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .with_priority(1)
            .mount(&server)
            .await;
        let choice = detect_auth_method_inner(
            &test_http_client(),
            &server.uri(),
            "test-key",
            SIGN_IN_EMAIL,
            false,
        )
        .await
        .unwrap();
        assert_eq!(choice.method, AuthMethod::QueryParam);
        assert!(!choice.probed, "{endpoint}");
    }
}

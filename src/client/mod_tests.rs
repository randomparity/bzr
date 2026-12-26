#![expect(clippy::unwrap_used)]

use super::*;

#[test]
fn id_response_deserializes_string_id() {
    let response: IdResponse = serde_json::from_str(r#"{"id":"42"}"#).unwrap();
    assert_eq!(response.id, 42);
}

#[test]
fn id_response_rejects_malformed_ids() {
    for json in [r#"{"id":"-1"}"#, r#"{"id":1.5}"#, r#"{"id":true}"#] {
        assert!(serde_json::from_str::<IdResponse>(json).is_err(), "{json}");
    }
}

#[test]
fn new_trims_trailing_slash_and_keeps_email_hint() {
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: "https://bugzilla.example.com/",
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "prod",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();

    assert_eq!(client.base_url, "https://bugzilla.example.com");
    assert_eq!(client.email_hint.as_deref(), Some("user@example.com"));
    assert_eq!(client.server_name(), "prod");
}

#[test]
fn auth_mode_reflects_credential_presence() {
    let credentialed = test_helpers::test_client("https://bugzilla.example.com");
    assert_eq!(credentialed.auth_mode(), crate::types::AuthMode::ApiKey);

    let anonymous = test_helpers::test_client_anon("https://bugzilla.example.com");
    assert_eq!(anonymous.auth_mode(), crate::types::AuthMode::Anonymous);

    let token = BugzillaClient::new(BugzillaClientConfig {
        base_url: "https://bugzilla.example.com",
        credential: None,
        token: Some("login-token"),
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert_eq!(token.auth_mode(), crate::types::AuthMode::Token);
}

#[test]
fn token_client_rejects_non_rest_api_modes() {
    for api_mode in [ApiMode::XmlRpc, ApiMode::Hybrid] {
        let result = BugzillaClient::new(BugzillaClientConfig {
            base_url: "https://bugzilla.example.com",
            credential: None,
            token: Some("login-token"),
            auth_method: None,
            api_mode,
            email_hint: None,
            server_name: "test",
            tls_config: &crate::tls::TlsConfig::default(),
            request_timeout: crate::http::REQUEST_TIMEOUT,
            retry_max: 0,
        });
        assert!(matches!(
            result,
            Err(BzrError::Config(ref message)) if message.contains("REST only")
        ));
    }
}

#[tokio::test]
async fn new_retains_a_no_redirect_client_for_strict_operations() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/start"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/landed"))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/landed"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: None,
        token: None,
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig {
            pin_sha256: Some(crate::tls::fingerprint::compute_fingerprint(
                b"redirect fixture",
            )),
            ..Default::default()
        },
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    let url = format!("{}/start", server.uri());
    let ordinary_response = client.http.get(&url).send().await.unwrap();
    assert_eq!(ordinary_response.status(), reqwest::StatusCode::OK);

    let response = client.strict_http.get(url).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::FOUND);
}

#[tokio::test]
async fn new_preserves_the_configured_pin_for_both_clients() {
    use crate::tls::fingerprint::compute_fingerprint;
    use crate::tls::pin_failure::{classify, TlsPinFailure};

    let (server_config, matching_pin) = self_signed_tls_server_config();
    let fixture = TlsFixture::spawn(server_config, 4);
    let matching = fixture.pinned_client(matching_pin);
    let different = fixture.pinned_client(compute_fingerprint(b"different TLS fixture"));

    let ordinary_match = matching.http.get(&fixture.url).send().await;
    let strict_match = matching.strict_http.get(&fixture.url).send().await;
    let ordinary_mismatch = different.http.get(&fixture.url).send().await;
    let strict_mismatch = different.strict_http.get(&fixture.url).send().await;
    let server_results = fixture.finish();

    for response in [ordinary_match, strict_match] {
        assert_eq!(response.unwrap().status(), reqwest::StatusCode::NO_CONTENT);
    }
    for response in [ordinary_mismatch, strict_mismatch] {
        let error = BzrError::Http(response.unwrap_err());
        assert!(
            matches!(classify(&error), Some(TlsPinFailure::PinMismatch { .. })),
            "{error:?}"
        );
    }
    for (result, expects_request) in server_results.into_iter().zip([true, true, false, false]) {
        assert_eq!(result.is_ok(), expects_request, "{result:?}");
    }
}

#[tokio::test]
async fn new_keeps_tls_session_resumption_separate_per_client() {
    use rustls::HandshakeKind::{Full, Resumed};

    let (server_config, pin) = self_signed_tls_server_config();
    let fixture = TlsFixture::spawn(server_config, 3);
    let client = fixture.pinned_client(pin);

    // The ordinary client's first handshake stores a session ticket. A strict
    // client sharing that session store would resume instead of starting fresh.
    for http in [&client.http, &client.strict_http, &client.http] {
        let response = http.get(&fixture.url).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::NO_CONTENT);
    }

    let handshakes: Vec<_> = fixture
        .finish()
        .into_iter()
        .map(|result| result.unwrap())
        .collect();
    assert_eq!(handshakes, [Some(Full), Some(Full), Some(Resumed)]);
}

const TLS_FIXTURE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Build a loopback TLS server config and the SHA-256 pin of its certificate.
fn self_signed_tls_server_config() -> (std::sync::Arc<rustls::ServerConfig>, String) {
    let mut params = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()]).unwrap();
    // Avoid TLS keywords in the issuer so pin tests cannot pass by keyword matching.
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Test CA");
    let signing_key = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&signing_key).unwrap();
    let pin = crate::tls::fingerprint::compute_fingerprint(cert.der().as_ref());
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(signing_key.serialize_der());
    let config = rustls::ServerConfig::builder_with_provider(crate::tls::default_provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.der().clone()], key.into())
        .unwrap();
    (std::sync::Arc::new(config), pin)
}

type TlsFixtureResult = std::io::Result<Option<rustls::HandshakeKind>>;

/// An HTTPS loopback server that answers a fixed number of connections.
struct TlsFixture {
    url: String,
    server: std::thread::JoinHandle<Vec<TlsFixtureResult>>,
}

impl TlsFixture {
    #[expect(
        clippy::disallowed_methods,
        reason = "the anonymous loopback fixture serves blocking TLS on a test thread"
    )]
    fn spawn(config: std::sync::Arc<rustls::ServerConfig>, connections: usize) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("https://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                    let mut results = Vec::new();
                    for _ in 0..connections {
                        let (socket, _) =
                            tokio::time::timeout(TLS_FIXTURE_TIMEOUT, listener.accept())
                                .await
                                .unwrap()
                                .unwrap();
                        results.push(respond_over_tls(
                            socket.into_std().unwrap(),
                            std::sync::Arc::clone(&config),
                        ));
                    }
                    results
                })
        });
        Self { url, server }
    }

    fn pinned_client(&self, pin_sha256: String) -> BugzillaClient {
        BugzillaClient::new(BugzillaClientConfig {
            base_url: &self.url,
            credential: None,
            token: None,
            auth_method: None,
            api_mode: ApiMode::Rest,
            email_hint: None,
            server_name: "pin fixture",
            tls_config: &crate::tls::TlsConfig {
                pin_sha256: Some(pin_sha256),
                ..Default::default()
            },
            request_timeout: TLS_FIXTURE_TIMEOUT,
            retry_max: 0,
        })
        .unwrap()
    }

    fn finish(self) -> Vec<TlsFixtureResult> {
        self.server.join().unwrap()
    }
}

/// Answer one HTTP request with 204 and report how the TLS handshake completed.
fn respond_over_tls(
    socket: std::net::TcpStream,
    config: std::sync::Arc<rustls::ServerConfig>,
) -> TlsFixtureResult {
    use std::io::{BufRead as _, Write as _};

    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(TLS_FIXTURE_TIMEOUT))?;
    socket.set_write_timeout(Some(TLS_FIXTURE_TIMEOUT))?;
    let connection = rustls::ServerConnection::new(config).map_err(std::io::Error::other)?;
    let mut stream = std::io::BufReader::new(rustls::StreamOwned::new(connection, socket));
    let mut line = String::new();
    while stream.read_line(&mut line)? != 0 {
        if line == "\r\n" {
            let stream = stream.get_mut();
            stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")?;
            stream.flush()?;
            return Ok(stream.conn.handshake_kind());
        }
        line.clear();
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::UnexpectedEof,
        "HTTPS fixture did not receive a complete request",
    ))
}

#[tokio::test]
async fn current_credentials_valid_login_proof_requires_configured_email_and_credential() {
    let server = wiremock::MockServer::start().await;

    let no_email = test_helpers::test_client(&server.uri());
    assert!(matches!(
        no_email.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));

    let anonymous = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: None,
        token: None,
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert!(matches!(
        anonymous.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());

    let empty_email = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: Some(""),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert!(matches!(
        empty_email.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());

    let empty_credential = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: Some(""),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert!(matches!(
        empty_credential.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn token_current_credentials_proof_uses_token_transport() {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(query_param("Bugzilla_token", "login-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": true})))
        .expect(1)
        .mount(&server)
        .await;
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: None,
        token: Some("login-token"),
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();

    client.prove_current_credentials().await.unwrap();
}

#[tokio::test]
async fn rest_identifier_rejection_happens_before_any_resource_request() {
    use crate::types::{UpdateGroupParams, UpdateProductParams, UpdateUserParams};

    let mock = wiremock::MockServer::start().await;
    let client = test_helpers::test_client(&mock.uri());

    for identifier in ["", ".", ".."] {
        let results = [
            (
                "classification",
                client.get_classification(identifier).await.map(drop),
            ),
            (
                "product",
                client
                    .update_product(identifier, &UpdateProductParams::default())
                    .await,
            ),
            (
                "group",
                client
                    .update_group(identifier, &UpdateGroupParams::default())
                    .await,
            ),
            (
                "user",
                client
                    .update_user(identifier, &UpdateUserParams::default())
                    .await,
            ),
            (
                "user",
                client.add_user_to_group(identifier, "editbugs").await,
            ),
            (
                "user",
                client.remove_user_from_group(identifier, "editbugs").await,
            ),
        ];
        for (resource, result) in results {
            let error = result.unwrap_err();
            assert_eq!(error.error_type(), "input");
            let detail = error.structured_detail();
            assert_eq!(detail["field"], resource);
            assert_eq!(detail["value"], identifier);
        }
    }

    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn recovery_tls_pin_and_issuer_refusals_keep_false_flags() {
    use crate::error::DispatchError;
    use base64::Engine as _;

    let (server_config, _) = self_signed_tls_server_config();
    let fixture = TlsFixture::spawn(server_config, 4);
    let mut failures = Vec::new();
    for (marker, issuer) in [
        ("PIN_MISMATCH", None),
        (
            "ISSUER_CHANGED",
            Some(base64::engine::general_purpose::STANDARD.encode(b"pinned issuer DER")),
        ),
    ] {
        let client = BugzillaClient::new(BugzillaClientConfig {
            base_url: &fixture.url,
            credential: None,
            token: None,
            auth_method: None,
            api_mode: ApiMode::Rest,
            email_hint: None,
            server_name: "pin fixture",
            tls_config: &crate::tls::TlsConfig {
                pin_sha256: Some(crate::tls::fingerprint::compute_fingerprint(
                    b"different pin",
                )),
                pin_issuer_der: issuer,
                ..Default::default()
            },
            request_timeout: TLS_FIXTURE_TIMEOUT,
            retry_max: 0,
        })
        .unwrap();
        for http in [&client.http, &client.strict_http] {
            failures.push((marker, http.get(&fixture.url).send().await));
        }
    }
    let server_results = fixture.finish();
    assert_eq!(server_results.len(), 4);
    assert!(server_results.iter().all(std::result::Result::is_err));
    for (marker, result) in failures {
        let error = result.unwrap_err();
        assert!(error.is_connect());
        assert!(crate::error::format_error_chain(&error).contains(marker));
        let error = BzrError::Http(error);
        assert_eq!(error.exit_code(), 5);
        assert_eq!(error.error_type(), "http");
        assert!(error.is_transport_failure());
        let detail = DispatchError::from_operation(error, true).structured_detail();
        assert_eq!(detail["kind"], "connect");
        assert_eq!(detail["transient"], false, "{marker}");
        assert_eq!(detail["retryable"], false, "{marker}");
    }
}

#[test]
fn safe_base_url_preserves_display_and_invalid_fallback() {
    for (base, expected) in [
        ("not a URL", "<invalid URL>"),
        (
            "https://user:synthetic-password@[::1]:8443/bz%20one/?Bugzilla_api_key=synthetic#part",
            "https://[::1]:8443/bz%20one/?...#...",
        ),
    ] {
        assert_eq!(super::safe_base_url(base).as_str(), expected);
    }
}

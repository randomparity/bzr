#![expect(clippy::disallowed_methods, clippy::unwrap_used, clippy::panic)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;

use super::*;
use crate::types::AuthMethod;

fn spawn_truncated_http_response_server(
    status: &'static str,
) -> (String, std::thread::JoinHandle<TcpListener>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _addr) = listener.accept().unwrap();
        let _ = stream.read(&mut [0_u8; 1024]);
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Length: 32\r\nContent-Type: application/json\r\n\r\n{{\"id\""
        );
        listener
    });

    (format!("http://127.0.0.1:{port}/rest/whoami"), handle)
}

#[test]
fn whoami_response_deserializes_with_id() {
    let json = r#"{"id": 42, "name": "user@example.com"}"#;
    let resp: WhoamiProbeResponse = serde_json::from_str(json).unwrap();
    assert_eq!(resp.id, 42);
}

#[test]
fn whoami_response_id_zero_means_unauthenticated() {
    let json = r#"{"id": 0}"#;
    let resp: WhoamiProbeResponse = serde_json::from_str(json).unwrap();
    assert_eq!(resp.id, 0);
}

#[test]
fn whoami_response_string_id_deserializes() {
    let resp: WhoamiProbeResponse = serde_json::from_str(r#"{"id":"42"}"#).unwrap();
    assert_eq!(resp.id, 42);

    let zero: WhoamiProbeResponse = serde_json::from_str(r#"{"id":"0"}"#).unwrap();
    assert_eq!(zero.id, 0);
}

#[test]
fn whoami_response_missing_id_errors() {
    let json = r#"{"name": "test"}"#;
    let result = serde_json::from_str::<WhoamiProbeResponse>(json);
    assert!(result.is_err(), "missing id should fail to deserialize");
    let err = result.err().unwrap();
    assert!(
        err.to_string().contains("missing field `id`"),
        "unexpected error: {err}",
    );
}

#[tokio::test]
async fn whoami_response_body_read_error_is_network_error() {
    let (url, handle) = spawn_truncated_http_response_server("200 OK");
    let client = reqwest::Client::new();

    let outcome = super::probe_whoami(
        client.get(url),
        AuthMethod::Header,
        crate::http::MAX_RESPONSE_BODY_BYTES,
    )
    .await;
    handle.join().unwrap();

    assert!(matches!(outcome, ProbeOutcome::NetworkError(_, None)));
}

/// The 503 is reported, but no probe that puts the key in a URL follows (ADR 0275).
#[tokio::test]
async fn sign_in_503_with_a_cut_off_body_ends_detection() {
    let (url, handle) = spawn_truncated_http_response_server("503 Service Unavailable");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let mut failures = ProbeFailures::default();

    let result = super::detect_whoami_auth(
        &client,
        url.strip_suffix("/rest/whoami").unwrap(),
        ("secret", &HeaderValue::from_static("secret")),
        crate::http::MAX_RESPONSE_BODY_BYTES,
        &mut failures,
    )
    .await;
    let listener = handle.join().unwrap();

    assert!(matches!(result, Err(ProbeStop::Network(_))));
    assert_eq!(
        failures.server_failure.map(|failure| failure.status),
        Some(503)
    );
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err(), "a second probe was sent");
}

/// An over-limit probe body must abort detection rather than degrade to
/// `AuthRejected`, which would fall through to the query-parameter leg and
/// resend the API key in a URL (ADR 0068).
#[tokio::test]
async fn whoami_probe_refuses_an_over_limit_body() {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string("x".repeat(64)))
        .mount(&server)
        .await;
    let client = reqwest::Client::new();

    let outcome = super::probe_whoami(client.get(server.uri()), AuthMethod::Header, 16).await;

    let ProbeOutcome::ProbeRefused(error) = outcome else {
        panic!("expected ProbeRefused, got a different outcome");
    };
    assert_eq!(error.exit_code(), 16);
    assert!(
        error.to_string().contains("whoami probe"),
        "message must name the operation: {error}",
    );
}

/// ADR 0068's headline security invariant, at the chain level: a header-leg
/// refusal must abort detection, never fall through to the query-parameter leg,
/// which puts the API key in a URL. A wildcard arm or a reordering would keep
/// the probe-level test green while resending the credential.
#[tokio::test]
async fn a_refused_header_leg_never_reaches_the_query_param_leg() {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "secret",
        ))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string("x".repeat(64)))
        .mount(&server)
        .await;

    let outcome = super::detect_whoami_auth(
        &reqwest::Client::new(),
        &server.uri(),
        (
            "secret",
            &reqwest::header::HeaderValue::from_static("secret"),
        ),
        16,
        &mut ProbeFailures::default(),
    )
    .await;

    assert!(
        matches!(outcome, Err(ProbeStop::Refused(_))),
        "a refused probe must abort detection",
    );
    // MockServer asserts the expect(0) on drop.
}

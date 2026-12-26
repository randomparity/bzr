#![expect(clippy::unwrap_used, clippy::panic)]

use super::*;

#[tokio::test]
async fn no_input_tls_policy_ignores_request_url_keywords_and_markers() {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .build()
        .unwrap();
    for path in [
        "/cert",
        "/ssl",
        "/tls",
        "/PIN_MISMATCH",
        "/ISSUER_CHANGED",
        "/bugzilla",
    ] {
        let error = client
            .get(format!("http://{}{path}", socket.local_addr().unwrap()))
            .send()
            .await
            .unwrap_err();
        assert!(error.is_connect());
        let url = error.url().unwrap().clone();
        let error = crate::error::BzrError::Http(error);
        assert!(!TlsErrorPolicy::Terminal.blocks_recovery(&error), "{path}");
        let mapped = TlsErrorPolicy::Terminal.map_error(error, "resolved");
        let crate::error::BzrError::Http(error) = mapped else {
            panic!("URL text changed the transport error category: {path}");
        };
        assert_eq!(error.url(), Some(&url));
    }
}

#[test]
fn looks_like_tls_error_matches_cert_keyword() {
    assert!(looks_like_tls_error("certificate verify failed"));
}

#[test]
fn looks_like_tls_error_matches_ssl_keyword() {
    assert!(looks_like_tls_error("SSL handshake failure"));
}

#[test]
fn looks_like_tls_error_matches_tls_keyword() {
    assert!(looks_like_tls_error("TLS protocol error"));
}

#[test]
fn looks_like_tls_error_rejects_unrelated_message() {
    assert!(!looks_like_tls_error("connection refused"));
}

#[test]
fn is_connect_tls_error_true_when_connect_and_tls_keyword() {
    assert!(is_connect_tls_error(true, "tls handshake failed"));
}

#[test]
fn is_connect_tls_error_false_when_not_connect() {
    assert!(!is_connect_tls_error(false, "tls handshake failed"));
}

#[test]
fn is_connect_tls_error_false_without_tls_keyword() {
    assert!(!is_connect_tls_error(true, "connection refused"));
}

#[tokio::test]
async fn tls_hint_no_hint_for_non_tls_error() {
    let client = crate::tls::build_tls_client(
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .unwrap();
    let err = client
        .get("http://127.0.0.1:1/nope")
        .send()
        .await
        .unwrap_err();
    let result = tls_hint("connection failed", &err);
    assert_eq!(result, "connection failed");
}

#[tokio::test]
async fn no_input_tls_typed_mapping_ignores_markers_outside_transport_causes() {
    use wiremock::{Mock, MockServer, ResponseTemplate};
    for (marker, cause) in [
        (
            "PIN_MISMATCH",
            "expected synthetic-expected, got synthetic-actual, issuer synthetic",
        ),
        ("ISSUER_CHANGED", "issuer DER mismatch"),
    ] {
        let server = MockServer::start().await;
        let route = format!("/{marker}/start");
        Mock::given(wiremock::matchers::path(route.clone()))
            .respond_with(
                ResponseTemplate::new(302).insert_header("Location", format!("/{marker}/next")),
            )
            .expect(1)
            .mount(&server)
            .await;
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(3))
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                attempt.error(std::io::Error::other(cause))
            }))
            .build()
            .unwrap();
        let error = client
            .get(format!("{}{route}", server.uri()))
            .send()
            .await
            .unwrap_err();
        assert!(error.is_redirect());
        assert!(
            crate::tls::pin_failure::classify_http(&error).is_some(),
            "{marker}: {}",
            crate::error::format_error_chain(&error)
        );
        assert!(crate::tls::pin_failure::classify_http_cause(&error).is_none());
        let url = error.url().unwrap().clone();
        let mapped =
            TlsErrorPolicy::Terminal.map_error(crate::error::BzrError::Http(error), "resolved");
        let crate::error::BzrError::Http(error) = mapped else {
            panic!("outer URL marker changed the error category: {marker}");
        };
        assert_eq!(error.url(), Some(&url));
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }
}

/// The wrapping that hyper-rustls and tokio-rustls give a handshake error.
fn handshake_error(kind: std::io::ErrorKind, error: impl Into<BoxError>) -> std::io::Error {
    std::io::Error::other(std::io::Error::new(kind, error))
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[test]
fn only_a_known_early_end_of_the_handshake_has_no_certificate_verdict() {
    use rustls::{AlertDescription, CertificateError, Error, PeerIncompatible, PeerMisbehaved};
    use std::io::ErrorKind::{InvalidData, UnexpectedEof};
    for early_end in [
        handshake_error(UnexpectedEof, "tls handshake eof"),
        handshake_error(
            InvalidData,
            Error::AlertReceived(AlertDescription::ProtocolVersion),
        ),
        handshake_error(
            InvalidData,
            Error::PeerIncompatible(PeerIncompatible::ServerDoesNotSupportTls12Or13),
        ),
    ] {
        assert!(super::ended_without_verdict(&early_end), "{early_end}");
    }
    for refusal_or_unknown in [
        handshake_error(
            InvalidData,
            Error::InvalidCertificate(CertificateError::UnknownIssuer),
        ),
        // The typed error decides, whatever the kind around it.
        handshake_error(
            UnexpectedEof,
            Error::InvalidCertificate(CertificateError::Expired),
        ),
        handshake_error(InvalidData, Error::General("PIN_MISMATCH".into())),
        handshake_error(
            InvalidData,
            Error::PeerMisbehaved(PeerMisbehaved::TooMuchEarlyDataReceived),
        ),
        handshake_error(InvalidData, "a tls error of an unknown type"),
    ] {
        assert!(
            !super::ended_without_verdict(&refusal_or_unknown),
            "{refusal_or_unknown}"
        );
    }
}

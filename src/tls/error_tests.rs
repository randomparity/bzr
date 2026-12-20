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

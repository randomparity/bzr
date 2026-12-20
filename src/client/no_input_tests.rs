#![expect(clippy::unwrap_used, clippy::panic)]

use super::test_helpers::{self, TlsRefusal, TlsSequence};
use crate::error::BzrError;
use crate::tls::TlsErrorPolicy;
use crate::types::ApiMode;

fn assert_refusal(error: &BzrError, refusal: TlsRefusal) {
    match refusal {
        TlsRefusal::Pin => {
            let BzrError::PinMismatch {
                server,
                expected,
                actual,
            } = error
            else {
                panic!("expected typed pin refusal, got {error:?}");
            };
            assert_eq!(server, "resolved-profile");
            assert_ne!(expected, actual);
        }
        TlsRefusal::Issuer => {
            let BzrError::IssuerChanged { server, .. } = error else {
                panic!("expected typed issuer refusal, got {error:?}");
            };
            assert_eq!(server, "resolved-profile");
        }
        TlsRefusal::Certificate => {
            let BzrError::Http(http) = error else {
                panic!("expected original HTTP verification error, got {error:?}");
            };
            assert!(http.url().is_some());
            assert!(TlsErrorPolicy::Terminal.blocks_http_recovery(http));
            assert_eq!(error.exit_code(), 5);
        }
    }
}

#[tokio::test]
async fn no_input_tls_rest_and_xmlrpc_stop_before_retry_or_common_fallback() {
    for refusal in [TlsRefusal::Pin, TlsRefusal::Issuer, TlsRefusal::Certificate] {
        for mode in [ApiMode::Rest, ApiMode::XmlRpc, ApiMode::Hybrid] {
            let fixture = TlsSequence::new(vec![], refusal);
            let client = fixture.client(mode, TlsErrorPolicy::Terminal);
            let error = client
                .dispatch_xmlrpc_first(
                    "synthetic read",
                    async || client.server_version().await.map(|_| ()),
                    async || client.xmlrpc_client().server_extensions().await.map(|_| ()),
                )
                .await
                .unwrap_err();
            assert_refusal(&error, refusal);
            assert_eq!(fixture.attempts(), 1);
        }
    }
}

#[tokio::test]
async fn no_input_tls_strict_rest_xmlrpc_and_current_credentials_keep_resolved_errors() {
    for refusal in [TlsRefusal::Pin, TlsRefusal::Issuer, TlsRefusal::Certificate] {
        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        let error = client
            .send_strict_once(client.strict_http.get(client.url("version")))
            .await
            .unwrap_err();
        assert_refusal(&error, refusal);
        assert_eq!(fixture.attempts(), 1);

        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        let error = client
            .strict_xmlrpc_client()
            .call_strict("Bugzilla.extensions", std::collections::BTreeMap::new())
            .await
            .unwrap_err();
        assert_refusal(&error, refusal);
        assert_eq!(fixture.attempts(), 1);

        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Rest, TlsErrorPolicy::Terminal);
        let error = client.prove_current_credentials().await.unwrap_err();
        assert_refusal(&error, refusal);
        assert_eq!(fixture.attempts(), 1);
    }
}

#[tokio::test]
async fn no_input_tls_login_logout_bug_and_group_stop_before_hybrid_fallback() {
    for refusal in [TlsRefusal::Pin, TlsRefusal::Issuer, TlsRefusal::Certificate] {
        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        assert_refusal(
            &client
                .login("synthetic@example.test", "synthetic-secret", false)
                .await
                .unwrap_err(),
            refusal,
        );
        assert_eq!(fixture.attempts(), 1);

        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        assert_refusal(
            &client.logout("synthetic-token").await.unwrap_err(),
            refusal,
        );
        assert_eq!(fixture.attempts(), 1);

        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        assert_refusal(&client.get_bug("1", None, None).await.unwrap_err(), refusal);
        assert_eq!(fixture.attempts(), 1);

        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        assert_refusal(&client.get_group("synthetic").await.unwrap_err(), refusal);
        assert_eq!(fixture.attempts(), 1);
    }
}

#[tokio::test]
async fn no_input_tls_extensions_preserve_initial_and_final_refusals() {
    for refusal in [TlsRefusal::Pin, TlsRefusal::Issuer, TlsRefusal::Certificate] {
        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        assert_refusal(&client.server_extensions().await.unwrap_err(), refusal);
        assert_eq!(fixture.attempts(), 1);

        let fixture = TlsSequence::new(vec![(404, "{}")], refusal);
        let client = fixture.client(ApiMode::Hybrid, TlsErrorPolicy::Terminal);
        assert_refusal(&client.server_extensions().await.unwrap_err(), refusal);
        assert_eq!(fixture.attempts(), 2);
    }
}

#[tokio::test]
async fn no_input_tls_ordinary_certificate_errors_retain_retry_behavior() {
    for refusal in [TlsRefusal::Pin, TlsRefusal::Issuer, TlsRefusal::Certificate] {
        let fixture = TlsSequence::new(vec![], refusal);
        let client = fixture.client(ApiMode::Rest, TlsErrorPolicy::Ordinary);
        let error = client.server_version().await.unwrap_err();
        assert!(!client.is_terminal_tls_error(&error));
        assert_eq!(fixture.attempts(), 2);
    }
}

#[tokio::test]
async fn no_input_tls_url_keywords_do_not_disable_hybrid_fallback() {
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(6)
        .mount(&server)
        .await;
    let mut client = test_helpers::test_client_hybrid(&server.uri());
    client.set_tls_error_policy(TlsErrorPolicy::Terminal);
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let http = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap();
    for path in [
        "/cert",
        "/ssl",
        "/tls",
        "/PIN_MISMATCH",
        "/ISSUER_CHANGED",
        "/plain",
    ] {
        let error = BzrError::Http(
            http.get(format!("http://{}{path}", socket.local_addr().unwrap()))
                .send()
                .await
                .unwrap_err(),
        );
        client
            .dispatch_xmlrpc_first(
                "synthetic URL control",
                async || {
                    client
                        .xmlrpc_client()
                        .send_call(
                            "Bugzilla.extensions",
                            std::collections::BTreeMap::new(),
                            false,
                        )
                        .await
                        .map(|_| ())
                },
                async || Err(error),
            )
            .await
            .unwrap();
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 6);
}

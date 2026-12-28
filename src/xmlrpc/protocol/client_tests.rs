#![expect(clippy::disallowed_methods, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;

use super::XmlRpcClient;
use crate::error::BzrError;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn test_http_client() -> reqwest::Client {
    reqwest::Client::new()
}

fn multibyte_body_crossing_preview_boundary() -> String {
    let mut body = "a".repeat(511);
    body.push('é');
    body.push_str(" trailing");
    body
}

enum HttpBodyFailure {
    Truncated,
    Timeout,
}

fn spawn_http_error_server(
    status: u16,
    failure: HttpBodyFailure,
) -> (
    String,
    std::sync::mpsc::Sender<()>,
    std::thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (release, wait) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        let _ = stream.read(&mut [0_u8; 4096]);
        stream
            .write_all(
                format!("HTTP/1.1 {status} Fixture\r\nContent-Length: 32\r\n\r\noops").as_bytes(),
            )
            .unwrap();
        if let HttpBodyFailure::Timeout = failure {
            let _ = wait.recv_timeout(std::time::Duration::from_secs(10));
        }
    });
    (format!("http://{address}"), release, handle)
}

fn xmlrpc_fault_response(code: i64, message: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
        <methodResponse>
          <fault>
            <value>
              <struct>
                <member>
                  <name>faultCode</name>
                  <value><int>{code}</int></value>
                </member>
                <member>
                  <name>faultString</name>
                  <value><string>{message}</string></value>
                </member>
              </struct>
            </value>
          </fault>
        </methodResponse>"#
    )
}

#[tokio::test]
async fn fault_response_maps_to_error() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(xmlrpc_fault_response(102, "Access Denied")),
        )
        .mount(&mock)
        .await;

    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), Some("test-key"));
    let err = client.get_bug("1", None, None).await.unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("102"), "should contain fault code: {msg}");
    assert!(
        msg.contains("Access Denied"),
        "should contain message: {msg}"
    );
}

#[tokio::test]
async fn http_error_maps_to_xmlrpc_error() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;

    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), Some("test-key"));
    let err = client.get_bug("1", None, None).await.unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("500"), "should contain status code: {msg}");
}

#[tokio::test]
async fn http_error_preview_handles_multibyte_debug_preview_boundary() {
    let (_capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let mock = MockServer::start().await;
    let body = multibyte_body_crossing_preview_boundary();
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500).set_body_string(body.clone()))
        .mount(&mock)
        .await;

    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), Some("test-key"));
    let err = client.call("Bug.get", BTreeMap::new()).await.unwrap_err();

    let expected = format!(
        "{}…",
        "a".repeat(crate::http::DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES - 1)
    );
    assert!(
        matches!(err.underlying(), BzrError::HttpStatus { status: 500, body: returned } if returned == &expected
        ),
        "expected HTTP 500 with a UTF-8-safe bounded body, got: {err}"
    );
}

#[tokio::test]
async fn http_error_preview_redacts_bare_key_crossing_boundary() {
    let secret = "configured-secret";
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(Some(secret));
    let mock = MockServer::start().await;
    let body = format!(
        "{}{secret} trailing",
        "a".repeat(crate::http::DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES - 4)
    );
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500).set_body_string(body))
        .mount(&mock)
        .await;

    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), Some("test-key"));
    let err = client.call("Bug.get", BTreeMap::new()).await.unwrap_err();

    match err.underlying() {
        BzrError::HttpStatus { body, .. } => {
            assert!(!body.contains("conf"), "stored key prefix leaked: {body}");
            assert!(body.ends_with('…'), "truncation marker missing: {body}");
            assert!(
                !body.contains("[REDACTED]"),
                "raw body was redacted: {body}"
            );
            assert!(body.len() <= crate::http::DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES + '…'.len_utf8());
        }
        other => assert!(matches!(other.underlying(), BzrError::HttpStatus { .. })),
    }
    assert!(
        !err.to_string().contains("conf"),
        "displayed key prefix leaked: {err}"
    );
}

#[tokio::test]
async fn http_error_preview_keeps_marker_after_marked_key_redaction() {
    for marker in ["Bugzilla_api_key=", "Bugzilla_api_key%3D"] {
        let mock = MockServer::start().await;
        let body = format!("{}{marker}{}", "a".repeat(480), "s".repeat(100));
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .respond_with(ResponseTemplate::new(500).set_body_string(body))
            .mount(&mock)
            .await;

        let client = XmlRpcClient::new(test_http_client(), &mock.uri(), Some("test-key"));
        let err = client.call("Bug.get", BTreeMap::new()).await.unwrap_err();

        match err.underlying() {
            BzrError::HttpStatus { body, .. } => {
                assert!(!body.contains("ssss"), "stored marked key leaked: {body}");
                assert!(
                    !body.contains("Bugzilla_api_key"),
                    "partial marker retained: {body}"
                );
                assert!(
                    body.ends_with('…'),
                    "stored truncation marker missing: {body}"
                );
            }
            other => assert!(matches!(other.underlying(), BzrError::HttpStatus { .. })),
        }
        let displayed = err.to_string();
        assert!(
            !displayed.contains("ssss"),
            "displayed marked key leaked: {displayed}"
        );
        assert!(
            displayed.ends_with('…'),
            "displayed truncation marker missing: {displayed}"
        );
    }
}

#[tokio::test]
async fn short_http_error_keeps_raw_body_until_display() {
    let secret = "configured-secret";
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(Some(secret));
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500).set_body_string(format!("denied {secret}")))
        .mount(&mock)
        .await;

    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), Some("test-key"));
    let err = client.call("Bug.get", BTreeMap::new()).await.unwrap_err();

    match err.underlying() {
        BzrError::HttpStatus { body, .. } => assert_eq!(body, "denied configured-secret"),
        other => assert!(matches!(other.underlying(), BzrError::HttpStatus { .. })),
    }
    assert_eq!(err.to_string(), "HTTP 500: denied [REDACTED]");
}

#[test]
fn diagnostic_redaction_caps_the_xmlrpc_status_preview() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let placeholder = "sample-value";
    let _context = crate::bugzilla_auth::active_api_key_test_guard(Some(placeholder));
    let prefix = "x".repeat(crate::http::DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES - 2);
    let body = format!("{prefix}{placeholder}");

    super::trace_http_error(reqwest::StatusCode::BAD_GATEWAY, &body);

    let log = capture.output();
    assert!(log.contains("XML-RPC HTTP error"));
    assert!(log.contains(&format!("body={prefix:?}")));
}

#[test]
fn http_error_debug_body_redacts_api_key() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let secret = "XmlRpcSecret123";
    let body = format!("request Bugzilla_api_key={secret} rejected");

    super::trace_http_error(reqwest::StatusCode::INTERNAL_SERVER_ERROR, &body);

    let log = capture.output();
    assert!(
        !log.contains(secret),
        "API key leaked in tracing output: {log}"
    );
    assert!(
        log.contains("Bugzilla_api_key=[REDACTED]"),
        "redaction marker missing from tracing output: {log}"
    );
}

#[tokio::test]
async fn http_error_body_read_failure_preserves_context() {
    for status in [400, 500] {
        let (url, _release, handle) = spawn_http_error_server(status, HttpBodyFailure::Truncated);
        let client = XmlRpcClient::new(test_http_client(), &url, Some("test-key"));

        let err = client.call("Bug.get", BTreeMap::new()).await.unwrap_err();
        handle.join().unwrap();

        match err.underlying() {
            BzrError::HttpStatus {
                status: actual,
                body,
            } => {
                assert_eq!(*actual, status);
                assert!(
                    body.contains("failed to read response body"),
                    "body should preserve read failure context, got: {body}"
                );
            }
            other => assert!(matches!(other.underlying(), BzrError::HttpStatus { .. })),
        }
        let detail = err.structured_detail();
        assert_eq!(detail["kind"], "request");
        assert_eq!(detail["status"], status);
        assert_eq!(detail["transient"], status == 500);
        assert_eq!(detail["retryable"], false);
    }
}

#[tokio::test]
async fn anonymous_xmlrpc_call_omits_api_key() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500))
        .expect(1)
        .mount(&mock)
        .await;

    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), None);
    let _ = client.call("Bug.get", BTreeMap::new()).await;

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let body = std::str::from_utf8(&requests[0].body).unwrap();
    assert!(!body.contains(crate::bugzilla_auth::AUTH_QUERY_PARAM));
}

#[tokio::test]
async fn strict_xmlrpc_non_success_never_parses_valid_looking_body() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", "/landed")
                .set_body_string(crate::test_helpers::xmlrpc_bug_response(42, "unused")),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/landed"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let client = XmlRpcClient::new(
        crate::tls::build_no_redirect_tls_client(
            &crate::tls::TlsConfig::default(),
            crate::http::REQUEST_TIMEOUT,
        )
        .unwrap(),
        &mock.uri(),
        None,
    );
    let error = client
        .call_strict("Bug.get", BTreeMap::new())
        .await
        .unwrap_err();
    assert!(matches!(
        error.underlying(),
        BzrError::HttpStatus { status: 302, .. }
    ));
}

/// Folding a refusal into `HttpStatus` would classify it as a transport
/// failure, and `dispatch_xmlrpc_first` would answer it by re-fetching the
/// same oversized body over REST (#740, ADR 0068).
#[tokio::test]
async fn an_over_limit_error_body_is_refused_not_reclassified() {
    let error = BzrError::from(crate::http::BodyReadError::TooLarge {
        operation: "XML-RPC error response".to_owned(),
        limit_bytes: 67_108_864,
    });

    assert!(
        !error.is_transport_failure(),
        "a refusal must not be answered by a second fetch",
    );
    assert_eq!(error.exit_code(), 16);
}

// ── Single attempt (#1052, #1027) ───────────────────────────────────

/// A connect error is the one failure the shared retry policy retries for a
/// POST, so it is where a budget leaking into a zero-budget client would show.
#[tokio::test]
async fn xmlrpc_connect_failure_without_budget_is_single_attempt() {
    // Reserve a local port without listening so every connect is refused.
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let http = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .build()
        .unwrap();
    let client = XmlRpcClient::new(http, &base, Some("test-key"));

    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    for strict in [false, true] {
        let result = if strict {
            client.call_strict("Bug.get", BTreeMap::new()).await
        } else {
            client.call("Bug.get", BTreeMap::new()).await
        };
        assert!(
            matches!(result.as_ref().map_err(BzrError::underlying), Err(BzrError::Http(ref e)) if e.is_connect()),
            "strict={strict}: expected a connect error, got {result:?}"
        );
    }
    let log = capture.output();
    assert!(
        !log.contains("retrying after backoff"),
        "XML-RPC retried: {log}"
    );
}

#[tokio::test]
async fn xmlrpc_debug_log_omits_base_url_userinfo() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let base = server.uri().replacen("http://", "http://user:secret@", 1);
    let client = XmlRpcClient::new(test_http_client(), &base, None);

    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let _ = client.call("Bug.get", BTreeMap::new()).await;

    let log = capture.output();
    assert!(
        log.contains("/xmlrpc.cgi"),
        "response URL must be logged: {log}"
    );
    assert!(
        !log.contains("secret"),
        "userinfo leaked into the log: {log}"
    );
}

// ── #1027: --retry budget with method-aware replay (ADR 0153) ──────

const READ_METHODS: [&str; 7] = [
    "Bug.possible_duplicates",
    "Bug.attachments",
    "Bug.comments",
    "Bug.get",
    "Bug.search",
    "Bugzilla.extensions",
    "Group.get",
];

const WRITE_METHODS: [&str; 6] = [
    "Bug.update_tags",
    "Component.update",
    "ExternalBugs.add_external_bug",
    "User.create",
    "User.login",
    "User.logout",
];

/// A server answering `failures` transient 503s before a valid response.
async fn transient_then_ok(failures: u64) -> MockServer {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "0"))
        .up_to_n_times(failures)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(crate::test_helpers::xmlrpc_bug_response(42, "retried")),
        )
        .mount(&mock)
        .await;
    mock
}

fn budgeted_client(base_url: &str, retry_max: u32) -> XmlRpcClient {
    let mut client = XmlRpcClient::new(test_http_client(), base_url, None);
    client.set_retry_max(retry_max);
    client
}

async fn request_count(mock: &MockServer) -> usize {
    mock.received_requests().await.unwrap().len()
}

#[tokio::test]
async fn xmlrpc_read_methods_retry_a_transient_status() {
    for name in READ_METHODS {
        let mock = transient_then_ok(1).await;
        let client = budgeted_client(&mock.uri(), 1);
        let result = client.call(name, BTreeMap::new()).await;
        assert!(result.is_ok(), "{name}: {result:?}");
        assert_eq!(request_count(&mock).await, 2, "{name}");
    }
}

#[tokio::test]
async fn xmlrpc_write_methods_are_not_replayed_after_a_status() {
    for name in WRITE_METHODS {
        let mock = transient_then_ok(1).await;
        let client = budgeted_client(&mock.uri(), 1);
        let result = client.call(name, BTreeMap::new()).await;
        assert!(
            matches!(
                result.as_ref().map_err(BzrError::underlying),
                Err(BzrError::HttpStatus { status: 503, .. })
            ),
            "{name}: {result:?}"
        );
        assert_eq!(request_count(&mock).await, 1, "{name}");
    }
}

#[tokio::test]
async fn xmlrpc_strict_call_ignores_the_retry_budget() {
    let mock = transient_then_ok(1).await;
    let client = budgeted_client(&mock.uri(), 1);
    let result = client.call_strict("Bug.get", BTreeMap::new()).await;
    assert!(
        matches!(
            result.as_ref().map_err(BzrError::underlying),
            Err(BzrError::HttpStatus { status: 503, .. })
        ),
        "{result:?}"
    );
    assert_eq!(request_count(&mock).await, 1);
}

#[tokio::test]
async fn xmlrpc_read_without_budget_sends_once() {
    let mock = transient_then_ok(1).await;
    let client = budgeted_client(&mock.uri(), 0);
    let result = client.call("Bug.get", BTreeMap::new()).await;
    assert!(
        matches!(
            result.as_ref().map_err(BzrError::underlying),
            Err(BzrError::HttpStatus { status: 503, .. })
        ),
        "{result:?}"
    );
    assert_eq!(request_count(&mock).await, 1);
}

/// A connect error precedes dispatch, so a budgeted write retries it like a
/// REST POST does; a strict call still sends once.
#[tokio::test]
async fn xmlrpc_connect_failure_retries_writes_but_not_strict_calls() {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let http = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .build()
        .unwrap();
    let mut client = XmlRpcClient::new(http, &base, None);
    client.set_retry_max(1);

    for (strict, expected_retries) in [(false, 1), (true, 0)] {
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
        let result = if strict {
            client.call_strict("Bug.get", BTreeMap::new()).await
        } else {
            client.call("Bug.update_tags", BTreeMap::new()).await
        };
        assert!(
            matches!(result.as_ref().map_err(BzrError::underlying), Err(BzrError::Http(ref e)) if e.is_connect()),
            "strict={strict}: {result:?}"
        );
        assert_eq!(
            capture.output().matches("retrying after backoff").count(),
            expected_retries,
            "strict={strict}"
        );
    }
}

#[tokio::test]
async fn ordinary_calls_keep_numeric_parse_diagnostics() {
    let mock = MockServer::start().await;
    let body = "<methodResponse><params><param><value><int>field-marker</int></value>\
        </param></params></methodResponse>";
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .expect(1)
        .mount(&mock)
        .await;
    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), None);
    let error = client.call("Bug.get", BTreeMap::new()).await.unwrap_err();
    assert!(error.to_string().contains("invalid integer 'field-marker'"));
}

#[tokio::test]
async fn ordinary_calls_still_replace_invalid_utf8() {
    let mock = MockServer::start().await;
    let body = b"<methodResponse><params><param><value><string>a\xffb</string></value>\
        </param></params></methodResponse>";
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body.to_vec()))
        .expect(1)
        .mount(&mock)
        .await;
    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), None);
    let result = client.call("Bug.get", BTreeMap::new()).await.unwrap();
    assert_eq!(result.as_str(), Some("a\u{fffd}b"));
}

#[tokio::test]
async fn recovery_response_xmlrpc_preserves_status_guidance_for_both_policies() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(503)
                .insert_header("Retry-After", "70")
                .set_body_string("private detail"),
        )
        .expect(2)
        .mount(&mock)
        .await;
    let client = XmlRpcClient::new(test_http_client(), &mock.uri(), None);
    for strict in [false, true] {
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
        let error = client
            .call_with_status_policy("Bug.get", BTreeMap::new(), strict)
            .await
            .unwrap_err();
        assert_eq!(error.exit_code(), 5);
        assert_eq!(error.structured_detail()["transient"], true);
        assert_eq!(error.structured_detail()["retry_after_secs"], 70);
        assert_eq!(error.structured_detail()["kind"], "request");
        let log = capture.output();
        assert!(log.contains("XML-RPC response") && log.contains("503"));
        assert_eq!(log.contains("private detail"), !strict);
    }
}

#[tokio::test]
async fn recovery_response_xmlrpc_body_timeout_keeps_http_disposition_and_kind() {
    let (url, release, handle) = spawn_http_error_server(400, HttpBodyFailure::Timeout);
    let http = reqwest::Client::builder()
        .read_timeout(std::time::Duration::from_millis(500))
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap();
    let client = XmlRpcClient::new(http, &url, None);
    let result = client.call("Bug.get", BTreeMap::new()).await;
    release.send(()).unwrap();
    handle.join().unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 5);
    assert_eq!(error.structured_detail()["status"], 400);
    assert_eq!(error.structured_detail()["kind"], "timeout");
    assert_eq!(error.structured_detail()["transient"], true);
}

#[test]
fn safe_diagnostic_xmlrpc_trace_preserves_ordinary_text() {
    let _redaction = crate::bugzilla_auth::active_api_key_test_guard(None);
    for field in crate::bugzilla_auth::CREDENTIAL_FIELDS {
        let (capture, _trace) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
        let body = format!("ordinary\n{field}=synthetic-fixture-value after");
        super::trace_http_error(reqwest::StatusCode::BAD_GATEWAY, &body);
        let log = capture.output();
        assert!(!log.contains("synthetic-fixture-value"), "{log}");
        assert!(log.contains("body=\"ordinary\\n"), "{log}");
        assert!(log.contains("after") && log.contains("[REDACTED]"), "{log}");
    }
}

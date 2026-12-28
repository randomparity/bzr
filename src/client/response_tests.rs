#![expect(clippy::disallowed_methods, clippy::unwrap_used, clippy::panic)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;

use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::client::test_helpers::test_client;
use crate::client::UserDetailLevel;

fn debug_logging_guard() -> tracing::dispatcher::DefaultGuard {
    let (_capture, guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    guard
}

fn multibyte_body_crossing_preview_boundary() -> String {
    let mut body = "a".repeat(super::BODY_PREVIEW_MAX_BYTES - 1);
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

fn assert_log_redacted(log: &str, secret: &str) {
    assert!(
        !log.contains(secret),
        "API key leaked in tracing output: {log}"
    );
    assert!(
        log.contains("Bugzilla_api_key=[REDACTED]"),
        "redaction marker missing from tracing output: {log}"
    );
}

fn minimal_strict_rest_bug() -> serde_json::Value {
    serde_json::json!({
        "bugs": [{
            "id": 42,
            "blocks": [],
            "depends_on": []
        }],
        "faults": []
    })
}

async fn parse_strict_rest_bug(
    body: serde_json::Value,
) -> crate::error::Result<
    std::result::Result<crate::types::BugAdjacencyBug, crate::types::BugAdjacencyError>,
> {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .expect(1)
        .mount(&mock)
        .await;
    let client = test_client(&mock.uri());
    let response = client
        .http
        .get(format!("{}/rest/bug/42", mock.uri()))
        .send()
        .await
        .unwrap();

    client
        .parse_strict_bug_adjacency_response(response, "42")
        .await
}

#[test]
fn bug_adjacency_rest_object_decoder_rejects_lists_and_keeps_duplicate_keys() {
    #[derive(Deserialize)]
    struct Sample {
        name: String,
    }

    let JsonObject(sample) =
        serde_json::from_str::<JsonObject<Sample>>(r#"{"name":"sample"}"#).unwrap();
    assert_eq!(sample.name, "sample");
    assert!(serde_json::from_str::<JsonObject<serde_json::Value>>("[]").is_err());
    let duplicate = serde_json::from_str::<JsonObject<Sample>>(r#"{"name":"one","name":"two"}"#);
    assert!(matches!(duplicate, Err(error) if error.to_string().contains("duplicate field")));
}

#[tokio::test]
async fn bug_adjacency_rest_requires_objects_at_each_record_boundary() {
    for body in [
        serde_json::json!(false),
        serde_json::json!({"bugs": [false]}),
        serde_json::json!({"faults": [false]}),
    ] {
        let error = parse_strict_rest_bug(body).await.unwrap_err();
        assert!(
            matches!(error.underlying(), BzrError::DataIntegrity(ref message) if message.contains("a JSON object"))
        );
    }

    let error = parse_strict_adjacency_resource_error("false", "42").unwrap_err();
    assert!(
        matches!(error.underlying(), BzrError::DataIntegrity(ref message) if message.contains("a JSON object"))
    );
}

#[tokio::test]
async fn bug_adjacency_rest_ignores_structured_assignee_detail_byte_equivalently() {
    let without = parse_strict_rest_bug(minimal_strict_rest_bug())
        .await
        .unwrap()
        .unwrap();
    let mut body = minimal_strict_rest_bug();
    body["bugs"][0]["assigned_to_detail"] = serde_json::json!({
        "unfamiliar_string": "value",
        "unfamiliar_null": null,
        "unfamiliar_array": [1, true, {"nested": "value"}],
        "unfamiliar_object": {"deeper": [null, 2]}
    });
    let with = parse_strict_rest_bug(body).await.unwrap().unwrap();

    assert_eq!(
        serde_json::to_vec(&without).unwrap(),
        serde_json::to_vec(&with).unwrap()
    );
}

#[tokio::test]
async fn bug_adjacency_rest_normalizes_scalar_and_array_version() {
    for (wire, expected) in [
        (serde_json::json!("rawhide"), vec!["rawhide"]),
        (serde_json::json!([]), Vec::<&str>::new()),
        (serde_json::json!(["40", "rawhide"]), vec!["40", "rawhide"]),
    ] {
        let mut body = minimal_strict_rest_bug();
        body["bugs"][0]["version"] = wire;
        let bug = parse_strict_rest_bug(body).await.unwrap().unwrap();
        assert_eq!(
            bug.version.unwrap(),
            expected.into_iter().map(str::to_string).collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn bug_adjacency_rest_rejects_malformed_version_lists() {
    for wire in [
        serde_json::json!(null),
        serde_json::json!(7),
        serde_json::json!({}),
        serde_json::json!(["rawhide", 7]),
        serde_json::json!([["rawhide"]]),
    ] {
        let mut body = minimal_strict_rest_bug();
        body["bugs"][0]["version"] = wire;
        assert!(parse_strict_rest_bug(body).await.is_err());
    }
}

#[tokio::test]
async fn bug_adjacency_rest_rejects_non_object_assignee_detail() {
    for detail in [
        serde_json::json!("scalar"),
        serde_json::json!(["array"]),
        serde_json::Value::Null,
    ] {
        let mut body = minimal_strict_rest_bug();
        body["bugs"][0]["assigned_to_detail"] = detail;

        assert!(matches!(
            parse_strict_rest_bug(body).await,
            Err(crate::error::BzrError::DataIntegrity(_))
        ));
    }
}

#[tokio::test]
async fn bug_adjacency_rest_still_rejects_unrelated_unknown_bug_key() {
    let mut body = minimal_strict_rest_bug();
    body["bugs"][0]["reporter_detail"] = serde_json::json!({});

    assert!(matches!(
        parse_strict_rest_bug(body).await,
        Err(crate::error::BzrError::DataIntegrity(_))
    ));
}

#[test]
fn strict_adjacency_resource_error_accepts_closed_integer_and_decimal_codes() {
    for (code, expected) in [
        (
            serde_json::json!(100),
            crate::types::BugAdjacencyError::NotFoundAlias,
        ),
        (
            serde_json::json!("100"),
            crate::types::BugAdjacencyError::NotFoundAlias,
        ),
        (
            serde_json::json!(101),
            crate::types::BugAdjacencyError::NotFoundId,
        ),
        (
            serde_json::json!("101"),
            crate::types::BugAdjacencyError::NotFoundId,
        ),
        (
            serde_json::json!(102),
            crate::types::BugAdjacencyError::Inaccessible,
        ),
        (
            serde_json::json!("102"),
            crate::types::BugAdjacencyError::Inaccessible,
        ),
    ] {
        let requested = if matches!(expected, crate::types::BugAdjacencyError::NotFoundAlias) {
            "missing/alias"
        } else {
            "42"
        };
        let body = serde_json::json!({
            "error": true,
            "code": code,
            "message": "discarded prose",
            "documentation": "https://example.invalid/docs"
        })
        .to_string();

        let outcome = parse_strict_adjacency_resource_error(&body, requested)
            .unwrap()
            .unwrap_err();
        assert_eq!(outcome, expected);
    }
}

#[test]
fn strict_adjacency_resource_error_rejects_open_or_malformed_envelopes() {
    for body in [
        serde_json::json!({"error": false, "code": 101}),
        serde_json::json!({"error": true, "code": 100_500}),
        serde_json::json!({"error": true, "code": "0101"}),
        serde_json::json!({"error": true, "code": "32610"}),
        serde_json::json!({"error": true, "code": 101.0}),
        serde_json::json!({"error": true, "code": 101, "extra": true}),
        serde_json::json!({"error": true, "code": 101, "bugs": []}),
        serde_json::json!({"error": true, "code": 101, "message": 7}),
    ] {
        assert!(parse_strict_adjacency_resource_error(&body.to_string(), "42").is_err());
    }
    assert!(parse_strict_adjacency_resource_error("not json", "42").is_err());
}

#[test]
fn diagnostic_redaction_keeps_the_safe_rest_trace_prefix() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::TRACE);
    let placeholder = "sample-value";
    let _context = crate::bugzilla_auth::active_api_key_test_guard(Some(placeholder));
    let leading = r#"{"value":""#;
    let prefix = format!(
        "{leading}{}",
        "x".repeat(BODY_TRACE_MAX_BYTES - leading.len() - 2)
    );
    let body = format!(r#"{prefix}{placeholder}"}}"#);
    BugzillaClient::parse_body_to_value(
        &body,
        &crate::http::safe_url(&reqwest::Url::parse("http://bugzilla.test").unwrap()),
    )
    .unwrap();

    let log = capture.output();
    assert!(log.contains("response body"));
    assert!(log.contains(&format!("body={prefix:?}")));
}

#[test]
fn diagnostic_redaction_caps_the_rest_json_failure_preview() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let placeholder = "sample-value";
    let _context = crate::bugzilla_auth::active_api_key_test_guard(Some(placeholder));
    let leading = "invalid JSON ";
    let prefix = format!(
        "{leading}{}",
        "x".repeat(BODY_PREVIEW_MAX_BYTES - leading.len() - 2)
    );
    let body = format!("{prefix}{placeholder}");
    assert!(BugzillaClient::parse_body_to_value(
        &body,
        &crate::http::safe_url(&reqwest::Url::parse("http://bugzilla.test").unwrap())
    )
    .is_err());

    let log = capture.output();
    assert!(log.contains("JSON deserialization failed"));
    assert!(log.contains(&format!("body_preview={prefix:?}")));
}

#[test]
fn diagnostic_redaction_caps_the_rest_status_preview() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let placeholder = "sample-value";
    let _context = crate::bugzilla_auth::active_api_key_test_guard(Some(placeholder));
    let prefix = format!("{{{}", "x".repeat(BODY_PREVIEW_MAX_BYTES - 3));
    let body = format!("{prefix}{placeholder}");
    let err = BugzillaClient::error_from_status_body(
        reqwest::StatusCode::BAD_GATEWAY,
        &body,
        ErrorPreview::Standard,
    );

    let log = capture.output();
    assert!(err.to_string().starts_with("HTTP 502: "));
    assert!(log.contains("API error response"));
    assert!(log.contains(&format!("body={prefix:?}")));
}

#[test]
fn trace_response_body_redacts_api_key() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::TRACE);
    let secret = "TraceSecret123";
    let body = format!(r#"{{"echo":"Bugzilla_api_key={secret}"}}"#);

    BugzillaClient::parse_body_to_value(
        &body,
        &crate::http::safe_url(&reqwest::Url::parse("http://bugzilla.test").unwrap()),
    )
    .unwrap();

    assert_log_redacted(&capture.output(), secret);
}

#[test]
fn invalid_json_debug_preview_redacts_api_key() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let secret = "InvalidJsonSecret123";
    let body = format!("not json Bugzilla_api_key={secret}");

    let _ = BugzillaClient::parse_body_to_value(
        &body,
        &crate::http::safe_url(&reqwest::Url::parse("http://bugzilla.test").unwrap()),
    );

    assert_log_redacted(&capture.output(), secret);
}

#[test]
fn error_payload_debug_message_redacts_api_key() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let secret = "PayloadSecret123";
    let value = serde_json::json!({
        "error": true,
        "code": 102,
        "message": format!("request Bugzilla_api_key={secret} rejected")
    });

    let _ = BugzillaClient::check_bugzilla_200_error(&value, "http://bugzilla.test", false);

    assert_log_redacted(&capture.output(), secret);
}

#[tokio::test]
async fn http_error_debug_body_redacts_api_key() {
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::DEBUG);
    let mock = MockServer::start().await;
    let secret = "HttpErrorSecret123";
    Mock::given(method("GET"))
        .and(path("/error"))
        .respond_with(
            ResponseTemplate::new(500)
                .set_body_string(format!("request Bugzilla_api_key={secret} rejected")),
        )
        .mount(&mock)
        .await;
    let client = test_client(&mock.uri());
    let response = reqwest::Client::new()
        .get(format!("{}/error", mock.uri()))
        .send()
        .await
        .unwrap();

    let _ = client
        .check_response_status(response, ErrorPreview::Standard)
        .await;

    assert_log_redacted(&capture.output(), secret);
}

#[tokio::test]
async fn api_error_with_200_status() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/product"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 301,
            "message": "You are not authorized to access that product."
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_product("Secret").await.unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("301"), "expected error code 301: {msg}");
    assert!(
        msg.contains("not authorized"),
        "expected auth error message: {msg}"
    );
}

#[tokio::test]
async fn api_error_with_200_and_data_returns_data() {
    // Some servers (e.g. IBM LTC) return error fields alongside real
    // data. The data should be used and the error logged as a warning.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 100_500,
            "message": "MirrorTool internal error",
            "bugs": [{"id": 42, "summary": "test bug", "status": "NEW"}]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let bug = client.get_bug("42", None, None).await.unwrap();
    assert_eq!(bug.id, 42);
    assert_eq!(bug.summary.as_deref(), Some("test bug"));
}

#[tokio::test]
async fn http_500_returns_error() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(500).set_body_string("Internal Server Error"))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client
        .search_users("anyone", UserDetailLevel::Basic)
        .await
        .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("500") || msg.contains("Internal Server Error"),
        "expected 500 error: {msg}"
    );
}

#[tokio::test]
async fn api_error_with_string_code_parsed_correctly() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": true,
            "code": "32610",
            "message": "For security reasons, you must use HTTP POST."
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let resp = client
        .http
        .get(format!("{}/rest/group", mock.uri()))
        .send()
        .await
        .unwrap();
    let err = client
        .check_response_status(resp, ErrorPreview::Standard)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err.underlying(),
            crate::error::BzrError::Api { code: 32610, .. }
        ),
        "expected Api error with code 32610, got: {err}"
    );
}

#[test]
fn parse_body_to_value_handles_multibyte_debug_preview_boundary() {
    let _guard = debug_logging_guard();
    let body = multibyte_body_crossing_preview_boundary();

    let err = BugzillaClient::parse_body_to_value(
        &body,
        &crate::http::safe_url(&reqwest::Url::parse("https://bugzilla.example/rest/bug").unwrap()),
    )
    .unwrap_err();

    assert!(
        matches!(err.underlying(), crate::error::BzrError::Deserialize(_)),
        "invalid JSON should return a deserialize error, got: {err}"
    );
}

#[tokio::test]
async fn http_error_preview_handles_multibyte_debug_preview_boundary() {
    let _guard = debug_logging_guard();
    let mock = MockServer::start().await;
    let body = multibyte_body_crossing_preview_boundary();
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(500).set_body_string(body.clone()))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let resp = client
        .http
        .get(format!("{}/rest/group", mock.uri()))
        .send()
        .await
        .unwrap();
    let err = client
        .check_response_status(resp, ErrorPreview::Standard)
        .await
        .unwrap_err();

    let expected = format!("{}…", "a".repeat(super::BODY_PREVIEW_MAX_BYTES - 1));
    assert!(
        matches!(err.underlying(), crate::error::BzrError::HttpStatus { status: 500, body: returned }
                if returned == &expected
        ),
        "expected HTTP 500 with a UTF-8-safe bounded body, got: {err}"
    );
    assert_eq!(err.exit_code(), 5);
    assert_eq!(err.error_type(), "http");
}

#[tokio::test]
async fn http_error_preview_redacts_bare_key_crossing_boundary() {
    let secret = "configured-secret";
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(Some(secret));
    let mock = MockServer::start().await;
    let body = format!(
        "{}{secret} trailing",
        "a".repeat(BODY_PREVIEW_MAX_BYTES - 4)
    );
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(500).set_body_string(body))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let resp = client
        .http
        .get(format!("{}/rest/group", mock.uri()))
        .send()
        .await
        .unwrap();
    let err = client
        .check_response_status(resp, ErrorPreview::Standard)
        .await
        .unwrap_err();

    match err.underlying() {
        crate::error::BzrError::HttpStatus { body, .. } => {
            assert!(!body.contains("conf"), "stored key prefix leaked: {body}");
            assert!(body.ends_with('…'), "truncation marker missing: {body}");
            assert!(
                !body.contains("[REDACTED]"),
                "raw body was redacted: {body}"
            );
            assert!(body.len() <= BODY_PREVIEW_MAX_BYTES + '…'.len_utf8());
        }
        other => assert!(matches!(
            other.underlying(),
            crate::error::BzrError::HttpStatus { .. }
        )),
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
        Mock::given(method("GET"))
            .and(path("/rest/group"))
            .respond_with(ResponseTemplate::new(500).set_body_string(body))
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        let resp = client
            .http
            .get(format!("{}/rest/group", mock.uri()))
            .send()
            .await
            .unwrap();
        let err = client
            .check_response_status(resp, ErrorPreview::Standard)
            .await
            .unwrap_err();

        match err.underlying() {
            crate::error::BzrError::HttpStatus { body, .. } => {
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
            other => assert!(matches!(
                other.underlying(),
                crate::error::BzrError::HttpStatus { .. }
            )),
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
async fn http_error_body_read_failure_preserves_bounded_context() {
    for status in [400, 500] {
        let (url, _release, handle) = spawn_http_error_server(status, HttpBodyFailure::Truncated);
        let client = test_client(&url);
        let resp = client.http.get(&url).send().await.unwrap();

        let err = client
            .check_response_status(resp, ErrorPreview::Standard)
            .await
            .unwrap_err();
        handle.join().unwrap();

        match err.underlying() {
            crate::error::BzrError::HttpStatus {
                status: actual,
                body,
            } => {
                assert_eq!(*actual, status);
                assert!(
                    body.contains("failed to read response body"),
                    "missing context: {body}"
                );
                assert!(body.len() <= BODY_PREVIEW_MAX_BYTES + '…'.len_utf8());
            }
            other => assert!(matches!(
                other.underlying(),
                crate::error::BzrError::HttpStatus { .. }
            )),
        }
        let detail = err.structured_detail();
        assert_eq!(detail["kind"], "request");
        assert_eq!(detail["status"], status);
        assert_eq!(detail["transient"], status == 500);
        assert_eq!(detail["retryable"], false);
    }
}

#[test]
fn error_response_parses_unsigned_integer_code() {
    let json = r#"{"error":true,"code":32610,"message":"x"}"#;
    let err: super::ErrorResponse = serde_json::from_str(json).unwrap();
    assert_eq!(err.code, 32610);
}

#[test]
fn error_response_parses_negative_integer_code() {
    let json = r#"{"error":true,"code":-7,"message":"x"}"#;
    let err: super::ErrorResponse = serde_json::from_str(json).unwrap();
    assert_eq!(err.code, -7);
}

#[tokio::test]
async fn api_200_error_without_code_field_uses_minus_one() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "message": "no code"
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client
        .get_json_query::<serde_json::Value>("group", &[])
        .await
        .unwrap_err();
    assert!(
        matches!(
            err.underlying(),
            crate::error::BzrError::Api { code: -1, .. }
        ),
        "expected Api error with code -1, got: {err}"
    );
}

#[tokio::test]
async fn api_200_error_with_string_code_parsed_correctly() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": "32610",
            "message": "For security reasons, you must use HTTP POST."
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err: crate::error::BzrError = client
        .get_json_query::<serde_json::Value>("group", &[])
        .await
        .unwrap_err();
    assert!(
        matches!(
            err.underlying(),
            crate::error::BzrError::Api { code: 32610, .. }
        ),
        "expected Api error with code 32610, got: {err}"
    );
}

#[tokio::test]
async fn api_200_error_with_out_of_range_unsigned_code_is_malformed() {
    let mock = MockServer::start().await;
    let code = u64::try_from(i64::MAX).unwrap() + 1;
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": code,
            "message": "code is outside signed range"
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client
        .get_json_query::<serde_json::Value>("group", &[])
        .await
        .unwrap_err();

    assert!(
        matches!(err.underlying(), crate::error::BzrError::Deserialize(message)
                if message.contains("Bugzilla error response")
        ),
        "expected malformed Bugzilla error response, got: {err}"
    );
}

#[test]
fn format_body_preview_returns_short_body_unchanged_in_content() {
    let body = r#"{"error":false,"attachments":[]}"#;
    let preview = crate::http::single_line_body_preview(body).to_string();
    assert!(
        preview.contains(r#""attachments":[]"#),
        "should contain original JSON: {preview}"
    );
    assert!(
        !preview.ends_with('…'),
        "short body should not be truncated: {preview}"
    );
}

#[test]
fn format_body_preview_truncates_long_body_with_ellipsis() {
    let body = "x".repeat(2048);
    let preview = crate::http::single_line_body_preview(&body).to_string();
    assert!(
        preview.ends_with('…'),
        "long body should end with ellipsis: ...{}",
        &preview[preview.len().saturating_sub(20)..]
    );
    // Length check: 512 'x' chars + 1 ellipsis char (3 bytes UTF-8) = 515 bytes max for the content.
    assert!(
        preview.chars().count() <= 513,
        "preview should be <=513 chars (512 + ellipsis), got {}",
        preview.chars().count()
    );
}

#[test]
fn format_body_preview_redacts_api_key_in_body() {
    let body = r#"{"echo":"http://h/rest/bug?Bugzilla_api_key=Sup3rSecret&x=1"}"#;
    let preview = crate::http::single_line_body_preview(body).to_string();
    assert!(
        !preview.contains("Sup3rSecret"),
        "API key must be redacted: {preview}"
    );
    assert!(
        preview.contains("Bugzilla_api_key=[REDACTED]"),
        "redaction marker missing: {preview}"
    );
}

#[test]
fn format_body_preview_collapses_internal_whitespace() {
    let body = "{\n  \"a\": 1,\n\t\"b\": 2\n}";
    let preview = crate::http::single_line_body_preview(body).to_string();
    assert!(
        !preview.contains('\n'),
        "newlines should be collapsed: {preview:?}"
    );
    assert!(
        !preview.contains('\t'),
        "tabs should be collapsed: {preview:?}"
    );
}

#[test]
fn format_body_preview_truncates_on_utf8_boundary() {
    // 200 ASCII chars + 200 multi-byte chars (3 bytes each, ☃ = U+2603) = 800 bytes total.
    // Truncation at 512 *bytes* must not split a multi-byte character.
    let mut body = "a".repeat(200);
    for _ in 0..200 {
        body.push('☃');
    }
    let preview = crate::http::single_line_body_preview(&body).to_string();
    // If we sliced mid-codepoint, this would panic before reaching the assert.
    // Confirm the trailing ellipsis is intact (proves no panic and proves truncation occurred).
    assert!(preview.ends_with('…'), "expected truncation: {preview}");
}

#[test]
fn format_body_preview_handles_empty_body() {
    let preview = crate::http::single_line_body_preview("").to_string();
    assert_eq!(preview, "", "empty body should produce empty preview");
}

#[test]
fn try_envelopes_returns_first_candidate_match() {
    let value = serde_json::json!({"bugs": {"42": [{"id": 1}]}});
    let extract_bugs: fn(&serde_json::Value) -> Result<i32> = |_v| Ok(1);
    let extract_attachments: fn(&serde_json::Value) -> Result<i32> = |_v| Ok(2);
    let result = BugzillaClient::try_envelopes(
        &value,
        &[("bugs", extract_bugs), ("attachments", extract_attachments)],
    )
    .unwrap();
    assert_eq!(
        result, 1,
        "should pick `bugs` extractor when `bugs` key is present"
    );
}

#[test]
fn try_envelopes_falls_back_to_alt_envelope() {
    let value = serde_json::json!({"attachments": [{"id": 1}]});
    let extract_bugs: fn(&serde_json::Value) -> Result<i32> = |_v| Ok(1);
    let extract_attachments: fn(&serde_json::Value) -> Result<i32> = |_v| Ok(2);
    let result = BugzillaClient::try_envelopes(
        &value,
        &[("bugs", extract_bugs), ("attachments", extract_attachments)],
    )
    .unwrap();
    assert_eq!(
        result, 2,
        "should pick `attachments` extractor when only `attachments` key is present"
    );
}

#[test]
fn try_envelopes_returns_first_error_when_no_candidate_matches() {
    let value = serde_json::json!({"unknown_key": "unknown_value"});
    let extract_bugs: fn(&serde_json::Value) -> Result<i32> = |_v| {
        Err(crate::error::BzrError::Deserialize(
            "bugs extractor failed".into(),
        ))
    };
    let extract_attachments: fn(&serde_json::Value) -> Result<i32> = |_v| {
        Err(crate::error::BzrError::Deserialize(
            "attachments extractor failed".into(),
        ))
    };
    let err = BugzillaClient::try_envelopes(
        &value,
        &[("bugs", extract_bugs), ("attachments", extract_attachments)],
    )
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("tried envelopes"),
        "should mention attempted envelopes: {msg}"
    );
    assert!(msg.contains("bugs"), "should list 'bugs': {msg}");
    assert!(
        msg.contains("attachments"),
        "should list 'attachments': {msg}"
    );
    assert!(
        msg.contains("bugs extractor failed"),
        "should preserve first extractor's error: {msg}"
    );
    assert!(
        msg.contains("body preview"),
        "should include body preview: {msg}"
    );
    assert!(
        msg.contains("unknown_key"),
        "preview should contain Value contents: {msg}"
    );
}

#[test]
fn try_envelopes_falls_through_when_keyed_extractor_errors() {
    // The `bugs` key is present but its value can't be extracted (wrong shape).
    // The fallback `attachments` extractor (no key required) should still run.
    let value = serde_json::json!({"bugs": "not_an_object", "attachments": [{"id": 1}]});
    let extract_bugs: fn(&serde_json::Value) -> Result<i32> =
        |_v| Err(crate::error::BzrError::Deserialize("bad bugs shape".into()));
    let extract_attachments: fn(&serde_json::Value) -> Result<i32> = |_v| Ok(2);
    let result = BugzillaClient::try_envelopes(
        &value,
        &[("bugs", extract_bugs), ("attachments", extract_attachments)],
    )
    .unwrap();
    assert_eq!(result, 2);
}

#[test]
fn format_body_preview_handles_exactly_512_byte_body() {
    // A body whose length exactly equals the truncation threshold should
    // be returned in full with no ellipsis (off-by-one boundary check).
    let body = "a".repeat(512);
    let preview = crate::http::single_line_body_preview(&body).to_string();
    assert_eq!(
        preview.chars().count(),
        512,
        "exact-512 body should not be truncated"
    );
    assert!(
        !preview.ends_with('…'),
        "exact-512 body should have no ellipsis: ...{}",
        &preview[preview.len().saturating_sub(20)..]
    );
}

#[tokio::test]
async fn parse_json_includes_body_preview_on_typed_failure() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            // Wrong shape — has neither `bugs` nor matches AttachmentBugResponse.
            "wrong_key": [1, 2, 3]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_attachments(42).await.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("body preview"),
        "error should include body preview: {msg}"
    );
    assert!(
        msg.contains("wrong_key"),
        "preview should contain offending JSON keys: {msg}"
    );
}

#[tokio::test]
async fn parse_json_includes_body_preview_on_invalid_json() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{not valid json"))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_attachments(42).await.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("body preview"),
        "error should include body preview: {msg}"
    );
    assert!(
        msg.contains("not valid json"),
        "preview should contain raw body: {msg}"
    );
}

#[tokio::test]
async fn parse_json_invalid_json_handles_multibyte_debug_preview_boundary() {
    let _guard = debug_logging_guard();
    let mock = MockServer::start().await;
    let body = multibyte_body_crossing_preview_boundary();
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_attachments(42).await.unwrap_err();
    assert!(
        matches!(err.underlying(), crate::error::BzrError::Deserialize(_)),
        "invalid JSON should return a deserialize error, got: {err}"
    );

    let msg = err.to_string();
    assert!(
        msg.contains("body preview"),
        "error should include body preview: {msg}"
    );
    assert!(msg.contains('…'), "preview should be truncated: {msg}");
}

/// When multiple present-keyed extractors both fail, only the FIRST error
/// must be surfaced.  The guard `first_error.is_none()` ensures this.
/// Replacing the guard with `true` would let later errors overwrite the first;
/// replacing with `false` would drop all errors — both mutations break this test.
#[test]
fn try_envelopes_preserves_first_error_when_multiple_keyed_extractors_fail() {
    // Both "bugs" and "attachments" keys are present in the JSON, so both
    // extractors run in the first pass.  Each returns a distinct error message.
    let value = serde_json::json!({
        "bugs": "wrong_shape",
        "attachments": "also_wrong"
    });

    let extract_bugs: fn(&serde_json::Value) -> Result<i32> = |_v| {
        Err(crate::error::BzrError::Deserialize(
            "FIRST_ERROR_FROM_BUGS".into(),
        ))
    };
    let extract_attachments: fn(&serde_json::Value) -> Result<i32> = |_v| {
        Err(crate::error::BzrError::Deserialize(
            "SECOND_ERROR_FROM_ATTACHMENTS".into(),
        ))
    };

    let err = BugzillaClient::try_envelopes(
        &value,
        &[("bugs", extract_bugs), ("attachments", extract_attachments)],
    )
    .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("FIRST_ERROR_FROM_BUGS"),
        "first extractor's error must be preserved: {msg}"
    );
    assert!(
        !msg.contains("SECOND_ERROR_FROM_ATTACHMENTS"),
        "second extractor's error must not replace the first: {msg}"
    );
}

#[tokio::test]
async fn parse_json_redacts_api_key_in_body_preview() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"echo":"http://h/rest?Bugzilla_api_key=LeakedKey9","wrong":true}"#,
        ))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_attachments(42).await.unwrap_err();
    let msg = err.to_string();
    assert!(
        !msg.contains("LeakedKey9"),
        "API key must not appear in error: {msg}"
    );
    assert!(
        msg.contains("[REDACTED]"),
        "redaction marker should be present: {msg}"
    );
}

// ── #504: an error payload beside an *empty* data key is not "data" ──────
//
// `has_data_fields` used to test key presence alone, so a server that
// answered a restricted-bug lookup with an error *and* an empty `bugs`
// placeholder had its error downgraded to a warning. The empty list then
// became `NotFound` — "bug not found" for a bug the caller could see.
// ADR 0015: the error is the only thing the server said, so it is fatal.

/// Build a 200 response carrying a Bugzilla error alongside `bugs: <value>`.
fn restricted_bug_body(bugs: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "error": true,
        "code": 102,
        "message": "You are not authorized to access bug #216593.",
        "bugs": bugs,
    })
}

async fn assert_restricted_bug_is_fatal(bugs: &serde_json::Value, case: &str) {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/216593"))
        .respond_with(ResponseTemplate::new(200).set_body_json(restricted_bug_body(bugs)))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_bug("216593", None, None).await.unwrap_err();

    assert!(
        matches!(err.underlying(), BzrError::Api { code: 102, .. }),
        "{case}: expected Api{{102}}, got {err:?}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("not authorized"),
        "{case}: server message must be relayed: {msg}"
    );
    assert!(
        !msg.contains("not found"),
        "{case}: must not be masked as not-found: {msg}"
    );
}

#[tokio::test]
async fn error_with_empty_array_data_key_is_fatal() {
    assert_restricted_bug_is_fatal(&serde_json::json!([]), "empty array").await;
}

#[tokio::test]
async fn error_with_empty_object_data_key_is_fatal() {
    assert_restricted_bug_is_fatal(&serde_json::json!({}), "empty object").await;
}

#[tokio::test]
async fn error_with_null_data_key_is_fatal() {
    assert_restricted_bug_is_fatal(&serde_json::Value::Null, "null").await;
}

#[tokio::test]
async fn error_beside_populated_data_key_stays_lenient() {
    // Regression guard for the IBM LTC accommodation: an extension's error
    // alongside real data is informational — the data is the answer.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/216593"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(restricted_bug_body(
                &serde_json::json!([{"id": 216_593, "summary": "restricted", "status": "NEW"}]),
            )),
        )
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let bug = client.get_bug("216593", None, None).await.unwrap();
    assert_eq!(bug.id, 216_593);
}

#[tokio::test]
async fn error_beside_nonempty_map_data_key_stays_lenient() {
    // `bug/<id>/comment` answers with a *map* keyed by bug id. A bug with no
    // comments still yields `bugs: {"42": {"comments": []}}` — the outer map
    // has a key, so it is data and the accompanying error stays a warning.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 100_500,
            "message": "MirrorTool internal error",
            "bugs": {"42": {"comments": []}},
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    assert!(client
        .get_comments_since(42, None)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn rejected_mutation_with_empty_data_key_is_not_success() {
    // `put_json`'s body check exists because some deployments report a
    // rejected mutation with a 200 status. An error payload carrying an empty
    // `bugs: []` defeated that guard the same way it defeated `bug view`:
    // `has_data_fields` saw the key and downgraded the error, so a failed
    // update was reported as success (#504, ADR 0015).
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 115,
            "message": "You are not permitted to edit bugs in product Secret.",
            "bugs": [],
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client
        .update_bug(42, &crate::types::bug::UpdateBugParams::default())
        .await
        .unwrap_err();
    assert!(
        matches!(err.underlying(), BzrError::Api { code: 115, .. }),
        "a rejected mutation must not be reported as success, got {err:?}"
    );
}

/// The two `BzrError::Api` construction sites both build their message from
/// server-supplied text. Whichever one fires, the rendered error must be
/// redacted — the assertion is on `to_string()`, the shared `Display` seam,
/// not on a redaction repeated at each site.
#[tokio::test]
async fn api_error_from_4xx_body_redacts_echoed_api_key() {
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(Some("test-key"));
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": true,
            "code": 32000,
            "message": "invalid request for test-key"
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let resp = client
        .http
        .get(format!("{}/rest/group", mock.uri()))
        .send()
        .await
        .unwrap();
    let err = client
        .check_response_status(resp, ErrorPreview::Standard)
        .await
        .unwrap_err();
    let msg = err.to_string();
    assert!(
        matches!(
            err.underlying(),
            crate::error::BzrError::Api { code: 32000, .. }
        ),
        "expected Api error from the 4xx body, got: {msg}"
    );
    assert!(!msg.contains("test-key"), "key leaked: {msg}");
    assert!(msg.contains("invalid request for [REDACTED]"), "{msg}");
}

#[tokio::test]
async fn api_error_from_200_error_payload_redacts_echoed_api_key() {
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(Some("test-key"));
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/product"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 301,
            "message": "denied for test-key"
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_product("Secret").await.unwrap_err();
    let msg = err.to_string();
    assert!(!msg.contains("test-key"), "key leaked: {msg}");
    assert!(msg.contains("denied for [REDACTED]"), "{msg}");
    assert!(msg.contains("301"), "code must survive: {msg}");
}

/// A non-JSON 4xx/5xx body falls through to `HttpStatus`, which carries the
/// raw body — the same gap, so it gets the same seam. The body here is the
/// realistic shape: an untruncated, multi-line error page echoing the request
/// URI twice, which a first-match-only redaction would leave half-exposed.
#[tokio::test]
async fn http_status_from_non_json_body_redacts_echoed_api_key() {
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(Some("test-key"));
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(500).set_body_string(
            "<title>500 invalid test-key</title>\n\
             upstream rejected test-key",
        ))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client
        .search_users("anyone", UserDetailLevel::Basic)
        .await
        .unwrap_err();
    let msg = err.to_string();
    match err.underlying() {
        crate::error::BzrError::HttpStatus { body, .. } => {
            assert_eq!(
                body.matches("test-key").count(),
                2,
                "raw body changed: {body}"
            );
        }
        other => assert!(matches!(
            other.underlying(),
            crate::error::BzrError::HttpStatus { .. }
        )),
    }
    assert!(
        matches!(
            err.underlying(),
            crate::error::BzrError::HttpStatus { status: 500, .. }
        ),
        "expected HttpStatus from the non-JSON body, got: {msg}"
    );
    assert!(!msg.contains("test-key"), "key leaked: {msg}");
    assert_eq!(
        msg.matches("[REDACTED]").count(),
        2,
        "both echoes must be redacted: {msg}"
    );
    assert!(
        msg.contains("upstream rejected"),
        "body text must survive: {msg}"
    );
}

/// The construction moved into `error_from_status_body` (ADR 0057) so the 401
/// alternate-auth fallback could share it. `ErrorResponse` defaults a missing
/// `code` to `default_error_code()`, and that default has to survive the move —
/// `bugzilla_error_code` reads the same sentinel back as "no signal".
#[tokio::test]
async fn error_body_without_a_code_reports_the_unknown_code_sentinel() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/group"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(serde_json::json!({"error": true, "message": "boom"})),
        )
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let resp = client
        .http
        .get(format!("{}/rest/group", mock.uri()))
        .send()
        .await
        .unwrap();
    let err = client
        .check_response_status(resp, ErrorPreview::Standard)
        .await
        .unwrap_err();
    match err.underlying() {
        BzrError::Api { code, message } => {
            assert_eq!(*code, -1);
            assert_eq!(message, "boom");
        }
        other => panic!("expected Api -1, got {other:?}"),
    }
}

#[test]
fn initial_auth_refusal_requires_a_named_bugzilla_error_code() {
    for (body, expected) in [
        (r#"{"error":true,"code":102}"#, Some(102)),
        (r#"{"error":true,"code":"410"}"#, Some(410)),
        (r#"[true,102,"sample"]"#, None),
        (r#"{"error":false,"code":102}"#, None),
        (r#"{"error":true}"#, None),
        ("plain challenge", None),
    ] {
        assert_eq!(BugzillaClient::initial_bugzilla_error_code(body), expected);
    }
}

// --- Bounded diagnostic previews (#1094) ---

fn unbounded_preview(value: &serde_json::Value) -> (String, usize) {
    let full = serde_json::to_string(value).unwrap();
    (
        crate::http::single_line_body_preview(&full).to_string(),
        full.chars().count().min(BODY_PREVIEW_MAX_BYTES),
    )
}

fn bounded_preview(value: &serde_json::Value) -> (String, usize) {
    let source = serialized_preview_source(value);
    (
        crate::http::single_line_body_preview(&source).to_string(),
        preview_char_count(&source),
    )
}

#[test]
fn preview_char_count_matches_unbounded_label() {
    for body in [
        String::new(),
        "short".to_string(),
        "a".repeat(BODY_PREVIEW_MAX_BYTES * 3),
        "é".repeat(BODY_PREVIEW_MAX_BYTES * 3),
        "😀".repeat(BODY_PREVIEW_MAX_BYTES - 1),
    ] {
        assert_eq!(
            preview_char_count(&body),
            body.chars().count().min(BODY_PREVIEW_MAX_BYTES),
            "label mismatch for a {}-byte body",
            body.len()
        );
    }
}

#[test]
fn serialized_preview_source_caps_a_multi_mib_value() {
    let value = serde_json::json!({ "bugs": vec!["x".repeat(1024); 4096] });
    let source = serialized_preview_source(&value);
    let limit = preview_capture_limit();
    assert!(
        source.len() <= limit && source.len() + 3 >= limit,
        "capture kept {} bytes, limit {limit}",
        source.len()
    );
    assert_eq!(bounded_preview(&value), unbounded_preview(&value));
}

#[test]
fn serialized_preview_source_keeps_a_value_of_exactly_the_limit() {
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(None);
    let limit = preview_capture_limit();
    let exact = serde_json::Value::String("a".repeat(limit - 2));
    assert_eq!(
        serialized_preview_source(&exact),
        serde_json::to_string(&exact).unwrap()
    );

    let over = serde_json::Value::String("a".repeat(limit - 1));
    let over_json = serde_json::to_string(&over).unwrap();
    assert_eq!(serialized_preview_source(&over), over_json[..limit]);
}

#[test]
fn serialized_preview_source_keeps_small_values_whole() {
    let value = serde_json::json!({ "unknown_key": "é😀" });
    assert_eq!(
        serialized_preview_source(&value),
        serde_json::to_string(&value).unwrap()
    );
}

#[test]
fn try_envelopes_preview_does_not_keep_a_long_key_straddling_the_cut() {
    let secret = format!("K{}", "q".repeat(4 * BODY_PREVIEW_MAX_BYTES));
    let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(Some(&secret));
    let filler = "a".repeat(BODY_PREVIEW_MAX_BYTES - 20);
    let value = serde_json::json!({ "unknown": format!("{filler}{secret} trailing") });
    let fail: fn(&serde_json::Value) -> Result<i32> =
        |_v| Err(crate::error::BzrError::Deserialize("no match".into()));

    let msg = BugzillaClient::try_envelopes(&value, &[("bugs", fail)])
        .unwrap_err()
        .to_string();

    assert!(!msg.contains("Kqq"), "straddling key prefix leaked: {msg}");
    assert!(msg.contains(&filler), "preview lost its safe prefix: {msg}");
    assert!(msg.ends_with('…'), "truncation marker missing: {msg}");
}

fn preview_fragment() -> impl proptest::strategy::Strategy<Value = String> {
    proptest::prop_oneof![
        proptest::strategy::Just("a".to_string()),
        proptest::strategy::Just("é".to_string()),
        proptest::strategy::Just("€".to_string()),
        proptest::strategy::Just("😀".to_string()),
        proptest::strategy::Just("\n".to_string()),
        proptest::strategy::Just("Bugzilla_api_key=".to_string()),
        proptest::strategy::Just("Bugzilla_token%3D".to_string()),
        proptest::strategy::Just("&".to_string()),
    ]
}

proptest::proptest! {
    #[test]
    fn bounded_preview_equals_unbounded_preview(
        fragments in proptest::collection::vec(preview_fragment(), 0..1200),
        key_len in 0_usize..3000,
        key_at in 0_usize..1200,
    ) {
        let key = (key_len >= 8).then(|| format!("Z{}", "z".repeat(key_len - 1)));
        let _redaction_guard = crate::bugzilla_auth::active_api_key_test_guard(key.as_deref());
        let mut text = String::new();
        for (index, fragment) in fragments.iter().enumerate() {
            if index == key_at {
                text.push_str(key.as_deref().unwrap_or_default());
            }
            text.push_str(fragment);
        }
        let value = serde_json::json!({ "unknown": text });
        proptest::prop_assert_eq!(bounded_preview(&value), unbounded_preview(&value));
    }
}

#[tokio::test]
async fn recovery_response_rest_keeps_api_identity_with_status_and_delay() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(503)
                .insert_header("Retry-After", "70")
                .set_body_json(
                    serde_json::json!({"error": true, "code": 100_500, "message": "fault"}),
                ),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let client = test_client(&mock.uri());
    let response = client.http.get(mock.uri()).send().await.unwrap();
    let error = client
        .check_response_status(response, ErrorPreview::Standard)
        .await
        .unwrap_err();
    assert_eq!(error.exit_code(), 4);
    assert!(!error.is_transport_failure());
    assert_eq!(error.api_code(), Some(100_500));
    let detail = error.structured_detail();
    assert_eq!(detail["status"], 503);
    assert_eq!(detail["retry_after_secs"], 70);
    assert_eq!(detail["kind"], "request");
    assert_eq!(detail["transient"], true);
}

#[tokio::test]
async fn recovery_response_strict_429_decorates_outer_resource_parse_failure() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("Retry-After", "7")
                .set_body_string("limited"),
        )
        .mount(&mock)
        .await;
    let client = test_client(&mock.uri());
    let response = client.http.get(mock.uri()).send().await.unwrap();
    let error = client
        .parse_strict_bug_adjacency_response(response, "42")
        .await
        .unwrap_err();
    assert_eq!(error.error_type(), "data_integrity");
    assert_eq!(error.structured_detail()["transient"], true);
    assert_eq!(error.structured_detail()["retry_after_secs"], 7);
}

#[tokio::test]
async fn recovery_response_body_timeout_retains_kind_even_with_nontransient_status() {
    for status in [400, 404] {
        let (url, release, handle) = spawn_http_error_server(status, HttpBodyFailure::Timeout);
        let mut client = test_client(&url);
        client.http = reqwest::Client::builder()
            .read_timeout(std::time::Duration::from_millis(500))
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap();
        let result = if status == 404 {
            client.whoami().await.map(|_| ())
        } else {
            let response = client.http.get(&url).send().await.unwrap();
            client
                .check_response_status(response, ErrorPreview::Standard)
                .await
                .map(|_| ())
        };
        release.send(()).unwrap();
        handle.join().unwrap();
        let error = result.unwrap_err();
        assert_eq!(error.structured_detail()["status"], status);
        assert_eq!(error.structured_detail()["kind"], "timeout");
        assert_eq!(error.structured_detail()["transient"], true);
        assert_eq!(
            error.api_code(),
            if status == 404 { Some(32614) } else { None }
        );
    }
}

#[test]
fn safe_diagnostic_rest_trace_preserves_intentional_payload() {
    let _redaction = crate::bugzilla_auth::active_api_key_test_guard(None);
    let url = crate::http::safe_url(&reqwest::Url::parse("https://example.test/rest/bug").unwrap());
    for field in crate::bugzilla_auth::CREDENTIAL_FIELDS {
        let (capture, _trace) = crate::test_helpers::TracingCapture::install(tracing::Level::TRACE);
        let summary = format!("ordinary {field}=synthetic-fixture-value after");
        let body = serde_json::json!({"summary": summary}).to_string();
        let value = BugzillaClient::parse_body_to_value(&body, &url).unwrap();
        assert_eq!(value["summary"], summary);
        let log = capture.output();
        assert!(!log.contains("synthetic-fixture-value"), "{log}");
        assert!(log.contains("ordinary") && log.contains("after"), "{log}");
        assert!(log.contains("[REDACTED]"), "{log}");
    }
}

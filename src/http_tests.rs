#![expect(clippy::disallowed_methods, clippy::unwrap_used, clippy::panic)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;

use super::*;

// ── Timeout + retry helpers (#311) ──────────────────────────────────

#[test]
fn is_retryable_status_covers_429_and_5xx_only() {
    assert!(is_retryable_status(429));
    assert!(is_retryable_status(500));
    assert!(is_retryable_status(503));
    assert!(is_retryable_status(599));
    assert!(!is_retryable_status(200));
    assert!(!is_retryable_status(400));
    assert!(!is_retryable_status(401));
    assert!(!is_retryable_status(404));
    assert!(!is_retryable_status(418));
}

#[test]
fn should_retry_status_gates_transient_statuses_on_safety() {
    assert!(!should_retry_status(429, false));
    assert!(should_retry_status(429, true));
    // 5xx only for safe (GET/HEAD) requests; a write 500 may have been applied.
    assert!(should_retry_status(503, true));
    assert!(!should_retry_status(503, false));
    assert!(should_retry_status(500, true));
    assert!(!should_retry_status(500, false));
    // Non-transient statuses are never retried regardless of safety.
    assert!(!should_retry_status(404, true));
    assert!(!should_retry_status(200, true));
}

#[test]
fn backoff_delay_grows_exponentially_and_caps() {
    let d0 = backoff_delay(0, None);
    let d1 = backoff_delay(1, None);
    let d2 = backoff_delay(2, None);
    assert!(d1 > d0, "attempt 1 should wait longer than attempt 0");
    assert!(d2 > d1, "attempt 2 should wait longer than attempt 1");
    // Far-out attempts are capped, never unbounded.
    assert!(backoff_delay(20, None) <= std::time::Duration::from_secs(30));
}

#[test]
fn backoff_delay_honors_retry_after_when_longer() {
    // A long server Retry-After overrides the short exponential base.
    let ra = std::time::Duration::from_secs(10);
    assert_eq!(backoff_delay(0, Some(ra)), ra);
    // But a Retry-After is still capped.
    let huge = std::time::Duration::from_secs(9999);
    assert!(backoff_delay(0, Some(huge)) <= std::time::Duration::from_secs(30));
    // A tiny Retry-After never shortens the exponential base.
    let tiny = std::time::Duration::from_millis(1);
    assert!(backoff_delay(3, Some(tiny)) >= backoff_delay(3, None));
}

#[test]
fn parse_retry_after_reads_delta_seconds() {
    assert_eq!(
        parse_retry_after("5"),
        Some(std::time::Duration::from_secs(5))
    );
    assert_eq!(
        parse_retry_after("  12 "),
        Some(std::time::Duration::from_secs(12))
    );
}

#[test]
fn parse_retry_after_rejects_non_integer() {
    // HTTP-date form is unsupported (no date dep); falls back to backoff.
    assert_eq!(parse_retry_after("Wed, 21 Oct 2015 07:28:00 GMT"), None);
    assert_eq!(parse_retry_after("soon"), None);
    assert_eq!(parse_retry_after(""), None);
}

#[test]
fn resolve_timeout_secs_prefers_flag_then_env() {
    assert_eq!(resolve_timeout_secs(Some(15), Some("99")), Some(15));
    assert_eq!(resolve_timeout_secs(None, Some("99")), Some(99));
    assert_eq!(resolve_timeout_secs(None, None), None);
}

#[test]
fn resolve_timeout_secs_ignores_invalid_env() {
    assert_eq!(resolve_timeout_secs(None, Some("0")), None);
    assert_eq!(resolve_timeout_secs(None, Some("-3")), None);
    assert_eq!(resolve_timeout_secs(None, Some("abc")), None);
}

#[test]
fn utf8_prefix_backs_off_without_exceeding_max() {
    // "é" is two bytes (0xC3 0xA9). A 2-byte cap lands mid-'é', so the prefix
    // must shrink to "h" (1 byte) — a guard that grew `end` instead of
    // shrinking it would return "hé" (3 bytes), exceeding the cap.
    let s = "héllo";
    let p = utf8_prefix(s, 2);
    assert_eq!(p, "h");
    assert!(p.len() <= 2, "prefix must never exceed max_bytes");
    // A cap on an ASCII boundary returns exactly that many bytes.
    assert_eq!(utf8_prefix("abcdef", 3), "abc");
    // A cap at or beyond the length returns the whole string.
    assert_eq!(utf8_prefix(s, 100), s);
}

#[test]
fn diagnostic_redaction_preserves_utf8_and_visible_text() {
    assert_eq!(redacted_body_excerpt("héllo", 2).as_str(), "h");
    assert_eq!(
        redacted_body_excerpt("before Bugzilla_token=fixture after", 64).as_str(),
        "before Bugzilla_token=[REDACTED] after"
    );
}

// ── Bounded response-body reads (#740) ──────────────────────────────

/// Serve `body` once over wiremock and read it back under `limit`.
async fn read_served_body(
    body: &str,
    limit: u64,
) -> std::result::Result<String, super::BodyReadError> {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(body))
        .mount(&server)
        .await;
    let response = reqwest::Client::new()
        .get(server.uri())
        .send()
        .await
        .unwrap();
    read_body_within(response, "test read", limit).await
}

#[tokio::test]
async fn read_body_within_refuses_a_body_over_the_limit() {
    let error = read_served_body(&"a".repeat(17), 16).await.unwrap_err();

    let BodyReadError::TooLarge {
        operation,
        limit_bytes,
    } = error
    else {
        panic!("expected TooLarge, got {error:?}");
    };
    assert_eq!(operation, "test read");
    assert_eq!(limit_bytes, 16);
}

#[tokio::test]
async fn read_body_within_returns_a_body_at_the_limit() {
    let body = "a".repeat(16);
    assert_eq!(read_served_body(&body, 16).await.unwrap(), body);
}

#[tokio::test]
async fn read_body_within_returns_a_short_body() {
    assert_eq!(read_served_body("hi", 16).await.unwrap(), "hi");
}

#[tokio::test]
async fn read_body_within_reports_a_transport_failure() {
    // wiremock cannot express a truncated body, so serve one from a raw socket:
    // declare 32 bytes, write four, then drop the connection mid-body.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let Ok((mut stream, _addr)) = listener.accept() else {
            return;
        };
        let _ = std::io::Read::read(&mut stream, &mut [0_u8; 1024]);
        let _ = std::io::Write::write_all(
            &mut stream,
            b"HTTP/1.1 200 OK\r\nContent-Length: 32\r\n\r\noops",
        );
    });

    let response = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{port}"))
        .send()
        .await
        .unwrap();
    let error = read_body_within(response, "test read", 1024)
        .await
        .unwrap_err();
    handle.join().unwrap();

    assert!(
        matches!(error, BodyReadError::Transport(_)),
        "expected Transport, got {error:?}",
    );
}

#[tokio::test]
async fn read_body_bounded_returns_a_normal_body() {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string("{\"ok\":true}"))
        .mount(&server)
        .await;
    let response = reqwest::Client::new()
        .get(server.uri())
        .send()
        .await
        .unwrap();

    let body = read_body_bounded(response, "test read").await.unwrap();

    assert_eq!(body, "{\"ok\":true}");
}

#[test]
fn max_response_body_bytes_is_64_mib() {
    assert_eq!(MAX_RESPONSE_BODY_BYTES, 64 * 1024 * 1024);
}

#[test]
fn body_read_error_maps_too_large_to_response_too_large() {
    let error = crate::error::BzrError::from(BodyReadError::TooLarge {
        operation: "response body".to_owned(),
        limit_bytes: MAX_RESPONSE_BODY_BYTES,
    });

    assert_eq!(error.exit_code(), 16);
    assert_eq!(error.error_type(), "response_too_large");
}

/// Every unbounded `reqwest::Response` body reader. `.json(` is deliberately
/// absent: `RequestBuilder::json` shares the name and is a request body, which
/// this bound does not cover. `.bytes()` is matched only with its `.await`,
/// because `str::bytes` is common and synchronous.
const UNBOUNDED_BODY_READERS: &[&str] = &[
    ".text().await",
    ".text_with_charset(",
    ".bytes().await",
    ".bytes_stream()",
    ".json().await",
    ".json::<",
    // Only the shared bounded reader and attachment payload extractor may
    // consume chunks. The latter bounds metadata while staging payloads.
    ".chunk().await",
];

/// The one file allowed to read a response body without the helper, because it
/// *is* the helper. Matched by its path under `src/`, not by base name: a
/// future `src/client/http.rs` must not inherit the exemption.
const BOUND_IMPLEMENTATION: &str = "http.rs";

/// The bound exists at thirteen call sites with no single chokepoint to place
/// it at, so nothing but this test stops a fourteenth unbounded read appearing.
///
/// Whitespace is collapsed before matching, so a rustfmt-wrapped `.text()`
/// and `.await` on separate lines is still caught; that costs the line number,
/// so offenders are reported by file.
#[test]
fn no_unbounded_response_body_reads_outside_tests() {
    fn walk(dir: &std::path::Path, root: &std::path::Path, offenders: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, offenders);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.extension() != Some(std::ffi::OsStr::new("rs"))
                || name.ends_with("_tests.rs")
                || path == root.join(BOUND_IMPLEMENTATION)
            {
                continue;
            }
            let source: String = std::fs::read_to_string(&path)
                .unwrap()
                .split_whitespace()
                .collect();
            for reader in UNBOUNDED_BODY_READERS {
                // ADR 0071: this exact reader incrementally decodes payloads to
                // disk and enforces the shared bound on the retained envelope.
                // Other whole-body readers remain forbidden even in this file.
                if *reader == ".chunk().await"
                    && path == root.join("client/attachment_stream/mod.rs")
                {
                    continue;
                }
                if source.contains(reader) {
                    offenders.push(format!("{} ({reader})", path.display()));
                }
            }
        }
    }

    let mut offenders = Vec::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    walk(&root, &root, &mut offenders);

    assert!(
        offenders.is_empty(),
        "response bodies must be read through crate::http::read_body_bounded, \
         or the attachment-only bounded extractor; these read unbounded: {offenders:?}",
    );
}

#[tokio::test]
async fn retry_transport_keeps_direct_connect_failures_separate_from_statuses() {
    // Reserve a local port without listening: no server can receive a request,
    // and another test cannot take the port before the connect attempt.
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .build()
        .unwrap();
    let error = client
        .post(format!("http://{}/", socket.local_addr().unwrap()))
        .send()
        .await
        .unwrap_err();
    assert!(error.is_connect());
    assert!(should_retry_transport(&error, false));
    assert!(should_retry_transport(&error, true));

    let error = client.get("not an absolute URL").send().await.unwrap_err();
    assert!(error.is_builder());
    assert!(!should_retry_transport(&error, false));
    assert!(!should_retry_transport(&error, true));
}

#[tokio::test]
async fn retry_transport_distinguishes_safe_and_unsafe_read_timeouts() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .read_timeout(std::time::Duration::from_millis(250))
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap();
    // The listening socket completes TCP establishment but sends no HTTP reply.
    // Accept afterward without blocking to confirm this reached the listener.
    let error = client
        .post(format!("http://{}/", listener.local_addr().unwrap()))
        .send()
        .await
        .unwrap_err();
    let (_connection, _peer) = listener.accept().unwrap();
    assert!(error.is_timeout());
    assert!(!error.is_connect());
    assert!(should_retry_transport(&error, true));
    assert!(!should_retry_transport(&error, false));
}

// ── Shared refusal policy (#1052) ───────────────────────────────────

fn spawn_truncated_http_error_server() -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let Ok((mut stream, _addr)) = listener.accept() else {
            return;
        };
        let _ = stream.read(&mut [0_u8; 1024]);
        let _ = stream
            .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 32\r\n\r\noops");
    });

    (format!("http://127.0.0.1:{port}"), handle)
}

#[test]
fn is_error_status_matches_4xx_and_5xx() {
    use reqwest::StatusCode;
    for (status, expected) in [
        (StatusCode::OK, false),
        (StatusCode::NO_CONTENT, false),
        (StatusCode::FOUND, false),
        (StatusCode::BAD_REQUEST, true),
        (StatusCode::NOT_FOUND, true),
        (StatusCode::INTERNAL_SERVER_ERROR, true),
        (StatusCode::SERVICE_UNAVAILABLE, true),
    ] {
        assert_eq!(is_error_status(status), expected, "{status}");
    }
}

#[test]
fn safe_url_strips_query_params() {
    let url = reqwest::Url::parse(&format!(
        "https://user:pass@bugzilla.example.com/rest/bug/1?{}=secret",
        crate::bugzilla_auth::AUTH_QUERY_PARAM
    ))
    .unwrap();
    let safe = safe_url(&url).to_string();
    assert!(
        !safe.contains("secret"),
        "API key should be stripped: {safe}"
    );
    assert!(
        !safe.contains("pass"),
        "userinfo should be stripped: {safe}"
    );
    assert!(
        safe.contains("/rest/bug/1"),
        "path should be preserved: {safe}"
    );
}

#[test]
fn safe_url_preserves_path() {
    let url = reqwest::Url::parse("https://bugzilla.example.com/rest/bug/42").unwrap();
    assert_eq!(
        safe_url(&url).as_str(),
        "https://bugzilla.example.com/rest/bug/42"
    );
}

/// The sole producer of the `status` key that `schemas/error.json` publishes
/// for `response_too_large`.
#[test]
fn refused_body_too_large_reports_response_too_large_with_the_status() {
    let error = refused_body_read_error(
        reqwest::StatusCode::SERVICE_UNAVAILABLE,
        BodyReadError::TooLarge {
            operation: "error response".to_owned(),
            limit_bytes: 67_108_864,
        },
    );

    assert_eq!(error.exit_code(), 16);
    assert_eq!(error.error_type(), "response_too_large");
    let detail = error.structured_detail();
    assert_eq!(detail["status"], 503);
    assert_eq!(detail["operation"], "error response");
    assert_eq!(detail["limit_bytes"], 67_108_864_u64);
}

/// A transport failure keeps the shape it had before the bound existed: the
/// status, and the read error as the body preview.
#[tokio::test]
async fn refused_body_transport_failure_still_reports_http_status() {
    let (url, handle) = spawn_truncated_http_error_server();
    let mut response = reqwest::Client::new().get(url).send().await.unwrap();
    // The declared body outruns what the server wrote, so the error surfaces on
    // a later chunk, not the first.
    let transport = loop {
        match response.chunk().await {
            Ok(Some(_)) => {}
            Ok(None) => panic!("server closed cleanly; expected a truncated body"),
            Err(error) => break error,
        }
    };
    handle.join().unwrap();

    let error = refused_body_read_error(
        reqwest::StatusCode::BAD_GATEWAY,
        BodyReadError::Transport(transport),
    );

    let crate::error::BzrError::HttpStatus { status, body } = error.underlying() else {
        panic!("expected HttpStatus, got {error:?}");
    };
    assert_eq!(*status, 502);
    assert!(
        body.contains("failed to read response body"),
        "preview must carry the read error: {body}",
    );
}

// ── Shared retry engine (#1052) ─────────────────────────────────────

async fn count_attempts(
    builder: reqwest::RequestBuilder,
    safe: bool,
    retry_max: u32,
) -> (u32, crate::error::Result<reqwest::Response>) {
    let mut attempts = 0;
    let result = send_with_retry_budget(
        builder,
        safe,
        retry_max,
        async |request| {
            attempts += 1;
            Ok(request.send().await?)
        },
        crate::tls::TlsErrorPolicy::Ordinary,
    )
    .await;
    (attempts, result)
}

async fn always_503() -> wiremock::MockServer {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::any())
        .respond_with(wiremock::ResponseTemplate::new(503).insert_header("Retry-After", "0"))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn retry_budget_zero_sends_once() {
    let server = always_503().await;
    let builder = reqwest::Client::new().get(server.uri());
    let (attempts, result) = count_attempts(builder, true, 0).await;
    assert_eq!(attempts, 1);
    assert_eq!(result.unwrap().status(), 503);
}

#[tokio::test]
async fn retry_budget_retries_safe_503_up_to_the_budget() {
    let server = always_503().await;
    let builder = reqwest::Client::new().get(server.uri());
    let (attempts, result) = count_attempts(builder, true, 2).await;
    assert_eq!(attempts, 3);
    assert_eq!(result.unwrap().status(), 503);
}

#[tokio::test]
async fn retry_budget_never_retries_unsafe_503() {
    let server = always_503().await;
    let builder = reqwest::Client::new().post(server.uri()).body("x");
    let (attempts, result) = count_attempts(builder, false, 2).await;
    assert_eq!(attempts, 1);
    assert_eq!(result.unwrap().status(), 503);
}

#[tokio::test]
async fn retry_budget_retries_connect_errors_for_unsafe_methods() {
    // Reserve a local port without listening so every connect fails.
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .build()
        .unwrap();
    let builder = client
        .post(format!(
            "http://{}/xmlrpc.cgi",
            socket.local_addr().unwrap()
        ))
        .body("x");
    let (attempts, result) = count_attempts(builder, false, 1).await;
    assert_eq!(attempts, 2);
    assert!(
        matches!(result.as_ref().map_err(crate::error::BzrError::underlying), Err(crate::error::BzrError::Http(ref e)) if e.is_connect())
    );
}

/// The builder's URL buffer address — kept by a move, fresh in a `try_clone` — and the
/// builder reassembled unchanged.
fn url_address(builder: reqwest::RequestBuilder) -> (*const u8, reqwest::RequestBuilder) {
    let (client, request) = builder.build_split();
    let request = request.unwrap();
    let address = request.url().as_str().as_ptr();
    (
        address,
        reqwest::RequestBuilder::from_parts(client, request),
    )
}

/// For each attempt, whether it sent the caller's builder rather than a copy.
async fn attempts_sending_the_original(
    builder: reqwest::RequestBuilder,
    safe: bool,
    retry_max: u32,
) -> Vec<bool> {
    let (original, builder) = url_address(builder);
    let mut sent_original = Vec::new();
    let _ = send_with_retry_budget(
        builder,
        safe,
        retry_max,
        async |request| {
            let (address, request) = url_address(request);
            sent_original.push(std::ptr::eq(address, original));
            Ok(request.send().await?)
        },
        crate::tls::TlsErrorPolicy::Ordinary,
    )
    .await;
    sent_original
}

#[tokio::test]
async fn retry_budget_zero_sends_the_callers_builder_not_a_copy() {
    let server = always_503().await;
    for (verb, safe) in [(reqwest::Method::GET, true), (reqwest::Method::POST, false)] {
        let builder = reqwest::Client::new().request(verb, server.uri());
        assert_eq!(
            attempts_sending_the_original(builder, safe, 0).await,
            [true]
        );
    }
}

#[tokio::test]
async fn retry_budget_copies_only_attempts_that_may_be_replayed() {
    let server = always_503().await;
    let get = reqwest::Client::new().get(server.uri());
    assert_eq!(
        attempts_sending_the_original(get, true, 2).await,
        [false, false, true]
    );
    // A 503 never replays a write, but a connect error could, so its first attempt copies.
    let post = reqwest::Client::new().post(server.uri());
    assert_eq!(attempts_sending_the_original(post, false, 2).await, [false]);
}

#[tokio::test]
async fn retry_budget_sends_an_uncloneable_request_once() {
    let server = always_503().await;
    let body = reqwest::Body::wrap(reqwest::Body::from("fixture"));
    let builder = reqwest::Client::new().get(server.uri()).body(body);
    assert!(builder.try_clone().is_none());
    let (attempts, result) = count_attempts(builder, true, 2).await;
    assert_eq!(attempts, 1);
    assert_eq!(result.unwrap().status(), 503);
}

#[tokio::test]
async fn recovery_retry_after_reports_only_supported_uncapped_numeric_guidance() {
    let mock = wiremock::MockServer::start().await;
    let cases = [
        (429, Some("0"), Some(0)),
        (503, Some("70"), Some(70)),
        (503, Some("18446744073709551615"), Some(u64::MAX)),
        (500, Some("7"), None),
        (200, Some("7"), None),
        (503, Some("Wed, 21 Oct 2015 07:28:00 GMT"), None),
        (503, Some("bad"), None),
        (503, Some("18446744073709551616"), None),
        (503, None, None),
    ];
    for (index, (status, value, expected)) in cases.into_iter().enumerate() {
        let endpoint = format!("/case/{index}");
        let mut response = wiremock::ResponseTemplate::new(status);
        if let Some(value) = value {
            response = response.insert_header("Retry-After", value);
        }
        wiremock::Mock::given(wiremock::matchers::path(endpoint.clone()))
            .respond_with(response)
            .expect(1)
            .mount(&mock)
            .await;
        let response = reqwest::get(format!("{}{endpoint}", mock.uri()))
            .await
            .unwrap();
        assert_eq!(retry_after_secs(&response), expected, "{status} {value:?}");
    }
    wiremock::Mock::given(wiremock::matchers::path("/non-text"))
        .respond_with(wiremock::ResponseTemplate::new(503).insert_header(
            "Retry-After",
            reqwest::header::HeaderValue::from_bytes(&[0xff]).unwrap(),
        ))
        .mount(&mock)
        .await;
    let response = reqwest::get(format!("{}/non-text", mock.uri()))
        .await
        .unwrap();
    assert_eq!(retry_after_secs(&response), None);
}

#[tokio::test]
async fn no_input_tls_url_keywords_do_not_disable_connect_retries() {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let client = reqwest::Client::builder()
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
        let url = format!("http://{}{path}", socket.local_addr().unwrap());
        let mut attempts = 0;
        let error = send_with_retry_budget(
            client.get(&url),
            true,
            1,
            async |request| {
                attempts += 1;
                Ok(request.send().await?)
            },
            crate::tls::TlsErrorPolicy::Terminal,
        )
        .await
        .unwrap_err();
        assert_eq!(attempts, 2, "{path}");
        let crate::error::BzrError::Http(error) = error else {
            panic!("HTTP category lost");
        };
        assert_eq!(error.url().unwrap().as_str(), url);
    }
}

#[test]
fn safe_diagnostic_text_has_safe_display_and_debug() {
    let _guard = crate::bugzilla_auth::active_api_key_test_guard(None);
    for field in crate::bugzilla_auth::CREDENTIAL_FIELDS {
        let input = format!("ordinary\n{field}=synthetic-fixture-value after");
        let expected = format!("ordinary\n{field}=[REDACTED] after");
        let safe = diagnostic_text(&input);
        assert_eq!(safe.to_string(), expected);
        assert_eq!(safe.as_str(), expected);
        assert_eq!(format!("{safe:?}"), format!("{expected:?}"));
    }
    let ordinary = "ordinary\n\"quoted\"\ttext";
    let safe = diagnostic_text(ordinary);
    assert_eq!(safe.as_str(), ordinary);
    assert_eq!(format!("{safe:?}"), format!("{ordinary:?}"));
}

#[test]
fn safe_diagnostic_text_keeps_redaction_after_context_ends() {
    let safe = {
        let _guard =
            crate::bugzilla_auth::active_api_key_test_guard(Some("synthetic-active-value"));
        diagnostic_text("ordinary synthetic-active-value after")
    };
    assert_eq!(safe.to_string(), "ordinary [REDACTED] after");
}

#[test]
fn safe_diagnostic_url_preserves_origin_path_and_static_labels() {
    let url = reqwest::Url::parse(
        "https://synthetic:fixture@example.test/rest/bug?password=fixture#fragment",
    )
    .unwrap();
    let safe = safe_url(&url);
    assert_eq!(safe.as_str(), "https://example.test/rest/bug");
    assert_eq!(format!("{safe:?}"), "\"https://example.test/rest/bug\"");
    let label = SafeDiagnosticUrl::label("private operation");
    assert_eq!(label.to_string(), "private operation");
}

#[test]
fn safe_diagnostic_previews_preserve_raw_storage_and_single_line_format() {
    let _guard = crate::bugzilla_auth::active_api_key_test_guard(None);
    let body = "ordinary\npassword=synthetic-value\tafter";
    assert_eq!(bounded_response_preview(body), body);
    assert_eq!(
        single_line_body_preview(body).to_string(),
        "ordinary password=[REDACTED] after"
    );
    assert_eq!(redacted_body_excerpt("héllo", 2).as_str(), "h");
    assert_eq!(redacted_body_excerpt(body, 0).as_str(), "");
}

#[tokio::test]
async fn safe_diagnostic_retry_reason_preserves_rendered_prefix() {
    let (capture, _trace) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    let _redaction = crate::bugzilla_auth::active_api_key_test_guard(Some("request failed"));
    let error = reqwest::Client::new().get("not a URL").build().unwrap_err();
    let reason = crate::error::BzrError::Http(error).to_string();
    sleep_before_retry(0, None, &reason).await;
    let log = capture.output();
    assert!(log.contains("reason=\"HTTP request failed:"), "{log}");
}

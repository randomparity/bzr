# Shared HTTP transport policy (#1052) — implementation plan

Goal: move the protocol-neutral transport policy (retry loop, refusal predicate, refused-body
read, log URL redaction) into `src/http.rs`; REST and XML-RPC share the refusal predicate,
refused-body read and log redaction, REST uses the relocated retry loop, and XML-RPC stays
single-attempt. No user-visible behavior changes.

Architecture: `src/http.rs` gains four `pub(crate)` items (spec "Interfaces"). REST
(`src/client/transport.rs`, `src/client/response.rs`) and XML-RPC
(`src/xmlrpc/protocol/client.rs`) call them; protocol-specific auth, alternate-auth, labels and
error classification stay where they are. XML-RPC keeps its direct single `send()`.

Tech stack: Rust 1.89 (MSRV, `rust-toolchain.toml`), tokio current-thread, reqwest 0.12.28
(`json`, `rustls-tls-native-roots`, no `stream`), wiremock for HTTP tests.

Spec: `docs/workflow/specs/2026-12-07-shared-transport-policy-1052-design.md`.
ADR: `docs/adr/0147-shared-http-transport-policy.md`.

Expected implementation size: 250–450 changed lines (L) — four tasks: ~60 lines of moved loop
code, ~40 lines of new refusal/read helpers, ~70 lines of call-site migration, ~220 lines of
tests (including ~90 moved).

## Global Constraints

- MSRV 1.89.0; async closures (`AsyncFnMut`) are stable there and already used
  (`src/client/mod.rs` `dispatch_xmlrpc_first` takes `AsyncFnOnce`).
- No new dependency, no CLI/output/schema/exit-code change, no thread spawning
  (`make check-no-spawn`).
- Unit tests live in sibling `*_tests.rs` files (`make check-test-layout`); no inline
  `mod tests {}`.
- Clippy pedantic with `-D warnings`; `unwrap_used` denied outside tests.
- Every `make test*` runs with `< /dev/null`. Never bare `cargo test`.
- XML-RPC stays single-attempt (#1027). REST retry semantics stay exactly as ADR 0057 / ADR
  0139 / #1016 define them.

## File map

| File | Change | Owns after |
| --- | --- | --- |
| `src/http.rs` | add `send_with_retry_budget`, `is_error_status`, `read_refused_body`, private `refused_body_read_error`, `safe_url`, private `is_transient`, `sleep_before_retry` | protocol-neutral transport policy |
| `src/http_tests.rs` | add engine and `is_error_status` tests; receive 4 moved tests (2 refused-body, 2 safe_url) | — |
| `src/client/transport.rs` | `send_with_retries` delegates to the engine; drop `is_transient`, `sleep_before_retry`, `safe_url`; `send_raw` uses `read_refused_body` | REST auth, alternate-auth, labels |
| `src/client/transport_tests.rs` | remove the 2 moved `safe_url` tests | — |
| `src/client/response.rs` | `check_response_status` uses `is_error_status` + `read_refused_body`; drop `error_from_body_read_failure`; `safe_url` callers migrate | REST JSON classification |
| `src/client/response_tests.rs` | remove the 2 moved refused-body tests | — |
| `src/client/resources/attachment.rs`, `src/client/auth/mod.rs` | `Self::safe_url`/`BugzillaClient::safe_url` → `crate::http::safe_url` | — |
| `src/xmlrpc/protocol/client.rs` | `send_call` uses `is_error_status`, `read_refused_body`, `safe_url`; keeps its direct single `send()` | XML-RPC body credential + `HttpStatus` classification |
| `src/xmlrpc/protocol/client_tests.rs` | add single-attempt and log-redaction tests | — |

## Task 1 — Pin XML-RPC single-attempt behavior

Files: `src/xmlrpc/protocol/client_tests.rs` (test only).

Interfaces: consumes `XmlRpcClient::new(reqwest::Client, &str, Option<&str>)`,
`XmlRpcClient::call` / `call_strict(&self, &str, BTreeMap<String, Value>)`
(`src/xmlrpc/protocol/client.rs:16-46`), and
`crate::test_helpers::TracingCapture::install(tracing::Level) -> (TracingCapture, DefaultGuard)`
with `TracingCapture::output(&self) -> String` (`src/test_helpers.rs`). Provides nothing.

Verification:
- Contract: an XML-RPC call makes one send attempt on a connect error — the only path where a
  retry budget could change an unsafe POST. Mode: focused-test. Test
  `xmlrpc_connect_failure_is_single_attempt`. Expected red: none on base (characterization);
  bite check in Task 4 step 6. Green:
  `make test-one T=xmlrpc_connect_failure_is_single_attempt < /dev/null` → `1 passed`.

Steps:
1. Append to `src/xmlrpc/protocol/client_tests.rs` (it already imports `BTreeMap`,
   `XmlRpcClient`, `BzrError`):

```rust
// ── Single attempt (#1052, #1027) ───────────────────────────────────

/// A connect error is the one failure the shared retry policy retries for a
/// POST, so it is where a budget leaking into XML-RPC would show.
#[tokio::test]
async fn xmlrpc_connect_failure_is_single_attempt() {
    // Reserve a local port without listening so every connect is refused.
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let client = XmlRpcClient::new(http, &base, Some("test-key"));

    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    for strict in [false, true] {
        let result = if strict {
            client.call_strict("Bug.get", BTreeMap::new()).await
        } else {
            client.call("Bug.get", BTreeMap::new()).await
        };
        assert!(
            matches!(result, Err(BzrError::Http(ref e)) if e.is_connect()),
            "strict={strict}: expected a connect error, got {result:?}"
        );
    }
    let log = capture.output();
    assert!(!log.contains("retrying after backoff"), "XML-RPC retried: {log}");
}
```

2. Run `make test-one T=xmlrpc_connect_failure_is_single_attempt < /dev/null`; expect pass.
3. Commit: `test(xmlrpc): pin single-attempt XML-RPC calls on connect failure`.

## Task 2 — Shared refusal predicate, refused-body read and safe_url

Files: `src/http.rs`, `src/http_tests.rs`, `src/client/response.rs`,
`src/client/response_tests.rs`, `src/client/transport.rs`, `src/client/transport_tests.rs`,
`src/client/resources/attachment.rs`, `src/client/auth/mod.rs`.

Interfaces provided (Task 4 relies on these exact names):

```rust
pub(crate) fn is_error_status(status: reqwest::StatusCode) -> bool
pub(crate) async fn read_refused_body(response: reqwest::Response, operation: &str)
    -> crate::error::Result<String>
pub(crate) fn safe_url(url: &reqwest::Url) -> String
```

Verification:
- Contract: `is_error_status` is true exactly for 4xx/5xx. Mode: focused-test. Test
  `is_error_status_matches_4xx_and_5xx` in `src/http_tests.rs`. Red: compile error
  (`is_error_status` undefined). Green: `make test-one T=is_error_status_matches < /dev/null`.
- Contract: refused-body mapping (TooLarge → `ResponseTooLarge{status}`, Transport →
  `HttpStatus` with read-error preview). Mode: focused-test. Tests
  `refused_body_too_large_reports_response_too_large_with_the_status` and
  `refused_body_transport_failure_still_reports_http_status` (moved from
  `response_tests.rs`, assertions unchanged). Red: compile error (`refused_body_read_error`
  undefined). Green: `make test-one T=refused_body_ < /dev/null` → 2 passed.
- Contract: `safe_url` keeps origin and path, drops query and userinfo. Mode: focused-test. Tests
  `safe_url_strips_query_params` and `safe_url_preserves_path` (moved from
  `src/client/transport_tests.rs:24-46`, retargeted; the first gains a userinfo assertion).
  Red: compile error. Green: `make test-one T=safe_url_ < /dev/null` → 2 passed.

Steps:
1. Add tests to `src/http_tests.rs`. Copy `spawn_truncated_http_error_server` from
   `src/client/response_tests.rs:25-37` into `http_tests.rs` unchanged (the moved test needs it;
   `response_tests.rs` keeps its own copy because line 610 still uses it).

```rust
// ── Shared refusal policy (#1052) ───────────────────────────────────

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
    let safe = safe_url(&url);
    assert!(!safe.contains("secret"), "API key should be stripped: {safe}");
    assert!(!safe.contains("pass"), "userinfo should be stripped: {safe}");
    assert!(safe.contains("/rest/bug/1"), "path should be preserved: {safe}");
}

#[test]
fn safe_url_preserves_path() {
    let url = reqwest::Url::parse("https://bugzilla.example.com/rest/bug/42").unwrap();
    assert_eq!(safe_url(&url), "https://bugzilla.example.com/rest/bug/42");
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

    let crate::error::BzrError::HttpStatus { status, body } = error else {
        panic!("expected HttpStatus, got {error:?}");
    };
    assert_eq!(status, 502);
    assert!(body.contains("failed to read response body"), "{body}");
}
```

2. Run `make test-one T=is_error_status_matches < /dev/null`; expect a compile failure naming
   `is_error_status`.
3. Add to `src/http.rs` (after `read_body_within`):

```rust
/// Whether a status is a refusal every caller classifies rather than parses:
/// 4xx or 5xx. Strict callers additionally refuse any other non-2xx status.
pub(crate) fn is_error_status(status: reqwest::StatusCode) -> bool {
    status.is_client_error() || status.is_server_error()
}

/// Read a refused response's body under [`MAX_RESPONSE_BODY_BYTES`].
///
/// `operation` names the read in a `ResponseTooLarge` message, so each
/// protocol keeps its own wording.
pub(crate) async fn read_refused_body(
    response: reqwest::Response,
    operation: &str,
) -> crate::error::Result<String> {
    let status = response.status();
    read_body_bounded(response, operation)
        .await
        .map_err(|error| refused_body_read_error(status, error))
}

/// Classify a failed body read on a response that already carried a refusal
/// status. An over-limit body outranks the status, which rides along on the
/// variant; an unreadable body keeps the status and shows the read error as
/// the body preview.
fn refused_body_read_error(
    status: reqwest::StatusCode,
    error: BodyReadError,
) -> crate::error::BzrError {
    match error {
        BodyReadError::TooLarge {
            operation,
            limit_bytes,
        } => crate::error::BzrError::ResponseTooLarge {
            operation,
            limit_bytes,
            status: Some(status.as_u16()),
        },
        BodyReadError::Transport(e) => {
            let body = format!("<failed to read response body: {e}>");
            crate::error::BzrError::HttpStatus {
                status: status.as_u16(),
                body: diagnostic_body_preview(&body),
            }
        }
    }
}

/// Origin and path only: never userinfo, query (which may carry
/// `Bugzilla_api_key`) or fragment. The REST and XML-RPC send paths log URLs
/// through this.
pub(crate) fn safe_url(url: &reqwest::Url) -> String {
    format!("{}{}", url.origin().ascii_serialization(), url.path())
}
```

4. In `src/client/response.rs` replace `check_response_status` and delete
   `error_from_body_read_failure` (lines 474-519 at base) with:

```rust
    pub(super) async fn check_response_status(
        &self,
        response: reqwest::Response,
    ) -> Result<reqwest::Response> {
        let status = response.status();
        if crate::http::is_error_status(status) {
            let body = crate::http::read_refused_body(response, "error response").await?;
            return Err(Self::error_from_status_body(status, &body));
        }
        Ok(response)
    }
```

   and replace both `Self::safe_url(` with `crate::http::safe_url(` (lines 302, 337).
5. In `src/client/transport.rs` `send_raw`, replace

```rust
        let body = crate::http::read_body_bounded(resp, "error response")
            .await
            .map_err(|err| Self::error_from_body_read_failure(status, err))?;
```

   with `let body = crate::http::read_refused_body(resp, "error response").await?;`. Delete
   `pub(super) fn safe_url` and change its two in-file callers (`send_strict_once`'s debug log
   and `diagnostic_url`) to `crate::http::safe_url(`.
6. `src/client/resources/attachment.rs:252`: `Self::safe_url(` → `crate::http::safe_url(`.
   `src/client/auth/mod.rs:281`: `super::BugzillaClient::safe_url(url)` →
   `crate::http::safe_url(url)`.
7. Delete the moved tests: from `src/client/response_tests.rs` the
   `// ── Bounded body reads on an error status (#740)` block (both functions); from
   `src/client/transport_tests.rs` `safe_url_strips_query_params` and `safe_url_preserves_path`.
8. `rg -n "error_from_body_read_failure|BugzillaClient::safe_url|Self::safe_url" src` → no
   output.
9. `make test-one T=refused_body_ < /dev/null`, `make test-one T=safe_url_ < /dev/null`,
   `make test-one T=is_error_status < /dev/null` → pass; `make test-fast < /dev/null` → pass;
   `make lint` → clean.
10. Commit: `refactor(client): share refusal reads and log URL redaction in http`.

## Task 3 — Shared retry engine

Files: `src/http.rs`, `src/http_tests.rs`, `src/client/transport.rs`.

Interfaces provided:

```rust
pub(crate) async fn send_with_retry_budget<F>(
    builder: reqwest::RequestBuilder,
    method: Option<&reqwest::Method>,
    retry_max: u32,
    attempt: F,
) -> crate::error::Result<reqwest::Response>
where
    F: AsyncFnMut(reqwest::RequestBuilder) -> crate::error::Result<reqwest::Response>;
```

Verification:
- Contract: budget/safety semantics of the loop. Mode: focused-test. Tests in
  `src/http_tests.rs`: `retry_budget_zero_sends_once`, `retry_budget_retries_safe_503_up_to_the_budget`,
  `retry_budget_never_retries_unsafe_503`, `retry_budget_retries_connect_errors_for_unsafe_methods`.
  Red: compile error (`send_with_retry_budget` undefined). Green:
  `make test-one T=retry_budget_ < /dev/null` → 4 passed.
- Contract: REST retry behavior unchanged. Mode: focused-test. Existing
  `src/client/transport_tests.rs` suite. Green: `make test-one T=transport_tests < /dev/null`.

Steps:
1. Add to `src/http_tests.rs`:

```rust
// ── Shared retry engine (#1052) ─────────────────────────────────────

async fn count_attempts(
    builder: reqwest::RequestBuilder,
    method: Option<&reqwest::Method>,
    retry_max: u32,
) -> (u32, crate::error::Result<reqwest::Response>) {
    let mut attempts = 0;
    let result = send_with_retry_budget(builder, method, retry_max, async |request| {
        attempts += 1;
        Ok(request.send().await?)
    })
    .await;
    (attempts, result)
}

async fn always_503() -> wiremock::MockServer {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::any())
        .respond_with(
            wiremock::ResponseTemplate::new(503).insert_header("Retry-After", "0"),
        )
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn retry_budget_zero_sends_once() {
    let server = always_503().await;
    let builder = reqwest::Client::new().get(server.uri());
    let (attempts, result) = count_attempts(builder, Some(&reqwest::Method::GET), 0).await;
    assert_eq!(attempts, 1);
    assert_eq!(result.unwrap().status(), 503);
}

#[tokio::test]
async fn retry_budget_retries_safe_503_up_to_the_budget() {
    let server = always_503().await;
    let builder = reqwest::Client::new().get(server.uri());
    let (attempts, result) = count_attempts(builder, Some(&reqwest::Method::GET), 2).await;
    assert_eq!(attempts, 3);
    assert_eq!(result.unwrap().status(), 503);
}

#[tokio::test]
async fn retry_budget_never_retries_unsafe_503() {
    let server = always_503().await;
    for method in [Some(reqwest::Method::POST), Some(reqwest::Method::PUT), None] {
        let builder = reqwest::Client::new().post(server.uri()).body("x");
        let (attempts, result) = count_attempts(builder, method.as_ref(), 2).await;
        assert_eq!(attempts, 1, "{method:?}");
        assert_eq!(result.unwrap().status(), 503);
    }
}

#[tokio::test]
async fn retry_budget_retries_connect_errors_for_unsafe_methods() {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let builder = client
        .post(format!("http://{}/xmlrpc.cgi", socket.local_addr().unwrap()))
        .body("x");
    let (attempts, result) = count_attempts(builder, Some(&reqwest::Method::POST), 1).await;
    assert_eq!(attempts, 2);
    assert!(matches!(result, Err(crate::error::BzrError::Http(ref e)) if e.is_connect()));
}
```

   The connect-error retry sleeps `backoff_delay(0, None)` = 500 ms once; acceptable.
2. Run `make test-one T=retry_budget_ < /dev/null`; expect a compile failure.
3. Add to `src/http.rs` (after `backoff_delay`):

```rust
/// Run `attempt` under the transient-retry policy and return the last
/// response without checking its status.
///
/// A response is retried for 429/5xx only when `method` is safe (#1016); a
/// transport error is retried per [`should_retry_transport`]. An unknown
/// method is unsafe. A builder whose body cannot be cloned gets one attempt.
/// `retry_max` counts retries, so `0` means exactly one attempt.
pub(crate) async fn send_with_retry_budget<F>(
    builder: reqwest::RequestBuilder,
    method: Option<&reqwest::Method>,
    retry_max: u32,
    mut attempt: F,
) -> crate::error::Result<reqwest::Response>
where
    F: AsyncFnMut(reqwest::RequestBuilder) -> crate::error::Result<reqwest::Response>,
{
    let safe = method.is_some_and(reqwest::Method::is_safe);
    let mut retries: u32 = 0;
    loop {
        let Some(this) = builder.try_clone() else {
            return attempt(builder).await;
        };
        match attempt(this).await {
            Ok(resp)
                if retries < retry_max && should_retry_status(resp.status().as_u16(), safe) =>
            {
                let status = resp.status().as_u16();
                let retry_after = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_retry_after);
                sleep_before_retry(retries, retry_after, &format!("HTTP {status}")).await;
            }
            Err(e) if retries < retry_max && is_transient(&e, safe) => {
                sleep_before_retry(retries, None, &e.to_string()).await;
            }
            result => return result,
        }
        retries += 1;
    }
}

fn is_transient(err: &crate::error::BzrError, safe: bool) -> bool {
    matches!(err, crate::error::BzrError::Http(e) if should_retry_transport(e, safe))
}

async fn sleep_before_retry(attempt: u32, retry_after: Option<Duration>, reason: &str) {
    let delay = backoff_delay(attempt, retry_after);
    tracing::warn!(
        attempt = attempt + 1,
        delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
        reason,
        "transient failure; retrying after backoff"
    );
    tokio::time::sleep(delay).await;
}
```

4. In `src/client/transport.rs` replace `send_with_retries`, `is_transient` and
   `sleep_before_retry` with:

```rust
    async fn send_with_retries(
        &self,
        builder: RequestBuilder,
        label: Option<&'static str>,
        mut alternate_key: Option<&str>,
    ) -> Result<reqwest::Response> {
        // A write must not be replayed after 429, 5xx or a read timeout: the server
        // may have already applied it, so a retry would duplicate the effect.
        // `send_with_retry_budget` gates on `is_safe()`, not `is_idempotent()`,
        // because bzr's PUT `Bug.update` is not effect-idempotent — `--work-time`
        // is additive and `--comment` posts atomically. An undeterminable method
        // is treated as unsafe.
        let method = builder
            .try_clone()
            .and_then(|clone| clone.build().ok())
            .map(|request| request.method().clone());
        if !matches!(method, Some(Method::GET | Method::HEAD)) {
            alternate_key = None;
        }
        let response = crate::http::send_with_retry_budget(
            builder,
            method.as_ref(),
            self.retry_max,
            async |request| self.send_raw(request, label, &mut alternate_key).await,
        )
        .await?;
        self.check_response_status(response).await
    }
```

5. `make test-one T=retry_budget_ < /dev/null` → 4 passed; `make test-fast < /dev/null` → pass;
   `make lint` → clean.
6. Commit: `refactor(client): move the transient-retry loop into the http module`.

## Task 4 — XML-RPC uses the shared refusal policy and log redaction

Files: `src/xmlrpc/protocol/client.rs`, `src/xmlrpc/protocol/client_tests.rs`.

Interfaces consumed: `crate::http::{is_error_status, read_refused_body, safe_url}` from Task 2.
Provides nothing new. XML-RPC keeps its direct single `send()` and does not call
`send_with_retry_budget` (ADR 0147).

Verification:
- Contract: XML-RPC debug log carries no userinfo. Mode: focused-test. Test
  `xmlrpc_debug_log_omits_base_url_userinfo`. Red on base: the captured log contains `secret`.
  Green: `make test-one T=xmlrpc_debug_log_omits < /dev/null`.
- Contract: XML-RPC refusal classification, strict non-success, oversized refusal, body-read
  failure unchanged. Mode: focused-test. Existing tests `http_error_maps_to_xmlrpc_error`,
  `strict_xmlrpc_non_success_never_parses_valid_looking_body`,
  `an_over_limit_error_body_is_refused_not_reclassified`,
  `http_error_body_read_failure_preserves_context`. Green:
  `make test-one T=xmlrpc::protocol < /dev/null`.
- Contract: single attempt. Mode: focused-test. Task 1's test plus the bite check in step 6.

Steps:
1. Add to `src/xmlrpc/protocol/client_tests.rs`:

```rust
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
    assert!(log.contains("/xmlrpc.cgi"), "response URL must be logged: {log}");
    assert!(!log.contains("secret"), "userinfo leaked into the log: {log}");
}
```

2. `make test-one T=xmlrpc_debug_log_omits < /dev/null` → fails (`userinfo leaked`), because
   the base pre-send log prints `url = %self.base_url`.
3. Replace `send_call` in `src/xmlrpc/protocol/client.rs` with:

```rust
    pub(crate) async fn send_call(
        &self,
        method: &str,
        mut params: BTreeMap<String, Value>,
        require_success: bool,
    ) -> Result<reqwest::Response> {
        if let Some(api_key) = self.api_key.as_deref() {
            params.insert(AUTH_QUERY_PARAM.into(), Value::from(api_key));
        }

        let body = build_request(method, params);
        let url = format!("{}/xmlrpc.cgi", self.base_url);
        tracing::debug!(method, "XML-RPC call");

        // One attempt: XML-RPC retries are #1027's decision (ADR 0147).
        let resp = self
            .http
            .post(&url)
            .header("Content-Type", "text/xml")
            .body(body)
            .send()
            .await?;
        tracing::debug!(
            url = crate::http::safe_url(resp.url()),
            status = %resp.status(),
            "XML-RPC response"
        );

        let status = resp.status();
        if crate::http::is_error_status(status) || (require_success && !status.is_success()) {
            // An over-limit refusal stays `ResponseTooLarge` (with the status):
            // reported as `HttpStatus` it would read as a transport failure and
            // `dispatch_xmlrpc_first` would re-fetch over REST.
            let body = crate::http::read_refused_body(resp, "XML-RPC error response").await?;
            trace_http_error(status, &body);
            return Err(BzrError::HttpStatus {
                status: status.as_u16(),
                body: crate::http::diagnostic_body_preview(&body),
            });
        }

        Ok(resp)
    }
```

   The refusal condition is equivalent to the base expression: for `require_success = false` it
   is `is_error_status`; for `true`, every 4xx/5xx is already non-2xx, so it is `!is_success()`.
4. `make test-one T=xmlrpc_debug_log_omits < /dev/null` → pass;
   `make test-one T=xmlrpc::protocol < /dev/null` → pass.
5. `make test-one T=xmlrpc_connect_failure_is_single_attempt < /dev/null` → pass.
6. Bite check (do not commit): temporarily replace the `.send().await?` chain with
   `crate::http::send_with_retry_budget(request, Some(&reqwest::Method::POST), 1, async |r| Ok(r.send().await?)).await?`
   (binding the builder to `request` first); rerun step 5 → fails with `XML-RPC retried`.
   Restore the direct send and rerun → pass.
7. `make lint`, `make test < /dev/null` → green.
8. Commit: `refactor(xmlrpc): share refusal reads and log URL redaction with REST`.

## Final verification

- `rg -n "fn is_transient|fn sleep_before_retry|fn safe_url|error_from_body_read_failure|BugzillaClient::safe_url" src`
  → only the `src/http.rs` definitions.
- `make lint`; `make test < /dev/null`; `make functional-test-all < /dev/null` → all versions
  green. On a host where a podman CLI is installed but non-functional, run it with podman
  removed from `PATH`: `tests/functional/setup-bugzilla.sh` selects podman before docker.

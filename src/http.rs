use std::time::Duration;

/// Kept short (10s) to fail fast on unreachable servers.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Per-request ceiling (30s) — covers large attachment downloads. Overridable
/// per invocation via `--timeout` / `BZR_TIMEOUT`.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Shared byte cap for short diagnostic response-body previews.
pub(crate) const DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES: usize = 512;

/// Ceiling on any response body buffered into memory. A base64 `data` field
/// costs 4/3, so 64 MiB admits an attachment of roughly 48 MiB — well above
/// Bugzilla's documented 1000 KB `maxattachmentsize` default. ADR 0068 records
/// why this number rather than a smaller one, and why no knob raises it.
pub(crate) const MAX_RESPONSE_BODY_BYTES: u64 = 64 * 1024 * 1024;

/// Why a bounded body read did not produce a body.
///
/// Kept distinct from [`crate::error::BzrError`] so each call site can tell a
/// refusal from a transport failure and keep the disposition it already had
/// for the latter.
#[derive(Debug)]
pub(crate) enum BodyReadError {
    /// The server sent more than the limit; the read stopped there.
    TooLarge { operation: String, limit_bytes: u64 },
    /// The body could not be read at all.
    Transport(reqwest::Error),
}

impl From<BodyReadError> for crate::error::BzrError {
    fn from(error: BodyReadError) -> Self {
        match error {
            BodyReadError::TooLarge {
                operation,
                limit_bytes,
            } => crate::error::BzrError::ResponseTooLarge {
                operation,
                limit_bytes,
                status: None,
            },
            BodyReadError::Transport(error) => crate::error::BzrError::Http(error),
        }
    }
}

/// Read a response body into a `String` under [`MAX_RESPONSE_BODY_BYTES`].
///
/// `operation` names what was being done, for the refusal message. Replaces
/// `reqwest::Response::text()`, which has no ceiling.
pub(crate) async fn read_body_bounded(
    response: reqwest::Response,
    operation: &str,
) -> std::result::Result<String, BodyReadError> {
    read_body_within(response, operation, MAX_RESPONSE_BODY_BYTES).await
}

/// [`read_body_bounded`] with an explicit limit, so the bound is provable
/// without a 64 MiB fixture and the auth probes can be driven at a test limit.
///
/// The decode matches `Response::text()` only while reqwest's `charset` feature
/// is off, which `Cargo.toml` pins via `default-features = false`. Enabling it
/// would give `text()` BOM stripping and `Content-Type` charset decoding that
/// this does not have, silently changing every bounded read.
pub(crate) async fn read_body_within(
    response: reqwest::Response,
    operation: &str,
    limit_bytes: u64,
) -> std::result::Result<String, BodyReadError> {
    let body = read_body_bytes_within(response, operation, limit_bytes).await?;
    // `from_utf8` reuses the buffer on the valid-UTF-8 path, where
    // `Response::text()` pays a full copy. Invalid UTF-8 costs what `text()`
    // costs — the failed `String` holds the buffer while the lossy decode
    // builds up to three bytes per input byte — which is why ADR 0068 states
    // the peak per path rather than as one multiple.
    Ok(String::from_utf8(body)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()))
}

/// Use the same byte limit for callers that must reject invalid UTF-8.
pub(crate) async fn read_body_bytes_within(
    mut response: reqwest::Response,
    operation: &str,
    limit_bytes: u64,
) -> std::result::Result<Vec<u8>, BodyReadError> {
    // The Vec is never pre-sized from Content-Length: the server writes it.
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(BodyReadError::Transport)? {
        // Sum in u64: `usize` addition could wrap on a 32-bit target.
        if body.len() as u64 + chunk.len() as u64 > limit_bytes {
            return Err(BodyReadError::TooLarge {
                operation: operation.to_owned(),
                limit_bytes,
            });
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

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
    let delay = retry_after_secs(&response);
    read_body_bounded(response, operation)
        .await
        .map_err(|error| {
            refused_body_read_error(status, error).with_http_response(status.as_u16(), delay, None)
        })
}

/// Classify a failed body read on a response that already carried a refusal
/// status.
///
/// A refusal outranks the status: an ordinary 4xx or 5xx is already reported
/// by the normal path, and what the operator needs to know is that this one
/// arrived with a body bzr would not buffer. The status rides along on the
/// variant so nothing is lost. A transport failure keeps its existing shape —
/// the status is still meaningful, and surfacing the read error as the body
/// text beats swallowing it into an empty string.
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
            let kind = crate::error::HttpErrorKind::from_error(&e);
            let body = format!("<failed to read response body: {e}>");
            crate::error::BzrError::HttpStatus {
                status: status.as_u16(),
                body: bounded_response_preview(&body),
            }
            .with_http_response(status.as_u16(), None, Some(kind))
        }
    }
}

/// Origin and path, and a mark without content when the server URL has a query or fragment:
/// never userinfo or the content of a query (which may carry `Bugzilla_api_key`). The REST and
/// XML-RPC send paths log URLs through this.
pub(crate) struct SafeDiagnosticUrl(String);

impl SafeDiagnosticUrl {
    pub(crate) fn label(label: &'static str) -> Self {
        Self(label.to_owned())
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Display for SafeDiagnosticUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}
impl std::fmt::Debug for SafeDiagnosticUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}
pub(crate) fn safe_url(url: &reqwest::Url) -> SafeDiagnosticUrl {
    SafeDiagnosticUrl(crate::server_url::diagnostic_display(url))
}
/// `None` if the server URL does not parse.
pub(crate) fn safe_base_url(base: &str) -> Option<SafeDiagnosticUrl> {
    crate::server_url::base_diagnostic(base).map(SafeDiagnosticUrl)
}

pub(crate) struct SafeDiagnosticText(String);
impl SafeDiagnosticText {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Display for SafeDiagnosticText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}
impl std::fmt::Debug for SafeDiagnosticText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}
pub(crate) fn diagnostic_text(text: &str) -> SafeDiagnosticText {
    SafeDiagnosticText(crate::bugzilla_auth::redact_api_key(text))
}
pub(crate) fn redacted_body_excerpt(body: &str, max_bytes: usize) -> SafeDiagnosticText {
    diagnostic_text(credential_safe_prefix(body, max_bytes))
}
pub(crate) fn single_line_body_preview(body: &str) -> SafeDiagnosticText {
    let preview = bounded_response_preview(body);
    let collapsed: String = preview
        .chars()
        .map(|c| {
            if c == '\n' || c == '\t' || c == '\r' {
                ' '
            } else {
                c
            }
        })
        .collect();
    diagnostic_text(&collapsed)
}

/// Base unit for exponential backoff between transient retries.
const RETRY_BACKOFF_BASE: Duration = Duration::from_millis(500);
/// Upper bound on any single backoff sleep, including a server `Retry-After`.
const RETRY_BACKOFF_CAP: Duration = Duration::from_secs(30);

/// Resolve the request-timeout override from the `--timeout` flag and the
/// `BZR_TIMEOUT` environment value. The flag wins (already validated `>= 1` by
/// clap); otherwise the env value is accepted only when a positive integer. An
/// invalid env value yields `None` (the caller keeps the default and may warn).
pub fn resolve_timeout_secs(flag: Option<u64>, env: Option<&str>) -> Option<u64> {
    if let Some(secs) = flag {
        return Some(secs);
    }
    env.and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&s| s >= 1)
}

/// Whether an HTTP status is transient in principle: 429 (rate limited) or any
/// 5xx (server error). Other 4xx are caller errors. This does not consider
/// idempotency — see [`should_retry_status`].
pub(crate) fn is_retryable_status(status: u16) -> bool {
    status == 429 || (500..600).contains(&status)
}

/// Whether a response status should be retried for a safe request (GET/HEAD).
/// Neither 429 nor 5xx proves a write was not applied before the response, so
/// replaying POST or an additive PUT could duplicate a mutation.
pub(crate) fn should_retry_status(status: u16, safe: bool) -> bool {
    safe && is_retryable_status(status)
}

/// Whether a transport error should be retried for a request's safety.
/// A connect error precedes dispatch of the failing hop; retain its separate
/// retry rule. Earlier redirect/auth hops may already have received a write,
/// so this classification does not prove whole-operation non-execution.
/// A read timeout is retried only for safe requests.
pub(crate) fn should_retry_transport(err: &reqwest::Error, safe: bool) -> bool {
    err.is_connect() || (safe && err.is_timeout())
}

/// Parse a `Retry-After` header value. Only the delta-seconds form (a bare
/// integer) is supported; the HTTP-date form is rare for `Retry-After` and is
/// treated as unknown (the caller falls back to exponential backoff) rather
/// than pulling in a date-parsing dependency for it.
pub(crate) fn parse_retry_after(value: &str) -> Option<Duration> {
    value.trim().parse::<u64>().ok().map(Duration::from_secs)
}

/// Supported Retry-After guidance, independent of the automatic backoff cap.
pub(crate) fn retry_after_secs(response: &reqwest::Response) -> Option<u64> {
    if response.status().as_u16() != 429 && response.status().as_u16() != 503 {
        return None;
    }
    response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_retry_after)
        .map(|delay| delay.as_secs())
}

/// Return the longest prefix at or below `max_bytes` without splitting UTF-8.
pub(crate) fn utf8_prefix(body: &str, max_bytes: usize) -> &str {
    let mut end = body.len().min(max_bytes);
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    &body[..end]
}

pub(crate) fn credential_safe_prefix(body: &str, max_bytes: usize) -> &str {
    let prefix = utf8_prefix(body, max_bytes);
    let boundary = crate::bugzilla_auth::safe_api_key_preview_boundary(body, prefix.len());
    &body[..boundary]
}

/// Bound raw error data without splitting UTF-8 or credentials; redact it at Display.
pub(crate) fn bounded_response_preview(body: &str) -> String {
    let prefix = credential_safe_prefix(body, DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES);
    let mut preview = String::with_capacity(prefix.len() + 3);
    preview.push_str(prefix);
    if prefix.len() < body.len() {
        preview.push('…');
    }
    preview
}

/// Backoff before retry `attempt` (0-based): `RETRY_BACKOFF_BASE * 2^attempt`,
/// capped at [`RETRY_BACKOFF_CAP`]. A server `Retry-After` is honored when it is
/// longer than the exponential base (and is itself capped), so the client never
/// waits less than the server asked nor more than the cap.
pub(crate) fn backoff_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    let factor = 1u32 << attempt.min(5);
    let base = RETRY_BACKOFF_BASE
        .saturating_mul(factor)
        .min(RETRY_BACKOFF_CAP);
    match retry_after {
        Some(ra) => ra.min(RETRY_BACKOFF_CAP).max(base),
        None => base,
    }
}
/// Run `attempt` under the transient-retry policy and return the last
/// response without checking its status.
///
/// A response is retried for 429/5xx only when the caller says replay is
/// `safe`: neither status proves a write was not applied, and bzr's PUT
/// `Bug.update` is not effect-idempotent (#1016). REST derives `safe` from the
/// HTTP method, XML-RPC from its method name (ADR 0153). A transport error is
/// retried per [`should_retry_transport`]. A builder whose
/// body cannot be cloned gets one attempt. `retry_max` counts retries, so `0`
/// means exactly one attempt.
pub(crate) async fn send_with_retry_budget<F>(
    builder: reqwest::RequestBuilder,
    safe: bool,
    retry_max: u32,
    mut attempt: F,
    tls_error_policy: crate::tls::TlsErrorPolicy,
) -> crate::error::Result<reqwest::Response>
where
    F: AsyncFnMut(reqwest::RequestBuilder) -> crate::error::Result<reqwest::Response>,
{
    let mut retries: u32 = 0;
    loop {
        // Only an attempt another may follow needs a copy to replay; the last
        // permitted attempt, the only one when the budget is 0, takes the builder.
        if retries >= retry_max {
            return attempt(builder).await;
        }
        let Some(this) = builder.try_clone() else {
            return attempt(builder).await;
        };
        match attempt(this).await {
            Ok(resp) if should_retry_status(resp.status().as_u16(), safe) => {
                let status = resp.status().as_u16();
                let retry_after = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_retry_after);
                sleep_before_retry(retries, retry_after, &format!("HTTP {status}")).await;
            }
            Err(e) if tls_error_policy.blocks_recovery(&e) => return Err(e),
            Err(e) if is_transient(&e, safe) => {
                sleep_before_retry(retries, None, &e.to_string()).await;
            }
            result => return result,
        }
        retries += 1;
    }
}

/// Whether an error is a transient transport failure worth retrying for a
/// request with the given method safety.
fn is_transient(err: &crate::error::BzrError, safe: bool) -> bool {
    matches!(err, crate::error::BzrError::Http(e) if should_retry_transport(e, safe))
}

/// Sleep for the backoff interval before the next retry, logging the reason.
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

/// Cap applied to opportunistic XML-RPC retries triggered when a primary
/// REST request succeeded with no rows. The full `REQUEST_TIMEOUT` is too
/// generous here: REST already returned an answer, and a slow XML-RPC
/// fallback shouldn't make the user pay 30s for a retry that may not
/// improve the result. 8s is enough for a healthy `Bug.search` against a
/// large database while still failing fast on truly unresponsive servers.
pub(crate) const XMLRPC_FALLBACK_TIMEOUT: Duration = Duration::from_secs(8);

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;

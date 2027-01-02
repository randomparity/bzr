//! Auth detection orchestrator — split into submodules because the two
//! probing strategies (`whoami` for Bugzilla 5.3+/BMO-derived servers,
//! `valid_login` for Bugzilla 5.0/5.2)
//! are each self-contained with their own types and logic.
//!
//! # Auth detection decision matrix
//!
//! The intended, behavior-locking matrix for credentialed detection. Each row
//! is exercised by a test (see `mod_tests.rs`, `whoami_tests.rs`,
//! `valid_login_tests.rs`) or by the connection layer's tests
//! (`commands/runtime/shared/connection/`). Changing any cell is a behavior
//! change and should update both this table and the corresponding test.
//!
//! ## Endpoint order
//!
//! 1. `rest/whoami` (Bugzilla 5.3+/BMO-derived). If it does not succeed, go on with:
//! 2. `rest/valid_login` (Bugzilla 5.0/5.2) — only attempted when an email is
//!    configured, since `valid_login` requires a `login` parameter.
//!
//! ## Auth-method order (within each endpoint)
//!
//! Header auth (`X-BUGZILLA-API-KEY`) is probed before query-param auth, and is
//! preferred when both work — it keeps the API key out of URLs (and out of
//! server logs / `safe_url` redaction paths).
//!
//! ## Probe-outcome classification
//!
//! | Server response                       | Outcome              | Effect                                                        |
//! |---------------------------------------|----------------------|---------------------------------------------------------------|
//! | `2xx` + valid body | `Authenticated` | Select the method (ADR 0312). |
//! | Undocumented negative | `UnconfirmedRejection` | Refusal for errors only. |
//! | `2xx` + unparseable/anomalous body    | `MalformedResponse`  | Try the next probe; preserved for the error diagnostic.       |
//! | `404`                                 | `NotFound`           | `whoami`: go on with `valid_login`. `valid_login`: try the other method. |
//! | `429` or `5xx`                        | `ServerFailure`      | Try the next probe.                                           |
//! | other non-`2xx`, or `whoami` `id==0`, or `valid_login` `false` | `AuthRejected` | Try the next probe.        |
//! | TLS-certificate transport failure     | `NetworkError`→`Err` | Propagated as [`BzrError::Http`] so TOFU / pin-rotation fires. After a `ServerFailure`, [`crate::tls::refuses_certificate`] decides, and pin and issuer refusals count too. |
//! | any other transport failure (DNS, timeout, reset) | `NetworkError`→`Ok` | Defaults to [`AuthMethod::Header`]; `auth_method_probed` is `false`; not retried. After a `ServerFailure`, or if a `429` or `5xx` arrived before the body failed, that failure is returned instead. |
//!
//! ## Final error when no probe succeeds (ADR 0275)
//!
//! A certificate, pin or issuer refusal comes before all rows. Then the first row that applies wins.
//!
//! | Recorded                              | Error                                                                  |
//! |---------------------------------------|------------------------------------------------------------------------|
//! | a `ServerFailure` (the first one)     | [`BzrError::HttpStatus`] with its status and `Retry-After`, exit 5     |
//! | an `AuthRejected`                     | [`BzrError::Auth`], exit 9                                             |
//! | `valid_login` `NotFound`              | [`BzrError::HttpStatus`] 404 that points to the server URL, exit 5     |
//! | anything else                         | [`BzrError::Auth`], exit 9                                             |
//!
//! ## Malformed-diagnostic precedence
//!
//! When several probes return malformed `200`s, the **first** malformed response
//! is preserved (`get_or_insert`) and surfaced in a final [`BzrError::Auth`]:
//! header before query-param within an endpoint, and `whoami` before
//! `valid_login` across endpoints. This keeps the diagnostic stable regardless
//! of how many later probes also misbehave.
//!
//! ## `valid_login` query-param + header REST verification
//!
//! Some servers (e.g. IBM LTC) reject header auth via `valid_login` but accept
//! it on real API endpoints. When `valid_login` reports query-param, header auth
//! is re-verified by a differential probe over `rest/user?names=<login>`, sent
//! three ways -- with the header, with no credentials, and with the query
//! parameter `valid_login` proved. Bodies are compared as parsed JSON; a leg's
//! status gates it but is never folded into the compared value, and the
//! anonymous re-check compares status class separately.
//!
//! | Observation                                                       | Effect           |
//! |-------------------------------------------------------------------|------------------|
//! | any leg fails to send or its body is unreadable                    | keep query-param |
//! | any leg's status is neither `2xx` nor `401`/`403`                  | keep query-param |
//! | the header or query-param leg is non-`2xx`, or carries a 200 error | keep query-param |
//! | header body == anonymous body                                      | keep query-param |
//! | header body matches neither peer                                   | keep query-param |
//! | header body == query-param body, anonymous response did not repeat | keep query-param |
//! | header body == query-param body, anonymous response repeated       | prefer header    |
//!
//! A `401`/`403` on the *anonymous* leg is kept deliberately: an anonymous
//! caller being refused what a credentialed one receives is discrimination, not
//! an inconclusive leg, and Bugzilla delivers that refusal as a status and an
//! error body together. Because the anonymous leg is a single observation that
//! the whole differential rests on, it is re-issued once before header auth is
//! preferred, and must return the same status class and body -- a one-off
//! rate-limit or WAF response, refusal or `200` interstitial alike, would
//! otherwise confirm header auth on a server that ignores the header. A 2xx
//! alone is not evidence either: `rest/bug` answers 200 anonymously, so the
//! probe this replaced could not fail for the condition it verified (ADR 0056).
//! Every inconclusive outcome keeps the method `valid_login` proved, and each
//! terminal decline says so at `info`.
//!
//! ## Cached vs. fresh detection (connection layer)
//!
//! | Cached state (credentialed)        | Behavior                                                            |
//! |------------------------------------|--------------------------------------------------------------------|
//! | auth + mode both cached            | No re-detection; HTTPS default-trust or pinned endpoints are TLS-probed (ADR 0141). |
//! | auth cached, mode missing          | Re-detect mode; persist with `persist_auth=false` (keep cached auth).|
//! | auth missing, mode cached          | Full detect; persist with `persist_auth=true` (treated as uncached for auth).|
//! | nothing cached                     | Full detect; persist with `persist_auth=true`.                      |
//!
//! In every persist path, `api_mode`/`server_version` are written only when the
//! version probe succeeded (`server_version.is_some()`); a transient version
//! failure must not overwrite a previously-good cached mode.

mod valid_login;
mod whoami;

use reqwest::header::HeaderValue;

use crate::error::{BzrError, Result};
use crate::types::transport::{ApiMode, AuthMethod};

pub(super) use self::valid_login::prove_valid_login_current_method;
use self::valid_login::{detect_valid_login_auth, verify_header_auth_via_rest};
use self::whoami::detect_whoami_auth;

use super::version::{detect_version_and_mode, detect_version_and_mode_without_auth_checked};

const AUTH_PROBE_BODY_TRACE_MAX_BYTES: usize = 2048;

#[derive(Debug, Clone)]
pub(super) struct MalformedProbeResponse {
    probe: &'static str,
    method: AuthMethod,
    error: String,
}

impl MalformedProbeResponse {
    fn new(probe: &'static str, method: AuthMethod, error: impl std::fmt::Display) -> Self {
        Self {
            probe,
            method,
            error: error.to_string(),
        }
    }
}

impl std::fmt::Display for MalformedProbeResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} probe returned malformed 200 response: {}",
            self.probe, self.method, self.error
        )
    }
}

/// What one sign-in probe learned.
enum ProbeOutcome {
    Authenticated(AuthMethod),
    /// The endpoint answered 404.
    NotFound,
    /// The server refused the credentials: an unsuccessful status other than 404, 429 and 5xx,
    /// or a reply that names no user.
    AuthRejected,
    /// A legacy negative reply outside the documented shape. Keep its error
    /// precedence, but it cannot establish that query auth is needed.
    UnconfirmedRejection,
    ServerFailure(ServerFailure),
    /// Server returned 200 but the response body was unparseable or anomalous.
    MalformedResponse(MalformedProbeResponse),
    /// The server answered, but its body exceeded the response-body limit and
    /// was refused. The probe learned nothing, and continuing the chain would
    /// resend the API key in a URL query parameter on a server that has already
    /// behaved anomalously — so this aborts detection instead (ADR 0068).
    ProbeRefused(BzrError),
    /// Could not complete the probe (network/TLS/timeout). Carries the
    /// underlying transport error so the caller can classify it (TLS cert
    /// failure, pin mismatch, plain transport error) rather than masking it
    /// as a successful header-auth fallback. A 429 or 5xx reply whose body could
    /// not be read also carries its `ServerFailure`.
    NetworkError(reqwest::Error, Option<ServerFailure>),
}

/// A 429 or 5xx reply: it says nothing about the credentials.
struct ServerFailure {
    probe: &'static str,
    status: u16,
    retry_after_secs: Option<u64>,
}

impl ServerFailure {
    fn from_response(probe: &'static str, response: &reqwest::Response) -> Option<Self> {
        let status = response.status().as_u16();
        crate::http::is_retryable_status(status).then(|| Self {
            probe,
            status,
            retry_after_secs: crate::http::retry_after_secs(response),
        })
    }
}

/// The outcomes that end detection before the remaining probes.
enum ProbeStop {
    Refused(BzrError),
    Network(reqwest::Error),
}

#[derive(Default)]
enum QueryPersistence {
    #[default]
    Eligible,
    CurrentRunOnly,
}

/// What the unsuccessful probes of one detection reported.
#[derive(Default)]
struct ProbeFailures {
    server_failure: Option<ServerFailure>,
    query_persistence: QueryPersistence,
    refused: bool,
    whoami_missing: bool,
    valid_login_missing: bool,
    malformed: Option<MalformedProbeResponse>,
}

impl ProbeFailures {
    /// Return the method of a successful probe, or keep the failure and let the chain go on.
    /// The caller knows which endpoint a `NotFound` is about.
    fn record(
        &mut self,
        attempted: AuthMethod,
        outcome: ProbeOutcome,
    ) -> std::result::Result<Option<AuthMethod>, ProbeStop> {
        if attempted == AuthMethod::Header {
            if let ProbeOutcome::ServerFailure(_)
            | ProbeOutcome::MalformedResponse(_)
            | ProbeOutcome::UnconfirmedRejection = &outcome
            {
                self.query_persistence = QueryPersistence::CurrentRunOnly;
            }
        }
        match outcome {
            ProbeOutcome::Authenticated(method) => return Ok(Some(method)),
            ProbeOutcome::ProbeRefused(error) => return Err(ProbeStop::Refused(error)),
            ProbeOutcome::NetworkError(error, failure) => {
                self.server_failure = self.server_failure.take().or(failure);
                return Err(ProbeStop::Network(error));
            }
            ProbeOutcome::NotFound => {}
            ProbeOutcome::AuthRejected | ProbeOutcome::UnconfirmedRejection => self.refused = true,
            ProbeOutcome::ServerFailure(failure) => {
                self.server_failure.get_or_insert(failure);
            }
            ProbeOutcome::MalformedResponse(error) => {
                self.malformed.get_or_insert(error);
            }
        }
        Ok(None)
    }

    fn authenticated(&self, method: AuthMethod) -> DetectedAuthMethod {
        let probed = match self.query_persistence {
            QueryPersistence::Eligible => true,
            QueryPersistence::CurrentRunOnly => method == AuthMethod::Header,
        };
        DetectedAuthMethod { method, probed }
    }

    /// The first server failure as an error.
    fn server_error(&self) -> Option<BzrError> {
        let failure = self.server_failure.as_ref()?;
        let refused = if self.refused {
            " Another sign-in request did not confirm the API key."
        } else {
            ""
        };
        let error = BzrError::HttpStatus {
            status: failure.status,
            body: format!(
                "rest/{} failed during sign-in detection.{refused}",
                failure.probe
            ),
        };
        Some(error.with_http_response(failure.status, failure.retry_after_secs, None))
    }

    /// The error of a detection in which no probe signed in, in the order of ADR 0275.
    fn into_error(self, has_email: bool) -> BzrError {
        if let Some(error) = self.server_error() {
            return error;
        }
        if self.valid_login_missing && !self.refused {
            return BzrError::HttpStatus {
                status: reqwest::StatusCode::NOT_FOUND.as_u16(),
                body: "rest/valid_login was not found during sign-in detection. \
                       Check the server URL."
                    .to_owned(),
            };
        }
        let hint = if self.whoami_missing && !has_email {
            "auth detection failed: Bugzilla 5.3+/BMO-derived servers use native whoami; \
             this Bugzilla 5.0/5.2 server needs an email for the rest/valid_login fallback. \
             Configure a named server by rerunning its complete \
             `bzr config set-server <name> --url <url> --email <email> ...` command, \
             preserving its existing options; or add `--server-email` to an inline \
             `--server-url` invocation."
        } else if self.whoami_missing {
            "auth detection failed: rest/valid_login did not confirm \
             your credentials. Check your API key and email address."
        } else {
            "auth detection failed: could not authenticate with the \
             server. Check your API key and server URL."
        };
        auth_detection_error(hint, self.malformed)
    }
}

/// Result of server settings detection -- auth method, API mode, and
/// optionally the server version string. Returned by [`detect_server_settings`]
/// for the caller to persist as appropriate.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct DetectedServerSettings {
    pub auth_method: Option<AuthMethod>,
    pub api_mode: ApiMode,
    /// `Some` when the version endpoint responded successfully; `None` on
    /// transient failures. Callers should only persist `api_mode` and
    /// `server_version` when this is `Some`.
    pub server_version: Option<String>,
    /// Whether detection confirmed a method for reuse (ADRs 0069 and 0312).
    /// When false, a query choice applies only to this run and must not be
    /// saved. A transport fallback to header can still be saved unstamped.
    pub auth_method_probed: bool,
}

/// Detect auth method, API mode, and server version via network probes.
///
/// This is a pure detection function -- it does not read or write any
/// configuration. The caller is responsible for caching and persisting
/// the returned [`DetectedServerSettings`].
pub async fn detect_server_settings(
    url: &str,
    api_key: &str,
    email: Option<&str>,
    tls_config: &crate::tls::TlsConfig,
    request_timeout: std::time::Duration,
) -> Result<DetectedServerSettings> {
    detect_settings_inner((url, api_key, email), tls_config, request_timeout, false).await
}

pub(crate) async fn detect_server_settings_checked(
    url: &str,
    api_key: &str,
    email: Option<&str>,
    tls_config: &crate::tls::TlsConfig,
    request_timeout: std::time::Duration,
) -> Result<DetectedServerSettings> {
    detect_settings_inner((url, api_key, email), tls_config, request_timeout, true).await
}

async fn detect_settings_inner(
    target: (&str, &str, Option<&str>),
    tls_config: &crate::tls::TlsConfig,
    request_timeout: std::time::Duration,
    no_input: bool,
) -> Result<DetectedServerSettings> {
    let (url, api_key, email) = target;
    let http = crate::tls::build_tls_client(tls_config, request_timeout)?;

    let detected = detect_auth_method_inner(&http, url, api_key, email, no_input).await?;
    let method = detected.method;
    let (version, api_mode) = if no_input {
        super::version::detect_version_and_mode_no_input(&http, url, Some((api_key, method)))
            .await?
    } else {
        detect_version_and_mode(&http, url, api_key, method).await?
    };

    tracing::info!(
        %method,
        %api_mode,
        version = version.as_deref().unwrap_or("unknown"),
        "detected server settings"
    );

    Ok(DetectedServerSettings {
        auth_method: Some(method),
        api_mode,
        server_version: version,
        auth_method_probed: detected.probed,
    })
}

fn warn_plaintext_auth(base: &str) {
    if !base.starts_with("https://") {
        tracing::warn!(
            url = super::safe_base_url(base).as_str(),
            "server URL is not HTTPS -- API key will be sent in plaintext"
        );
    }
}

/// Read the version through an operator-selected auth method.
pub(crate) async fn detect_version_with_auth_method(
    url: &str,
    api_key: &str,
    method: AuthMethod,
    tls_config: &crate::tls::TlsConfig,
    request_timeout: std::time::Duration,
) -> Result<DetectedServerSettings> {
    warn_plaintext_auth(url.trim_end_matches('/'));
    let http = crate::tls::build_tls_client(tls_config, request_timeout)?;
    let (server_version, api_mode) =
        super::version::detect_version_and_mode_checked(&http, url, Some((api_key, method)))
            .await?;
    Ok(DetectedServerSettings {
        auth_method: None,
        api_mode,
        server_version,
        auth_method_probed: false,
    })
}

pub(crate) async fn detect_version_with_auth_method_no_input(
    url: &str,
    api_key: &str,
    method: AuthMethod,
    tls_config: &crate::tls::TlsConfig,
    request_timeout: std::time::Duration,
) -> Result<DetectedServerSettings> {
    warn_plaintext_auth(url.trim_end_matches('/'));
    let http = crate::tls::build_tls_client(tls_config, request_timeout)?;
    let (server_version, api_mode) =
        super::version::detect_version_and_mode_no_input(&http, url, Some((api_key, method)))
            .await?;
    Ok(DetectedServerSettings {
        auth_method: None,
        api_mode,
        server_version,
        auth_method_probed: false,
    })
}

pub(crate) async fn detect_server_settings_without_auth_no_input(
    url: &str,
    tls_config: &crate::tls::TlsConfig,
    request_timeout: std::time::Duration,
) -> Result<DetectedServerSettings> {
    let http = crate::tls::build_tls_client(tls_config, request_timeout)?;
    let (server_version, api_mode) =
        super::version::detect_version_and_mode_no_input(&http, url, None).await?;
    Ok(DetectedServerSettings {
        auth_method: None,
        api_mode,
        server_version,
        auth_method_probed: false,
    })
}

/// Detect API mode and server version without credentials.
///
/// This is used for public read-only servers. No auth probes are sent, and the
/// returned settings intentionally have no auth method to cache.
pub async fn detect_server_settings_without_auth(
    url: &str,
    tls_config: &crate::tls::TlsConfig,
    request_timeout: std::time::Duration,
) -> Result<DetectedServerSettings> {
    let http = crate::tls::build_tls_client(tls_config, request_timeout)?;
    let (version, api_mode) = detect_version_and_mode_without_auth_checked(&http, url).await?;

    tracing::info!(
        %api_mode,
        version = version.as_deref().unwrap_or("unknown"),
        "detected anonymous server settings"
    );

    Ok(DetectedServerSettings {
        auth_method: None,
        api_mode,
        server_version: version,
        auth_method_probed: false,
    })
}

/// Render a probe transport error with the API key removed.
///
/// `reqwest::Error`'s `Display` appends ` for url (<url>)` whenever a URL is
/// attached to the error, and the query-parameter probes carry the API key in
/// that query string. Formatting the error verbatim would therefore write the
/// key to stderr on any timeout, reset, or DNS failure.
///
/// Two seams, composed, because neither alone is complete. `safe_url` reduces
/// the attached URL to origin and path, which is what keeps the message useful
/// for diagnosis — but it rewrites only the exact string reqwest attached, and
/// an error's source chain can render a differently-encoded copy. So the result
/// then goes through [`crate::bugzilla_auth::redact_api_key`], the same
/// marker- and thread-local-based redaction that guards the user-facing
/// `BzrError::Http` display seam, which catches the key wherever it appears.
///
/// This is the single seam for every transport error raised under
/// `src/client/auth/`; adding a probe means routing its error through here.
pub(super) fn redacted_probe_error(error: &reqwest::Error) -> crate::http::SafeDiagnosticText {
    let rendered = format!("{error:#}");
    let without_url = match error.url() {
        Some(url) => rendered.replace(url.as_str(), crate::http::safe_url(url).as_str()),
        None => rendered,
    };
    crate::http::diagnostic_text(&without_url)
}

/// Log a probe's `send()` error, surfacing TLS-certificate problems at `warn`
/// with a [`crate::tls::tls_hint`] and routing all other transport errors to
/// `debug`. Shared by the `whoami` and `valid_login` probes so their
/// network-error handling cannot drift apart (the cause of TD-002).
fn log_probe_send_error(probe: &str, method: AuthMethod, e: &reqwest::Error) {
    let rendered = redacted_probe_error(e);
    if crate::tls::is_tls_cert_error(e) {
        tracing::warn!(
            "{}",
            crate::tls::tls_hint(&format!("{probe} {method} request failed: {rendered}"), e)
        );
    } else {
        tracing::debug!("{probe} {method} request failed: {rendered}");
    }
}

/// Decide what a probe transport failure means for auth detection.
///
/// A TLS-certificate failure is propagated as an error so the connection layer
/// can classify it and offer the TOFU / pin-rotation prompts (otherwise a
/// self-signed server could never be trusted on first contact). Every other
/// transport error (timeout, connection reset, DNS) falls back to header auth —
/// the safest default — rather than aborting: auth detection is not retried, and
/// the real request (which has the transient-retry budget) may still succeed, so
/// a single detection-time blip must not fail the whole invocation. After a 429
/// or 5xx the server failure is reported instead, and nothing is saved (ADR 0275).
fn network_error_outcome(
    e: reqwest::Error,
    no_input: bool,
    failures: &ProbeFailures,
) -> Result<DetectedAuthMethod> {
    // Without an earlier server failure, the command's own handshake meets a pin refusal.
    let certificate_refused = if failures.server_failure.is_some() {
        crate::tls::refuses_certificate(&e)
    } else if no_input {
        crate::tls::TlsErrorPolicy::Terminal.blocks_http_recovery(&e)
    } else {
        crate::tls::is_tls_cert_error(&e)
    };
    if certificate_refused {
        return Err(BzrError::Http(e));
    }
    if let Some(error) = failures.server_error() {
        return Err(error);
    }
    // Not `{e:#}`: the query-param probes carry the API key in the URL reqwest
    // attaches to a transport error, and this arm logs at `warn`.
    tracing::warn!(
        "could not reach server during auth detection ({}); defaulting to header auth",
        redacted_probe_error(&e)
    );
    Ok(DetectedAuthMethod {
        method: AuthMethod::Header,
        probed: false,
    })
}

fn auth_detection_error(hint: &str, malformed: Option<MalformedProbeResponse>) -> BzrError {
    let mut message = hint.to_owned();
    if let Some(malformed) = malformed {
        message.push_str(" Last malformed auth probe: ");
        message.push_str(&malformed.to_string());
        message.push('.');
    }
    BzrError::Auth(message)
}

/// The auth probe's answer and whether it was a genuine determination.
#[derive(Debug)]
struct DetectedAuthMethod {
    method: AuthMethod,
    /// Whether this choice can be stamped for reuse.
    probed: bool,
}

async fn detect_auth_method_inner(
    http: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    email: Option<&str>,
    no_input: bool,
) -> Result<DetectedAuthMethod> {
    let base = base_url.trim_end_matches('/');

    // The Red Hat endpoint documents Bearer as its REST API-key transport.
    // Avoid trying either standard method first: a query probe would expose a
    // key in a URL and a header probe is not the documented scheme. The version
    // probe and constructed client use Bearer through the shared policy.
    if crate::bugzilla_auth::uses_red_hat_bearer_auth(base) {
        return Ok(DetectedAuthMethod {
            method: AuthMethod::Header,
            probed: false,
        });
    }

    warn_plaintext_auth(base);

    let key_header = HeaderValue::from_str(api_key)
        .map_err(|_| BzrError::config("invalid API key characters"))?;

    let credential = (api_key, &key_header);
    let mut failures = ProbeFailures::default();

    // Try whoami first (Bugzilla 5.3+/BMO-derived). A TLS-certificate failure is
    // propagated so the connection layer can offer TOFU / pin-rotation; other
    // transport errors fall back to header auth (see network_error_outcome).
    let whoami = detect_whoami_auth(
        http,
        base,
        credential,
        crate::http::MAX_RESPONSE_BODY_BYTES,
        &mut failures,
    )
    .await;
    match whoami {
        Ok(Some(method)) => return Ok(failures.authenticated(method)),
        Ok(None) => {}
        Err(ProbeStop::Refused(error)) => return Err(error),
        Err(ProbeStop::Network(e)) => {
            return network_error_outcome(e, no_input, &failures);
        }
    }

    // Fall back to valid_login on Bugzilla 5.0/5.2 (requires email).
    let Some(login) = email else {
        return Err(failures.into_error(email.is_some()));
    };
    if failures.whoami_missing {
        tracing::info!("falling back to rest/valid_login for older Bugzilla");
    }
    let method = match detect_valid_login_auth(http, base, credential, login, &mut failures).await {
        Ok(Some(method)) => method,
        Ok(None) => return Err(failures.into_error(email.is_some())),
        Err(ProbeStop::Refused(error)) => return Err(error),
        Err(ProbeStop::Network(e)) => {
            return network_error_outcome(e, no_input, &failures);
        }
    };
    // valid_login can give false negatives for header auth on servers
    // with custom extensions (e.g. IBM LTC). When query_param is
    // detected, verify by probing a real endpoint with header auth.
    // Prefer header when both work -- it avoids leaking keys in URLs.
    if method == AuthMethod::QueryParam
        && verify_header_auth_via_rest(
            http,
            base,
            credential,
            login,
            crate::tls::TlsErrorPolicy::for_no_input(no_input),
        )
        .await?
    {
        tracing::info!(
            "header auth works on API endpoints despite valid_login \
             rejecting it; preferring header"
        );
        return Ok(failures.authenticated(AuthMethod::Header));
    }
    Ok(failures.authenticated(method))
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

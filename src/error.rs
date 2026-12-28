use std::fmt;

pub mod collision;
pub(crate) mod recovery;

/// Typed HTTP failure evidence, independent of replay safety.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HttpErrorKind {
    Timeout,
    Connect,
    Request,
}

impl HttpErrorKind {
    pub(crate) fn from_error(error: &reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else if error.is_connect() {
            Self::Connect
        } else {
            Self::Request
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Connect => "connect",
            Self::Request => "request",
        }
    }
}

/// Why a decoded XML-RPC fault has no actual integer code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FaultCodeStatus {
    Missing,
    Malformed,
}

impl FaultCodeStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Malformed => "malformed",
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BzrError {
    #[error("HTTP request failed: {}", format_http_error(.0))]
    Http(#[from] reqwest::Error),

    /// A single Bug.update attempt, retaining its original error and exit.
    #[error("{source}")]
    BugUpdate {
        id: u64,
        redirected: bool,
        source: Box<BzrError>,
    },

    /// HTTP evidence around the existing classified failure.
    #[error("{source}")]
    HttpResponse {
        source: Box<BzrError>,
        status: u16,
        retry_after_secs: Option<u64>,
        kind: Option<HttpErrorKind>,
    },

    /// A decoded fault retains the historical serialized code -1, with explicit state.
    #[error("Bugzilla API error: {} (code -1)", crate::http::diagnostic_text(.message))]
    XmlRpcFault {
        message: String,
        code_status: FaultCodeStatus,
    },

    /// Preserve the Hybrid diagnostic and policy identity, with final-leg recovery evidence.
    #[error("XML-RPC error: {}", crate::http::diagnostic_text(.message))]
    XmlRpcFallback {
        message: String,
        source: Box<BzrError>,
    },

    #[error("Config error: {0}")]
    Config(String),

    /// `message` is server-supplied text. It is redacted here rather than at
    /// the construction sites in `client/response.rs` so the two cannot drift.
    #[error(
        "Bugzilla API error: {} (code {code})",
        crate::http::diagnostic_text(.message)
    )]
    Api { code: i64, message: String },

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TOML serialize error: {0}")]
    TomlSerialize(#[from] toml::ser::Error),

    #[error("XML-RPC error: {}", crate::http::diagnostic_text(.0))]
    XmlRpc(String),

    #[error("{resource} not found: {id}")]
    NotFound { resource: &'static str, id: String },

    /// `body` is a bounded preview of the server response body — same exposure
    /// as [`Self::Api`], so it takes the same redaction seam.
    #[error("HTTP {status}: {}", crate::http::diagnostic_text(.body))]
    HttpStatus { status: u16, body: String },

    /// A server response exceeded `crate::http::MAX_RESPONSE_BODY_BYTES`.
    ///
    /// Deliberately **not** a transport failure, so the four Hybrid arms gated
    /// on [`Self::is_transport_failure`] do not answer a refusal by re-fetching
    /// the same oversized body over the other protocol. `server_extensions`
    /// falls back on a bare `Err` by ADR-0052's design and is unaffected by
    /// that classification. If both legs oversize, [`Self::XmlRpcFallback`]
    /// keeps its existing API category while retaining the final refusal's detail.
    ///
    /// The message names the limit, the operation, and the HTTP status when one
    /// is known, and carries no body bytes and no URL, so nothing the server
    /// sent can ride out with it.
    #[error("{}", format_response_too_large(.operation, *.limit_bytes, *.status))]
    ResponseTooLarge {
        operation: String,
        limit_bytes: u64,
        /// The HTTP status, when the refusal happened on a response whose
        /// status was already known to be an error.
        status: Option<u16>,
    },

    #[error("{message}")]
    InputValidation {
        message: String,
        field: Option<String>,
        value: Option<String>,
    },

    #[error("Failed to parse response: {0}")]
    Deserialize(String),

    #[error("Authentication error: {0}")]
    Auth(String),

    #[error("Data integrity error: {0}")]
    DataIntegrity(String),

    #[error("batch update: {succeeded} succeeded, {failed} failed")]
    BatchPartialFailure { succeeded: usize, failed: usize },

    #[error("keyring error: {0}")]
    Keyring(String),

    #[error("TLS pin mismatch for {server}: expected {expected}, got {actual}")]
    PinMismatch {
        server: String,
        expected: String,
        actual: String,
    },

    #[error(
        "TLS certificate issuer changed for {server}: expected \"{expected_issuer}\", \
         got \"{actual_issuer}\" — possible MITM attack"
    )]
    IssuerChanged {
        server: String,
        expected_issuer: String,
        actual_issuer: String,
    },

    #[error(
        "mid-air collision on bug {id}: it last changed at {actual}, not {expected} \
         as expected — someone modified it since. {evidence}. Re-read the bug \
         before deciding whether to retry"
    )]
    MidAirCollision {
        id: u64,
        expected: String,
        actual: String,
        evidence: Box<collision::CollisionEvidence>,
    },
    /// A required capability is unavailable or could not be determined.
    /// Extension probes precede writes (ADR-0052). A read can also discover
    /// an unsupported XML-RPC endpoint or method during dispatch.
    #[error("{operation}: {detail}")]
    UnsupportedServerCapability {
        /// The capability that was required, e.g. the Bugzilla extension name.
        capability: String,
        /// `absent` when the server answered and does not advertise the
        /// capability; `undetermined` when the probe itself failed. A consumer
        /// must be able to tell a settled refusal from a retryable one without
        /// parsing `message`.
        status: &'static str,
        /// What the user was trying to do, for the message's first clause.
        operation: String,
        /// Why it could not proceed and what to do instead.
        detail: String,
    },
}

pub type Result<T> = std::result::Result<T, BzrError>;

/// An owned dispatch failure whose display no longer depends on thread-local credentials.
///
/// Dispatch captures the existing error message and metadata before releasing its
/// redaction context. No raw error or source chain is retained.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct DispatchError {
    message: String,
    exit_code: i32,
    error_type: &'static str,
    detail: serde_json::Map<String, serde_json::Value>,
}

impl From<BzrError> for DispatchError {
    fn from(error: BzrError) -> Self {
        Self::from_operation(error, false)
    }
}

impl DispatchError {
    pub(crate) fn from_operation(error: BzrError, replay_safe: bool) -> Self {
        let mut detail = error.structured_detail();
        detail.insert(
            "retryable".into(),
            (error.is_transient() && replay_safe).into(),
        );
        let captured = Self {
            message: error.to_string(),
            exit_code: error.exit_code(),
            error_type: error.error_type(),
            detail,
        };
        drop(error);
        captured
    }

    /// The process exit code associated with this failure.
    pub fn exit_code(&self) -> i32 {
        self.exit_code
    }

    /// The machine-readable error category.
    pub fn error_type(&self) -> &'static str {
        self.error_type
    }

    /// Variant-specific fields for structured error output.
    pub fn structured_detail(&self) -> serde_json::Map<String, serde_json::Value> {
        self.detail.clone()
    }
}

/// Render a [`BzrError::ResponseTooLarge`] message.
///
/// Someone who hits this has to be able to tell a fixed cap from a bug without
/// reading source, so the message carries the operation, the limit it exceeded,
/// the status when one is known, and what to do — which is not "retry". The
/// status is interpolated rather than published only as a structured key,
/// because a `--format table` user never sees the structured keys.
fn format_response_too_large(operation: &str, limit_bytes: u64, status: Option<u16>) -> String {
    use std::fmt::Write as _;

    let mut message =
        format!("{operation}: the server's response exceeds bzr's response-body limit of {limit_bytes} bytes");
    if limit_bytes >= MIB {
        let _ = write!(message, " ({} MiB)", limit_bytes / MIB);
    }
    if let Some(status) = status {
        let _ = write!(message, ", sent with HTTP {status}");
    }
    message.push_str(
        "; the read stopped at the limit and the response was discarded. \
         The limit is a fixed cap, not a transient failure, so retrying will not \
         help: an attachment whose base64 payload is over the limit cannot be \
         downloaded.",
    );
    message
}

const MIB: u64 = 1024 * 1024;

pub(crate) fn io_with_context(context: impl fmt::Display, error: &std::io::Error) -> BzrError {
    BzrError::Io(std::io::Error::new(
        error.kind(),
        format!("{context}: {error}"),
    ))
}

// Error type constants for type-safe error classification
const ERROR_TYPE_CONFIG: &str = "config";
const ERROR_TYPE_API: &str = "api";
const ERROR_TYPE_HTTP: &str = "http";
const ERROR_TYPE_IO: &str = "io";
const ERROR_TYPE_NOT_FOUND: &str = "not_found";
const ERROR_TYPE_INPUT: &str = "input";
const ERROR_TYPE_DESERIALIZE: &str = "deserialize";
const ERROR_TYPE_AUTH: &str = "auth";
const ERROR_TYPE_DATA_INTEGRITY: &str = "data_integrity";
const ERROR_TYPE_BATCH_PARTIAL_FAILURE: &str = "batch_partial_failure";
const ERROR_TYPE_KEYRING: &str = "keyring";
const ERROR_TYPE_TLS: &str = "tls";
const ERROR_TYPE_COLLISION: &str = "collision";
const ERROR_TYPE_UNSUPPORTED_CAPABILITY: &str = "unsupported_server_capability";
const ERROR_TYPE_RESPONSE_TOO_LARGE: &str = "response_too_large";

// Exit code constants
const EXIT_CODE_NOT_FOUND: i32 = 2;
const EXIT_CODE_CONFIG: i32 = 3;
const EXIT_CODE_API: i32 = 4;
const EXIT_CODE_HTTP: i32 = 5;
const EXIT_CODE_IO: i32 = 6;
const EXIT_CODE_INPUT: i32 = 7;
const EXIT_CODE_DESERIALIZE: i32 = 8;
const EXIT_CODE_AUTH: i32 = 9;
const EXIT_CODE_DATA_INTEGRITY: i32 = 10;
const EXIT_CODE_BATCH_PARTIAL_FAILURE: i32 = 11;
const EXIT_CODE_KEYRING: i32 = 12;
const EXIT_CODE_TLS: i32 = 13;
const EXIT_CODE_COLLISION: i32 = 14;
const EXIT_CODE_UNSUPPORTED_CAPABILITY: i32 = 15;
const EXIT_CODE_RESPONSE_TOO_LARGE: i32 = 16;

/// `status` for an [`BzrError::UnsupportedServerCapability`] the server answered.
pub const CAPABILITY_ABSENT: &str = "absent";
/// `status` for an [`BzrError::UnsupportedServerCapability`] whose probe failed.
pub const CAPABILITY_UNDETERMINED: &str = "undetermined";

/// Bugzilla internal server error code (HTTP 500 with code 100500).
/// Used for retry logic in hybrid mode when extensions crash.
pub const BUGZILLA_INTERNAL_ERROR: i64 = 100_500;

/// Bugzilla `Bug.get` per-bug fault codes.
/// 100: Invalid Bug Alias  ·  101: Invalid Bug ID  ·  102: Access Denied
/// Reference: <https://bugzilla.readthedocs.io/en/latest/api/core/v1/bug.html>
const BUG_GET_PER_RESOURCE_CODES: &[i64] = &[100, 101, 102];

/// Walk a `std::error::Error` source chain into a single string.
///
/// reqwest's `Display` only shows the error kind and URL, omitting the
/// underlying cause. This helper concatenates the full chain so callers
/// get actionable messages like "error sending request …: invalid peer
/// certificate: `UnknownIssuer`".
pub(crate) fn format_error_chain(err: &dyn std::error::Error) -> String {
    let mut full = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        full.push_str(": ");
        full.push_str(&cause.to_string());
        source = cause.source();
    }
    full
}

/// Format a reqwest error for display: redact logins, server URL queries and API keys, and add TLS hints.
fn format_http_error(err: &reqwest::Error) -> String {
    let mut chain = format_error_chain(err);
    if let Some(url) = err.url() {
        chain = chain.replace(url.as_str(), &crate::server_url::request_display(url));
    }
    let mut msg = crate::http::diagnostic_text(&chain).to_string();
    if crate::tls::is_connect_tls_error(err.is_connect(), &chain) {
        msg.push_str(crate::tls::TLS_HINT);
    }
    msg
}

impl BzrError {
    pub fn config(msg: impl fmt::Display) -> Self {
        BzrError::Config(msg.to_string())
    }

    /// Build an input-validation error with no structured attribution.
    ///
    /// Takes an owned `String` (every call site already builds one via
    /// `format!`, `.to_string()`, or `.into()`), so the offending value is not
    /// decomposed. Use [`Self::input_field`] when the field and value are known.
    pub fn input(message: String) -> Self {
        BzrError::InputValidation {
            message,
            field: None,
            value: None,
        }
    }

    /// Build an input-validation error that names the offending `field` and,
    /// when known, the rejected `value`. These surface as the `field` / `value`
    /// keys in `--json` / `--output ndjson` error output so an agent can branch
    /// on the attribution instead of parsing `message`.
    pub fn input_field(message: String, field: impl Into<String>, value: Option<String>) -> Self {
        BzrError::InputValidation {
            message,
            field: Some(field.into()),
            value,
        }
    }

    /// Whether existing Hybrid policy permits a fallback to another protocol.
    /// Domain causes such as `Auth`, `NotFound` and `Config` stay false even when
    /// HTTP context supplies transient evidence for whole-command recovery.
    pub fn is_transport_failure(&self) -> bool {
        matches!(
            self.underlying(),
            BzrError::Http(_)
                | BzrError::HttpStatus { .. }
                | BzrError::XmlRpc(_)
                | BzrError::XmlRpcFallback { .. }
        )
    }

    /// Returns true for per-resource errors that may be suppressed
    /// under `bzr bug view --permissive` (one inaccessible bug among
    /// many). Session-level failures (transport, auth, security,
    /// uncategorized server faults) always bail.
    pub fn is_permissive_bug_view_error(&self) -> bool {
        match self.underlying() {
            BzrError::NotFound { .. } => true,
            BzrError::Api { code, .. } => BUG_GET_PER_RESOURCE_CODES.contains(code),
            _ => false,
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self.underlying() {
            BzrError::Config(_) | BzrError::TomlSerialize(_) => EXIT_CODE_CONFIG,
            BzrError::Api { .. }
            | BzrError::XmlRpc(_)
            | BzrError::XmlRpcFault { .. }
            | BzrError::XmlRpcFallback { .. } => EXIT_CODE_API,
            BzrError::BugUpdate { source, .. } | BzrError::HttpResponse { source, .. } => {
                source.exit_code()
            }
            BzrError::Http(_) | BzrError::HttpStatus { .. } => EXIT_CODE_HTTP,
            BzrError::Io(_) => EXIT_CODE_IO,
            BzrError::NotFound { .. } => EXIT_CODE_NOT_FOUND,
            BzrError::InputValidation { .. } => EXIT_CODE_INPUT,
            BzrError::Deserialize(_) => EXIT_CODE_DESERIALIZE,
            BzrError::Auth(_) => EXIT_CODE_AUTH,
            BzrError::DataIntegrity(_) => EXIT_CODE_DATA_INTEGRITY,
            BzrError::BatchPartialFailure { .. } => EXIT_CODE_BATCH_PARTIAL_FAILURE,
            BzrError::Keyring(_) => EXIT_CODE_KEYRING,
            BzrError::PinMismatch { .. } | BzrError::IssuerChanged { .. } => EXIT_CODE_TLS,
            BzrError::MidAirCollision { .. } => EXIT_CODE_COLLISION,
            BzrError::UnsupportedServerCapability { .. } => EXIT_CODE_UNSUPPORTED_CAPABILITY,
            BzrError::ResponseTooLarge { .. } => EXIT_CODE_RESPONSE_TOO_LARGE,
        }
    }

    pub fn error_type(&self) -> &'static str {
        match self.underlying() {
            BzrError::Config(_) | BzrError::TomlSerialize(_) => ERROR_TYPE_CONFIG,
            BzrError::Api { .. }
            | BzrError::XmlRpc(_)
            | BzrError::XmlRpcFault { .. }
            | BzrError::XmlRpcFallback { .. } => ERROR_TYPE_API,
            BzrError::BugUpdate { source, .. } | BzrError::HttpResponse { source, .. } => {
                source.error_type()
            }
            BzrError::Http(_) | BzrError::HttpStatus { .. } => ERROR_TYPE_HTTP,
            BzrError::Io(_) => ERROR_TYPE_IO,
            BzrError::NotFound { .. } => ERROR_TYPE_NOT_FOUND,
            BzrError::InputValidation { .. } => ERROR_TYPE_INPUT,
            BzrError::Deserialize(_) => ERROR_TYPE_DESERIALIZE,
            BzrError::Auth(_) => ERROR_TYPE_AUTH,
            BzrError::DataIntegrity(_) => ERROR_TYPE_DATA_INTEGRITY,
            BzrError::BatchPartialFailure { .. } => ERROR_TYPE_BATCH_PARTIAL_FAILURE,
            BzrError::Keyring(_) => ERROR_TYPE_KEYRING,
            BzrError::PinMismatch { .. } | BzrError::IssuerChanged { .. } => ERROR_TYPE_TLS,
            BzrError::MidAirCollision { .. } => ERROR_TYPE_COLLISION,
            BzrError::UnsupportedServerCapability { .. } => ERROR_TYPE_UNSUPPORTED_CAPABILITY,
            BzrError::ResponseTooLarge { .. } => ERROR_TYPE_RESPONSE_TOO_LARGE,
        }
    }

    /// Variant-specific structured keys for the `--json` / `--output ndjson`
    /// error object, beyond the universal `type` / `message` / `exit_code`.
    ///
    /// Lets an agent branch on the offending field, the not-found identifier, or
    /// the mid-air-collision retry tokens instead of pattern-matching `message`.
    /// Includes `transient` and conservative `retryable: false` guidance. Dispatch
    /// alone can supply whole-command replay proof. These additive detail keys
    /// are OPTIONAL in `schemas/error.json`; this method must never
    /// emit the reserved `type` / `message` / `exit_code` keys (the formatter
    /// writes those last). `BatchPartialFailure` reports only summary counts — the
    /// per-element `failed[]` array is published on stdout in the command's result
    /// body (see ADR-0014), not duplicated here.
    pub fn structured_detail(&self) -> serde_json::Map<String, serde_json::Value> {
        if let Self::BugUpdate { id, source, .. } = self {
            let mut detail = source.structured_detail();
            let update = crate::types::bug::UpdateRecord::unconfirmed(*id, self);
            detail.insert("updates".into(), serde_json::json!([update]));
            return detail;
        }
        let mut map =
            if let Self::HttpResponse { source, .. } | Self::XmlRpcFallback { source, .. } = self {
                source.structured_detail()
            } else {
                self.variant_detail()
            };
        if let Self::HttpResponse {
            status,
            retry_after_secs,
            ..
        } = self
        {
            map.insert("status".into(), (*status).into());
            if let Some(seconds) = retry_after_secs.filter(|_| *status == 429 || *status == 503) {
                map.insert("retry_after_secs".into(), seconds.into());
            }
        }
        if let Some(kind) = self.http_kind() {
            map.insert("kind".into(), kind.as_str().into());
        }
        map.insert("transient".into(), self.is_transient().into());
        map.insert("retryable".into(), false.into());
        map
    }

    fn variant_detail(&self) -> serde_json::Map<String, serde_json::Value> {
        use serde_json::Value;
        let mut map = serde_json::Map::new();
        match self {
            BzrError::InputValidation { field, value, .. } => {
                if let Some(field) = field {
                    map.insert("field".into(), Value::from(field.clone()));
                }
                if let Some(value) = value {
                    map.insert("value".into(), Value::from(value.clone()));
                }
            }
            BzrError::NotFound { resource, id } => {
                map.insert("resource".into(), Value::from(*resource));
                map.insert("identifier".into(), Value::from(id.clone()));
            }
            BzrError::HttpStatus { status, .. } => {
                map.insert("status".into(), Value::from(*status));
            }
            BzrError::ResponseTooLarge {
                operation,
                limit_bytes,
                status,
            } => {
                map.insert("operation".into(), Value::from(operation.clone()));
                map.insert("limit_bytes".into(), Value::from(*limit_bytes));
                if let Some(status) = status {
                    map.insert("status".into(), Value::from(*status));
                }
            }
            BzrError::Api { code, .. } => {
                map.insert("api_code".into(), Value::from(*code));
            }
            BzrError::BatchPartialFailure { succeeded, failed } => {
                map.insert("succeeded".into(), Value::from(*succeeded as u64));
                map.insert("failed".into(), Value::from(*failed as u64));
            }
            BzrError::UnsupportedServerCapability {
                capability, status, ..
            } => {
                map.insert("capability".into(), Value::from(capability.clone()));
                map.insert("capability_status".into(), Value::from(*status));
            }
            BzrError::MidAirCollision {
                id,
                expected,
                actual,
                evidence,
            } => {
                map.insert("evidence".into(), serde_json::json!(evidence));
                map.insert("bug_id".into(), Value::from(*id));
                map.insert("last_change_time".into(), Value::from(actual.clone()));
                map.insert("if_match_token".into(), Value::from(expected.clone()));
            }
            BzrError::PinMismatch {
                server,
                expected,
                actual,
            }
            | BzrError::IssuerChanged {
                server,
                expected_issuer: expected,
                actual_issuer: actual,
            } => {
                map.insert("server".into(), Value::from(server.clone()));
                map.insert("expected".into(), Value::from(expected.clone()));
                map.insert("actual".into(), Value::from(actual.clone()));
            }
            BzrError::XmlRpcFault { code_status, .. } => {
                map.insert("api_code".into(), (-1).into());
                map.insert("api_code_status".into(), code_status.as_str().into());
            }
            BzrError::BugUpdate { source, .. }
            | BzrError::HttpResponse { source, .. }
            | BzrError::XmlRpcFallback { source, .. } => {
                return source.variant_detail();
            }
            BzrError::Config(_)
            | BzrError::Http(_)
            | BzrError::Io(_)
            | BzrError::TomlSerialize(_)
            | BzrError::XmlRpc(_)
            | BzrError::Deserialize(_)
            | BzrError::Auth(_)
            | BzrError::DataIntegrity(_)
            | BzrError::Keyring(_) => {}
        }
        map
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

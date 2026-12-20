use crate::bugzilla_auth::apply_auth;
use crate::error::{BzrError, Result};
use crate::types::transport::{ApiMode, AuthMethod};

#[derive(Debug, Clone, Copy)]
enum SendErrorHandling {
    FallbackToXmlRpc,
    PropagateTlsCertificate,
    PropagateTlsVerification,
}

/// Detect server version and determine API mode.
///
/// Calls `GET /rest/version` to get the Bugzilla version string, then
/// applies thresholds to determine the best API transport.
/// Under [`SendErrorHandling::FallbackToXmlRpc`] a send failure resolves to
/// `(None, ApiMode::XmlRpc)` rather than an error, so the only `Err` this can
/// return is a refused over-limit body — which must not be swallowed, or a
/// server picks bzr's wire protocol by choosing a response size (ADR 0068).
pub(super) async fn detect_version_and_mode(
    http: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    auth_method: AuthMethod,
) -> Result<(Option<String>, ApiMode)> {
    detect_version_and_mode_inner(
        http,
        base_url,
        Some((api_key, auth_method)),
        SendErrorHandling::FallbackToXmlRpc,
        crate::http::MAX_RESPONSE_BODY_BYTES,
    )
    .await
}

/// No-input discovery preserves both certificate and classified pin refusals.
pub(super) async fn detect_version_and_mode_no_input(
    http: &reqwest::Client,
    base_url: &str,
    auth: Option<(&str, AuthMethod)>,
) -> Result<(Option<String>, ApiMode)> {
    detect_version_and_mode_inner(
        http,
        base_url,
        auth,
        SendErrorHandling::PropagateTlsVerification,
        crate::http::MAX_RESPONSE_BODY_BYTES,
    )
    .await
}

pub(super) async fn detect_version_and_mode_without_auth_checked(
    http: &reqwest::Client,
    base_url: &str,
) -> Result<(Option<String>, ApiMode)> {
    detect_version_and_mode_checked(http, base_url, None).await
}

pub(super) async fn detect_version_and_mode_checked(
    http: &reqwest::Client,
    base_url: &str,
    auth: Option<(&str, AuthMethod)>,
) -> Result<(Option<String>, ApiMode)> {
    detect_version_and_mode_inner(
        http,
        base_url,
        auth,
        SendErrorHandling::PropagateTlsCertificate,
        crate::http::MAX_RESPONSE_BODY_BYTES,
    )
    .await
}

async fn detect_version_and_mode_inner(
    http: &reqwest::Client,
    base_url: &str,
    auth: Option<(&str, AuthMethod)>,
    send_error_handling: SendErrorHandling,
    limit_bytes: u64,
) -> Result<(Option<String>, ApiMode)> {
    #[derive(serde::Deserialize)]
    struct VersionResponse {
        version: String,
    }

    let base = base_url.trim_end_matches('/');
    let url = format!("{base}/rest/version");

    let req = match auth {
        Some((api_key, auth_method)) => {
            match apply_auth(http.get(&url), base_url, api_key, auth_method) {
                Ok(r) => r,
                Err(e) => {
                    tracing::debug!("auth setup failed for version probe: {e}");
                    // Fall back to unauthenticated request — version endpoint is often public.
                    http.get(&url)
                }
            }
        }
        None => http.get(&url),
    };

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            let propagate = match send_error_handling {
                SendErrorHandling::FallbackToXmlRpc => false,
                SendErrorHandling::PropagateTlsCertificate => crate::tls::is_tls_cert_error(&e),
                SendErrorHandling::PropagateTlsVerification => {
                    crate::tls::is_tls_cert_error(&e)
                        || crate::tls::pin_failure::classify_http(&e).is_some()
                }
            };
            if propagate {
                return Err(BzrError::Http(e));
            }
            tracing::warn!("{}", version_probe_failure_message(&e));
            return Ok((None, ApiMode::XmlRpc));
        }
    };

    if !resp.status().is_success() {
        tracing::debug!(
            status = %resp.status(),
            "version endpoint not available, assuming pre-5.0"
        );
        return Ok((None, ApiMode::XmlRpc));
    }

    let body = match crate::http::read_body_within(resp, "version probe", limit_bytes).await {
        Ok(body) => body,
        // Falling back here would let the server pick the wire protocol by
        // choosing a body size.
        Err(error @ crate::http::BodyReadError::TooLarge { .. }) => {
            return Err(BzrError::from(error));
        }
        Err(crate::http::BodyReadError::Transport(_)) => {
            tracing::warn!("version response body unreadable, falling back to xmlrpc");
            return Ok((None, ApiMode::XmlRpc));
        }
    };

    let Ok(parsed) = serde_json::from_str::<VersionResponse>(&body) else {
        // Endpoint exists (200 OK) but returns non-standard body -- assume a
        // modern server with a custom extension; default to Hybrid.
        return Ok((None, ApiMode::Hybrid));
    };

    let mode = version_to_api_mode(&parsed.version);
    tracing::debug!(version = %parsed.version, %mode, "determined API mode from version");
    Ok((Some(parsed.version), mode))
}

/// Extract `(major, minor)` from a Bugzilla version string.
///
/// Version strings can be like "5.0.4", "5.1.2", "5.0.4.rh103", "5.3.3+",
/// etc. `minor` is `None` when the string has no second component, or that
/// component isn't a bare or `+`-suffixed integer (a two-part string like
/// "5.3+" reports minor via the `+`-suffix fallback; a three-part string's
/// second component is a plain integer).
pub(crate) fn parse_major_minor(version: &str) -> (Option<u32>, Option<u32>) {
    let parts: Vec<&str> = version.split('.').collect();
    let major = parts.first().and_then(|s| s.parse::<u32>().ok());
    let minor = parts
        .get(1)
        .and_then(|s| s.parse::<u32>().ok())
        .or_else(|| {
            (parts.len() == 2)
                .then(|| parts[1].strip_suffix('+'))
                .flatten()
                .and_then(|s| s.parse::<u32>().ok())
        });
    (major, minor)
}

/// Parse a Bugzilla version string and determine the API mode.
///
/// We extract major.minor and apply:
///   < 5.0 -> xmlrpc
///   >= 5.0, < 5.1 -> hybrid
///   >= 5.1 -> rest
fn version_to_api_mode(version: &str) -> ApiMode {
    let (major, minor) = parse_major_minor(version);

    match (major, minor) {
        (Some(major), _) if major < 5 => ApiMode::XmlRpc,
        (Some(5), Some(minor)) if minor < 1 => ApiMode::Hybrid,
        (Some(5), None) => ApiMode::Hybrid,
        (Some(_), _) => ApiMode::Rest,
        _ => ApiMode::Hybrid,
    }
}

/// Build the version-probe failure line, with the API key removed.
///
/// Not the raw error: `reqwest::Error`'s `Display` appends ` for url (<url>)`,
/// and this probe runs with whatever auth method detection just chose — under
/// [`AuthMethod::QueryParam`] that URL carries the API key. The caller logs this
/// at `warn`, which is the *default* filter level, so an unredacted render
/// reaches stderr with no verbosity flag at all.
///
/// Extracted so the redaction is pinned at **this** call site. The seam itself
/// is covered in `client::auth`, but the defect this closes was a call site that
/// never reached the seam, and helper coverage cannot catch that.
fn version_probe_failure_message(error: &reqwest::Error) -> String {
    crate::tls::tls_hint(
        &format!(
            "version detection failed (falling back to xmlrpc): {}",
            crate::client::auth::redacted_probe_error(error)
        ),
        error,
    )
}

#[cfg(test)]
#[path = "version_tests.rs"]
mod tests;

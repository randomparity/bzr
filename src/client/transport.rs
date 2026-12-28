//! Wire transport for [`BugzillaClient`]: applying auth to a request, the
//! REST attempt run under the shared retry policy
//! ([`crate::http::send_with_retry_budget`]), and the bounded
//! query-to-header authentication fallback on REST reads.

use reqwest::header::HeaderValue;
use reqwest::{Method, RequestBuilder};

use crate::bugzilla_auth::{AUTH_HEADER_NAME, AUTH_QUERY_PARAM};
use crate::error::{BzrError, Result};

use super::response::ErrorPreview;
use super::{BugzillaClient, PreparedAuth};

/// Replacement for an address whose path contains caller-supplied private text.
#[derive(Clone, Copy)]
struct DiagnosticLabel(&'static str);

/// What the 401 alternate-auth retry established about the original refusal.
enum AlternateAuth {
    /// The retry's response replaces the original 401.
    Replace(reqwest::Response),
    /// The retry authenticated and the server refused the request for a reason
    /// unrelated to authentication. Establishing that consumed the body, so the
    /// refusal travels as the error it will be reported as.
    Refused(BzrError),
    /// The original 401 stands: the retry proved
    /// authentication itself failed, or it said nothing that distinguishes the
    /// two.
    Original,
}

/// Bugzilla's own taxonomy of authentication failure, from
/// `Bugzilla/WebService/Constants.pm`: "Authentication errors are usually
/// 300-400", plus the historical `login_required` at 410. Every other code
/// Bugzilla maps onto HTTP 401 — 102, 106, 109, 110, 113, 115, 120, 504, 505 —
/// reports a policy refusal, including on servers that ignored the credential.
/// Keying on the band rather than an
/// enumerated list matters because `REST_STATUS_CODE_MAP` is extended at
/// runtime through the `webservice_status_code_map` hook. The band is
/// `300..=399`: 400 is Bugzilla's own `STATUS_BAD_REQUEST` and no
/// `WS_ERROR_CODE` entry uses it (ADR 0057).
fn code_proves_auth_failure(code: i64) -> bool {
    const LOGIN_REQUIRED: i64 = 410;
    (300..=399).contains(&code) || code == LOGIN_REQUIRED
}

impl BugzillaClient {
    /// Apply auth credentials to a request. Infallible because any configured
    /// API key was validated at client construction time. Anonymous clients
    /// leave the request unchanged.
    pub(super) fn apply_auth(&self, builder: RequestBuilder) -> RequestBuilder {
        match &self.auth {
            Some(PreparedAuth::Header(value)) => {
                crate::bugzilla_auth::apply_auth_to_request(builder, Some(value), None)
            }
            Some(PreparedAuth::QueryParam(key)) => {
                crate::bugzilla_auth::apply_auth_to_request(builder, None, Some(key))
            }
            Some(PreparedAuth::Bearer(value)) => {
                builder.header(reqwest::header::AUTHORIZATION, value.clone())
            }
            Some(PreparedAuth::Token(token)) => {
                crate::bugzilla_auth::apply_token_to_request(builder, token)
            }
            None => builder,
        }
    }

    /// Apply only the configured authentication method and send exactly once.
    /// The response is left untouched so a focused caller can classify its
    /// status and body without retries or alternate-auth fallback.
    pub(super) async fn send_strict_once(
        &self,
        builder: RequestBuilder,
    ) -> Result<reqwest::Response> {
        let response = self
            .apply_auth(builder)
            .send()
            .await
            .map_err(BzrError::Http)
            .map_err(|error| self.map_tls_error(error))?;
        tracing::debug!(
            url = crate::http::safe_url(response.url()).as_str(),
            status = %response.status(),
            "strict API response"
        );
        Ok(response)
    }

    /// Send with the configured auth method and ordinary transient retry policy.
    pub(super) async fn send(&self, builder: RequestBuilder) -> Result<reqwest::Response> {
        self.send_with_retries(builder, None, None, ErrorPreview::Standard)
            .await
    }

    /// [`Self::send`] with a diagnostic label replacing a private request path.
    pub(super) async fn send_with_diagnostic_label(
        &self,
        builder: RequestBuilder,
        label: Option<&'static str>,
    ) -> Result<reqwest::Response> {
        self.send_with_retries(builder, label, None, ErrorPreview::Standard)
            .await
    }

    /// A known read may change credential placement once under ADR 0139.
    pub(super) async fn send_read(&self, builder: RequestBuilder) -> Result<reqwest::Response> {
        self.send_read_with_diagnostic_label(builder, None).await
    }

    pub(super) async fn send_read_with_diagnostic_label(
        &self,
        builder: RequestBuilder,
        label: Option<&'static str>,
    ) -> Result<reqwest::Response> {
        self.send_with_retries(
            builder,
            label,
            self.alternate_read_key(),
            ErrorPreview::Standard,
        )
        .await
    }

    pub(super) fn alternate_read_key(&self) -> Option<&str> {
        match &self.auth {
            Some(PreparedAuth::QueryParam(key)) if self.rest_read_auth_alternate => {
                Some(key.as_str())
            }
            _ => None,
        }
    }

    pub(super) async fn send_with_retries(
        &self,
        builder: RequestBuilder,
        label: Option<&'static str>,
        mut alternate_key: Option<&str>,
        preview: ErrorPreview,
    ) -> Result<reqwest::Response> {
        // A write must not be replayed after 429, 5xx or a read timeout: the server
        // may have already applied it. `send_with_retry_budget` gates on `is_safe()`,
        // not `is_idempotent()`, because bzr's PUT `Bug.update` is not
        // effect-idempotent — `--work-time` is additive and `--comment` posts
        // atomically. A builder that cannot build fails before the loop.
        let (method, builder) = Self::split_method(builder, label)?;
        if !matches!(method, Method::GET | Method::HEAD) {
            alternate_key = None;
        }
        let response = crate::http::send_with_retry_budget(
            builder,
            method.is_safe(),
            self.retry_max,
            async |request| {
                self.send_raw(request, label, &mut alternate_key, preview)
                    .await
            },
            self.tls_error_policy,
        )
        .await
        .map_err(|error| self.map_tls_error(error))?;
        self.check_response_status(response, preview).await
    }

    /// The request's method, read from the one built request instead of a throwaway copy
    /// (#1033). A builder that cannot build fails here with the error its send would return.
    fn split_method(
        builder: RequestBuilder,
        label: Option<&'static str>,
    ) -> Result<(Method, RequestBuilder)> {
        let (client, request) = builder.build_split();
        let request = request.map_err(|error| without_private_url(error, label))?;
        Ok((
            request.method().clone(),
            RequestBuilder::from_parts(client, request),
        ))
    }

    /// One request attempt: send, log, and perform the 401 alternate-auth
    /// fallback. Returns the raw response without status-checking so the caller
    /// can decide whether a retryable status warrants a retry.
    async fn send_raw(
        &self,
        builder: RequestBuilder,
        label: Option<&'static str>,
        alternate_key: &mut Option<&str>,
        preview: ErrorPreview,
    ) -> Result<reqwest::Response> {
        let alternate = alternate_key.and_then(|key| builder.try_clone().map(|clone| (key, clone)));
        let resp = Self::send_once(builder, label).await?;
        tracing::debug!(
            url = Self::diagnostic_url(&resp).as_str(),
            status = %resp.status(),
            "API response"
        );
        let status = resp.status();
        if status != reqwest::StatusCode::UNAUTHORIZED {
            return Ok(resp);
        }
        let Some((key, clone)) = alternate else {
            return Ok(resp);
        };
        let body = crate::http::read_refused_body(resp, "error response").await?;
        if Self::initial_bugzilla_error_code(&body)
            .is_some_and(|code| !code_proves_auth_failure(code))
        {
            return Err(
                Self::error_from_status_body(status, &body, preview).with_http_response(
                    status.as_u16(),
                    None,
                    None,
                ),
            );
        }
        *alternate_key = None;
        match self
            .retry_with_alternate_auth(clone, key, label, preview)
            .await?
        {
            AlternateAuth::Replace(retried) => Ok(retried),
            AlternateAuth::Refused(err) => Err(err),
            AlternateAuth::Original => Err(Self::error_from_status_body(status, &body, preview)
                .with_http_response(status.as_u16(), None, None)),
        }
    }

    /// Retry an eligible refusal with header auth and classify the result.
    /// Bugzilla maps fifteen distinct error codes onto HTTP 401, so the status
    /// alone cannot say whether the retry
    /// failed to authenticate or authenticated and was then refused; only the
    /// body can (ADR 0057).
    async fn retry_with_alternate_auth(
        &self,
        clone: RequestBuilder,
        key: &str,
        label: Option<&'static str>,
        preview: ErrorPreview,
    ) -> Result<AlternateAuth> {
        tracing::debug!("401 received, retrying with alternate auth method");
        let retried = Self::send_once(self.apply_alternate_auth(clone, key)?, label).await?;
        let status = retried.status();
        tracing::debug!(
            url = Self::diagnostic_url(&retried).as_str(),
            status = %status,
            "auth fallback response"
        );
        if status != reqwest::StatusCode::UNAUTHORIZED && status != reqwest::StatusCode::FORBIDDEN {
            return Ok(AlternateAuth::Replace(retried));
        }
        // Reading the body is the only way to tell the two apart, and it
        // consumes the response — so a refusal is returned as the error it will
        // be reported as rather than as a response.
        let body = match crate::http::read_body_bounded(retried, "auth fallback").await {
            Ok(body) => body,
            Err(crate::http::BodyReadError::TooLarge { limit_bytes, .. }) => {
                tracing::warn!(
                    limit_bytes,
                    "auth fallback response body exceeds the response-body limit, \
                     returning original 401"
                );
                return Ok(AlternateAuth::Original);
            }
            // Keep the original refusal when the alternate yields no readable evidence.
            Err(crate::http::BodyReadError::Transport(_)) => {
                tracing::debug!("auth fallback response body unreadable, returning original 401");
                return Ok(AlternateAuth::Original);
            }
        };
        let code = match preview {
            #[cfg(test)]
            ErrorPreview::Collision => Self::initial_bugzilla_error_code(&body),
            ErrorPreview::Standard | ErrorPreview::BugUpdate => Self::bugzilla_error_code(&body),
        };
        match code {
            Some(code) if code_proves_auth_failure(code) => {
                tracing::debug!(code, "auth fallback also failed to authenticate");
                Ok(AlternateAuth::Original)
            }
            Some(code) => {
                tracing::debug!(
                    code,
                    "auth fallback authenticated; server refused the request"
                );
                Ok(AlternateAuth::Refused(
                    Self::error_from_status_body(status, &body, preview).with_http_response(
                        status.as_u16(),
                        None,
                        None,
                    ),
                ))
            }
            None => {
                tracing::debug!("auth fallback carried no Bugzilla error code");
                Ok(AlternateAuth::Original)
            }
        }
    }

    fn apply_alternate_auth(&self, builder: RequestBuilder, key: &str) -> Result<RequestBuilder> {
        let mut request = builder.build()?;
        let value = HeaderValue::from_str(key).map_err(|e| {
            BzrError::Config(format!("API key contains invalid header characters: {e}"))
        })?;
        strip_auth_query_param(request.url_mut());
        request.headers_mut().insert(AUTH_HEADER_NAME, value);
        Ok(RequestBuilder::from_parts(self.http.clone(), request))
    }

    async fn send_once(
        builder: RequestBuilder,
        label: Option<&'static str>,
    ) -> Result<reqwest::Response> {
        let mut response = builder
            .send()
            .await
            .map_err(|error| without_private_url(error, label))?;
        if let Some(label) = label {
            response.extensions_mut().insert(DiagnosticLabel(label));
        }
        Ok(response)
    }

    pub(super) fn diagnostic_url(response: &reqwest::Response) -> crate::http::SafeDiagnosticUrl {
        match response.extensions().get::<DiagnosticLabel>() {
            Some(label) => crate::http::SafeDiagnosticUrl::label(label.0),
            None => crate::http::safe_url(response.url()),
        }
    }
}

/// Drop the URL from a transport error whose path a diagnostic label replaces.
fn without_private_url(error: reqwest::Error, label: Option<&'static str>) -> reqwest::Error {
    if label.is_some() {
        error.without_url()
    } else {
        error
    }
}

fn strip_auth_query_param(url: &mut reqwest::Url) {
    let mut removed = false;
    let pairs = url
        .query_pairs()
        .filter_map(|(name, value)| {
            if name == AUTH_QUERY_PARAM {
                removed = true;
                None
            } else {
                Some((name.into_owned(), value.into_owned()))
            }
        })
        .collect::<Vec<_>>();

    if !removed {
        return;
    }
    if pairs.is_empty() {
        url.set_query(None);
        return;
    }

    url.query_pairs_mut()
        .clear()
        .extend_pairs(pairs.iter().map(|(name, value)| (name, value)));
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;

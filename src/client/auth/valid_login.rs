use reqwest::header::HeaderValue;
use serde::Deserialize;

use crate::bugzilla_auth::{AUTH_HEADER_NAME, AUTH_QUERY_PARAM};
use crate::client::PreparedAuth;
use crate::error::BzrError;
use crate::types::deserialization::JsonObject;
use crate::types::transport::AuthMethod;

use super::{MalformedProbeResponse, ProbeFailures, ProbeOutcome, ProbeStop, ServerFailure};

#[derive(Deserialize)]
struct ValidLoginResponse {
    result: ValidLoginResult,
}

/// Bugzilla returns `{"result": true}` (bool) or `{"result": 1}` (integer)
/// depending on version. Accept both.
#[derive(Deserialize, PartialEq, Eq)]
#[serde(try_from = "serde_json::Value")]
enum ValidLoginResult {
    Answer(bool),
    UnexpectedNumber,
}

impl ValidLoginResult {
    fn is_valid(&self) -> bool {
        *self == Self::Answer(true)
    }
}

impl TryFrom<serde_json::Value> for ValidLoginResult {
    type Error = String;

    fn try_from(v: serde_json::Value) -> std::result::Result<Self, Self::Error> {
        match v {
            serde_json::Value::Bool(b) => Ok(Self::Answer(b)),
            serde_json::Value::Number(n) => Ok(match n.as_u64() {
                Some(1) => Self::Answer(true),
                Some(0) => Self::Answer(false),
                Some(_) | None => Self::UnexpectedNumber,
            }),
            other => Err(format!("expected bool or integer, got {other}")),
        }
    }
}

pub(super) async fn detect_valid_login_auth(
    http: &reqwest::Client,
    base: &str,
    credential: (&str, &HeaderValue),
    login: &str,
    failures: &mut ProbeFailures,
) -> std::result::Result<Option<AuthMethod>, ProbeStop> {
    let (api_key, key_header) = credential;
    let url = crate::server_url::rest(base, "valid_login");

    let probes: [(_, _, _); 2] = [
        // Probe: header-based auth
        (vec![("login", login)], Some(key_header), AuthMethod::Header),
        // Probe: query-param auth
        (
            vec![("login", login), (AUTH_QUERY_PARAM, api_key)],
            None,
            AuthMethod::QueryParam,
        ),
    ];

    for (query, header, method) in &probes {
        let mut req = http.get(&url).query(query);
        if let Some(hdr) = *header {
            req = req.header(AUTH_HEADER_NAME, hdr.clone());
        }
        let outcome = probe_valid_login(req, *method, crate::http::MAX_RESPONSE_BODY_BYTES).await;
        failures.valid_login_missing |= matches!(outcome, ProbeOutcome::NotFound);
        if let Some(method) = failures.record(*method, outcome)? {
            return Ok(Some(method));
        }
    }

    tracing::debug!("valid_login probes both failed");
    Ok(None)
}

/// Prove the configured credential with exactly its current auth method.
///
/// This is deliberately separate from auth detection: it sends one request,
/// never tries the alternate method, and distinguishes server failures from
/// authentication failures per ADR 0311.
pub(in crate::client) async fn prove_valid_login_current_method(
    http: &reqwest::Client,
    base: &str,
    login: &str,
    auth: &PreparedAuth,
) -> crate::error::Result<()> {
    let url = crate::server_url::rest(base, "valid_login");
    let request = http.get(url).query(&[("login", login)]);
    let request = match auth {
        PreparedAuth::Header(key) => request.header(AUTH_HEADER_NAME, key.clone()),
        PreparedAuth::QueryParam(key) => request.query(&[(AUTH_QUERY_PARAM, key)]),
        PreparedAuth::Bearer(key) => request.header(reqwest::header::AUTHORIZATION, key.clone()),
        PreparedAuth::Token(token) => {
            request.query(&[(crate::bugzilla_auth::TOKEN_QUERY_PARAM, token)])
        }
    };
    let response = request.send().await?;
    let status = response.status();
    if !status.is_success() {
        let error = if crate::http::is_retryable_status(status.as_u16()) {
            BzrError::HttpStatus {
                status: status.as_u16(),
                body: "rest/valid_login failed during credential proof".to_owned(),
            }
        } else {
            BzrError::Auth(format!(
                "current credentials received unexpected HTTP status {status} from rest/valid_login"
            ))
        };
        return Err(error.with_http_response(
            status.as_u16(),
            crate::http::retry_after_secs(&response),
            None,
        ));
    }

    let body = crate::http::read_body_bytes_within(
        response,
        "rest/valid_login",
        crate::http::MAX_RESPONSE_BODY_BYTES,
    )
    .await?;
    let value: serde_json::Value = serde_json::from_slice(&body).map_err(|error| {
        BzrError::Auth(format!(
            "current credentials received invalid response from rest/valid_login: {error}"
        ))
    })?;
    if value.get("error").is_some() {
        return Err(BzrError::Auth(
            "current credentials received invalid response from rest/valid_login: top-level error"
                .to_owned(),
        ));
    }
    let JsonObject(parsed): JsonObject<ValidLoginResponse> = serde_json::from_slice(&body)
        .map_err(|error| {
            BzrError::Auth(format!(
                "current credentials received invalid response from rest/valid_login: {error}"
            ))
        })?;
    if parsed.result.is_valid() {
        Ok(())
    } else {
        Err(BzrError::Auth(
            "current credentials did not confirm via rest/valid_login".to_owned(),
        ))
    }
}

async fn probe_valid_login(
    request: reqwest::RequestBuilder,
    method: AuthMethod,
    limit_bytes: u64,
) -> ProbeOutcome {
    let resp = match request.send().await {
        Ok(r) => r,
        Err(e) => {
            super::log_probe_send_error("valid_login", method, &e);
            return ProbeOutcome::NetworkError(e, None);
        }
    };
    let status = resp.status();
    if !status.is_success() {
        tracing::debug!(%status, %method, "valid_login probe failed");
        if status == reqwest::StatusCode::NOT_FOUND {
            return ProbeOutcome::NotFound;
        }
        return ServerFailure::from_response("valid_login", &resp)
            .map_or(ProbeOutcome::AuthRejected, ProbeOutcome::ServerFailure);
    }
    let bytes =
        match crate::http::read_body_bytes_within(resp, "valid_login probe", limit_bytes).await {
            Ok(t) => t,
            Err(error @ crate::http::BodyReadError::TooLarge { .. }) => {
                tracing::warn!(
                    limit_bytes,
                    "valid_login response body exceeds the response-body limit"
                );
                return ProbeOutcome::ProbeRefused(crate::error::BzrError::from(error));
            }
            Err(crate::http::BodyReadError::Transport(e)) => {
                tracing::warn!(
                    error = super::redacted_probe_error(&e).as_str(),
                    "valid_login response read error"
                );
                return ProbeOutcome::NetworkError(e, None);
            }
        };
    let body_text = String::from_utf8_lossy(&bytes);
    tracing::trace!(
        probe = "valid_login",
        %method,
        body = crate::http::redacted_body_excerpt(&body_text, super::AUTH_PROBE_BODY_TRACE_MAX_BYTES).as_str(),
        "auth probe response"
    );
    let parsed: ValidLoginResponse = match serde_json::from_str(&body_text) {
        Ok(p) => p,
        Err(error) => {
            return ProbeOutcome::MalformedResponse(MalformedProbeResponse::new(
                "valid_login",
                method,
                error,
            ));
        }
    };
    if parsed.result.is_valid() {
        return ProbeOutcome::Authenticated(method);
    }
    let std::borrow::Cow::Borrowed(text) = body_text else {
        return ProbeOutcome::UnconfirmedRejection;
    };
    if parsed.result == ValidLoginResult::UnexpectedNumber || !text.trim_start().starts_with('{') {
        return ProbeOutcome::UnconfirmedRejection;
    }
    tracing::debug!(%method, "valid_login returned false");
    ProbeOutcome::AuthRejected
}

/// A verification leg's response, reduced to what the decision needs.
///
/// A leg's status gates it but is never folded into the compared value: doing so
/// would make each status guard unfalsifiable, since a leg the guard rejects
/// would compare unequal anyway. The anonymous re-check compares status class
/// separately, against the first anonymous observation. See ADR 0056.
struct ProbeLeg {
    status: reqwest::StatusCode,
    body: ProbeBody,
}

/// A leg's body, compared as a parsed JSON value rather than as bytes.
///
/// Bugzilla randomises JSON object key order per response (measured on the
/// project's `bz50` image: three identical authenticated requests returned three
/// different byte sequences and one identical value), so a byte comparison would
/// find two identical records unequal and leave the probe permanently negative.
/// A body that is not JSON is compared as raw text and never equals a parsed one.
#[derive(PartialEq)]
enum ProbeBody {
    Json(serde_json::Value),
    Text(String),
}

impl ProbeBody {
    /// Bugzilla returns some errors inside an HTTP 200 -- see
    /// `crate::client::response`'s `check_bugzilla_200_error`, whose own doc
    /// comment names IBM LTC Bugzilla, the server class this fallback exists
    /// for. Two credentialed legs carrying the same 200 error would otherwise
    /// read as agreement. This test is deliberately broader than that helper's,
    /// which also requires the absence of real data: the helper must not discard
    /// a result the user asked for, while this only decides whether to trust a
    /// leg, and the safe answer to an ambiguous leg is no.
    fn carries_error(&self) -> bool {
        let Self::Json(value) = self else {
            return false;
        };
        value.get("error").is_some_and(|error| {
            !matches!(
                error,
                serde_json::Value::Bool(false) | serde_json::Value::Null
            )
        })
    }
}

impl ProbeLeg {
    /// Whether a *credentialed* leg shows the server accepted the credential.
    ///
    /// Only the header and query-parameter legs are held to this: their job is to
    /// stand in for the authenticated response, so a refusal -- by status, or by
    /// a Bugzilla error delivered inside a 200 -- disqualifies them. The
    /// anonymous leg is deliberately exempt: Bugzilla answers an anonymous caller
    /// with a status *and* an error body together (issue #713 measured `401` with
    /// `code 410`), and that refusal is the discrimination the probe is looking
    /// for, not a reason to discard the leg. See ADR 0056.
    ///
    /// The body must also have parsed as JSON. Bugzilla's REST API answers
    /// `rest/user` with JSON, so this rejects nothing legitimate, and it closes
    /// the mirror of the case the anonymous re-check guards: a middlebox that
    /// challenges any credential-bearing request with a stable `200` **HTML**
    /// interstitial answers both credentialed legs identically while passing the
    /// anonymous request through, which would otherwise satisfy every condition
    /// for confirming header auth on a server that honoured neither credential.
    ///
    /// A *JSON-shaped* interstitial still passes this gate. That residual is
    /// accepted rather than chased: distinguishing it would mean asserting a
    /// body shape, and ADR 0056 rejects hard-coding what the server's record
    /// looks like as the same class of mistake this whole probe replaces. Its
    /// consequence is bounded — on a server that honoured neither credential,
    /// both methods are equally wrong, so the selection is wrong-but-equivalent
    /// rather than a privilege change.
    fn credential_accepted(&self) -> bool {
        matches!(self.body, ProbeBody::Json(_))
            && self.status.is_success()
            && !self.body.carries_error()
    }
}

/// Whether a leg's status says anything about authentication at all.
///
/// A success does. So does `401`/`403`, which is why the anonymous leg keeps
/// them. Everything else -- `5xx`, `404`, a redirect -- is a response the server
/// would have given whatever credential it was shown.
fn leg_status_is_conclusive(status: reqwest::StatusCode) -> bool {
    status.is_success()
        || status == reqwest::StatusCode::UNAUTHORIZED
        || status == reqwest::StatusCode::FORBIDDEN
}

/// Tail of every decline message. Keeping query-parameter auth is the correct
/// outcome, but it has a cost the operator should be able to see, and all three
/// declines owe them the same sentence.
const KEEPING_QUERY_PARAM: &str = "keeping query-parameter auth -- the API key travels in \
     request URLs and so reaches the server's access log";

/// Verify that the server actually honours `X-BUGZILLA-API-KEY`, rather than
/// answering the probe the same way it answers an anonymous caller.
///
/// Some servers (e.g. IBM LTC Bugzilla) report header auth as unsupported via
/// `valid_login` but accept it on real API endpoints. Confirming that needs
/// evidence the header changed the response, so this compares three
/// `rest/user?names=<login>` responses: with the header, with no credentials,
/// and with the query parameter `valid_login` already proved. Header auth is
/// confirmed only when the credentialed legs succeed, the header response
/// differs from the anonymous one, and it matches the query-parameter one. Every
/// other ordinary outcome -- including every inconclusive one -- returns `false`, leaving
/// the caller on the method `valid_login` proved. See ADR 0056.
pub(super) async fn verify_header_auth_via_rest(
    http: &reqwest::Client,
    base: &str,
    credential: (&str, &HeaderValue),
    login: &str,
    tls_error_policy: crate::tls::TlsErrorPolicy,
) -> crate::error::Result<bool> {
    let (api_key, key_header) = credential;
    let url = crate::server_url::rest(base, "user");
    // Built once so the re-check below is the same request as the first
    // anonymous leg by construction: if the two ever drifted apart, the re-check
    // would be comparing different requests and would prove nothing.
    let anonymous_request = || http.get(&url).query(&[("names", login)]);

    let Some(header_leg) = read_probe_leg(
        http.get(&url)
            .query(&[("names", login)])
            .header(AUTH_HEADER_NAME, key_header.clone()),
        "header",
        crate::http::MAX_RESPONSE_BODY_BYTES,
        tls_error_policy,
    )
    .await?
    else {
        return Ok(false);
    };
    if !header_leg.credential_accepted() {
        tracing::debug!(status = %header_leg.status, "header auth probe: header leg refused");
        return Ok(false);
    }

    let Some(anonymous_leg) = read_probe_leg(
        anonymous_request(),
        "anonymous",
        crate::http::MAX_RESPONSE_BODY_BYTES,
        tls_error_policy,
    )
    .await?
    else {
        return Ok(false);
    };
    if anonymous_leg.body == header_leg.body {
        tracing::info!(
            "header auth probe on rest/user matched the anonymous response; \
             the header changed nothing, so {KEEPING_QUERY_PARAM}"
        );
        return Ok(false);
    }

    let Some(query_leg) = read_probe_leg(
        http.get(&url)
            .query(&[("names", login), (AUTH_QUERY_PARAM, api_key)]),
        "query-param",
        crate::http::MAX_RESPONSE_BODY_BYTES,
        tls_error_policy,
    )
    .await?
    else {
        return Ok(false);
    };
    if !query_leg.credential_accepted() {
        tracing::debug!(status = %query_leg.status, "header auth probe: query-param leg refused");
        return Ok(false);
    }

    if query_leg.body != header_leg.body {
        tracing::info!(
            "header auth probe on rest/user matched neither the anonymous nor the \
             authenticated response, so {KEEPING_QUERY_PARAM}"
        );
        return Ok(false);
    }

    // The anonymous leg is a single observation, and the whole differential rests
    // on it: reaching here means it differed from the header leg. That difference
    // is only evidence about auth if it repeats. A rate limiter or WAF answering
    // the second request of a burst differently -- a `401`, a `200` HTML
    // interstitial, a `200` Bugzilla error -- produces the same inequality, and on
    // a server that ignores the header and does not discriminate at this endpoint
    // the query-parameter leg then matches the header leg, so one anomaly would
    // confirm header auth. Re-observe before confirming; a server that genuinely
    // discriminates answers an anonymous caller the same way twice. One extra
    // request, only on the path that is about to return `true`.
    let Some(recheck) = read_probe_leg(
        anonymous_request(),
        "anonymous re-check",
        crate::http::MAX_RESPONSE_BODY_BYTES,
        tls_error_policy,
    )
    .await?
    else {
        return Ok(false);
    };
    if recheck.status.is_success() != anonymous_leg.status.is_success()
        || recheck.body != anonymous_leg.body
    {
        tracing::info!(
            "header auth probe on rest/user saw the anonymous response change between \
             requests, so the difference was transient rather than authentication; \
             {KEEPING_QUERY_PARAM}"
        );
        return Ok(false);
    }

    tracing::debug!("header auth probe on rest/user matched the authenticated response");
    Ok(true)
}

/// Send one verification leg and reduce it to a [`ProbeLeg`]. `None` means the
/// leg said nothing about authentication at all -- a transport failure, an
/// unreadable body, or an inconclusive status -- which every caller treats as
/// "not confirmed". Whether a leg's *content* is trustworthy is the caller's
/// question, and it differs by leg: see [`ProbeLeg::credential_accepted`].
async fn read_probe_leg(
    request: reqwest::RequestBuilder,
    leg: &'static str,
    limit_bytes: u64,
    tls_error_policy: crate::tls::TlsErrorPolicy,
) -> crate::error::Result<Option<ProbeLeg>> {
    let response = match request.send().await {
        Ok(response) => response,
        Err(error) => {
            if tls_error_policy.blocks_http_recovery(&error) {
                return Err(BzrError::Http(error));
            }
            // Never format the error verbatim: the query-parameter leg's URL
            // carries the API key and reqwest appends it to the message.
            tracing::debug!(
                "header auth {leg} probe request failed: {}",
                super::redacted_probe_error(&error)
            );
            return Ok(None);
        }
    };
    let status = response.status();
    if !leg_status_is_conclusive(status) {
        tracing::debug!(%status, %leg, "header auth probe leg returned an inconclusive status");
        return Ok(None);
    }
    let body = match crate::http::read_body_within(response, "header auth probe", limit_bytes).await
    {
        Ok(body) => parse_probe_body(&body),
        Err(crate::http::BodyReadError::TooLarge { limit_bytes, .. }) => {
            tracing::debug!(
                limit_bytes,
                "header auth {leg} probe response exceeds the response-body limit"
            );
            return Ok(None);
        }
        Err(crate::http::BodyReadError::Transport(error)) => {
            tracing::debug!(
                "header auth {leg} probe response read failed: {}",
                super::redacted_probe_error(&error)
            );
            return Ok(None);
        }
    };
    Ok(Some(ProbeLeg { status, body }))
}

fn parse_probe_body(body: &str) -> ProbeBody {
    serde_json::from_str::<serde_json::Value>(body)
        .map_or_else(|_| ProbeBody::Text(body.to_owned()), ProbeBody::Json)
}

#[cfg(test)]
#[path = "valid_login_tests.rs"]
mod tests;

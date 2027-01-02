use reqwest::header::HeaderValue;
use serde::Deserialize;

use crate::bugzilla_auth::{AUTH_HEADER_NAME, AUTH_QUERY_PARAM};
use crate::types::deserialization::u64_from_number_or_string;
use crate::types::transport::AuthMethod;

use super::{MalformedProbeResponse, ProbeFailures, ProbeOutcome, ProbeStop, ServerFailure};

#[derive(Deserialize)]
struct WhoamiProbeResponse {
    #[serde(deserialize_with = "deserialize_whoami_probe_id")]
    id: u64,
}

fn deserialize_whoami_probe_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<u64, D::Error> {
    u64_from_number_or_string(
        deserializer,
        "an unsigned integer or decimal numeric string whoami ID",
        "expected an unsigned integer whoami ID",
    )
}

pub(super) async fn detect_whoami_auth(
    http: &reqwest::Client,
    base: &str,
    credential: (&str, &HeaderValue),
    limit_bytes: u64,
    failures: &mut ProbeFailures,
) -> std::result::Result<Option<AuthMethod>, ProbeStop> {
    let (api_key, key_header) = credential;
    let url = crate::server_url::rest(base, "whoami");
    for method in [AuthMethod::Header, AuthMethod::QueryParam] {
        let request = match method {
            AuthMethod::Header => http.get(&url).header(AUTH_HEADER_NAME, key_header.clone()),
            AuthMethod::QueryParam => http.get(&url).query(&[(AUTH_QUERY_PARAM, api_key)]),
        };
        let outcome = probe_whoami(request, method, limit_bytes).await;
        failures.whoami_missing = matches!(outcome, ProbeOutcome::NotFound);
        if let Some(method) = failures.record(method, outcome)? {
            return Ok(Some(method));
        }
        if failures.whoami_missing {
            break;
        }
    }
    Ok(None)
}

async fn probe_whoami(
    request: reqwest::RequestBuilder,
    method: AuthMethod,
    limit_bytes: u64,
) -> ProbeOutcome {
    let resp = match request.send().await {
        Ok(r) => r,
        Err(e) => {
            super::log_probe_send_error("whoami", method, &e);
            return ProbeOutcome::NetworkError(e, None);
        }
    };

    let status = resp.status();
    let server_failure = ServerFailure::from_response("whoami", &resp);
    let bytes = match crate::http::read_body_bytes_within(resp, "whoami probe", limit_bytes).await {
        Ok(body) => body,
        Err(error @ crate::http::BodyReadError::TooLarge { .. }) => {
            tracing::warn!(
                limit_bytes,
                "whoami response body exceeds the response-body limit"
            );
            return ProbeOutcome::ProbeRefused(crate::error::BzrError::from(error));
        }
        Err(crate::http::BodyReadError::Transport(e)) => {
            tracing::warn!(
                error = super::redacted_probe_error(&e).as_str(),
                "whoami response read error"
            );
            return ProbeOutcome::NetworkError(e, server_failure);
        }
    };
    let body = String::from_utf8_lossy(&bytes);
    tracing::trace!(
        probe = "whoami",
        %method,
        %status,
        body = crate::http::redacted_body_excerpt(&body, super::AUTH_PROBE_BODY_TRACE_MAX_BYTES).as_str(),
        "auth probe response"
    );
    if status.is_success() {
        match serde_json::from_str::<WhoamiProbeResponse>(&body) {
            Ok(parsed) if parsed.id > 0 => {
                return ProbeOutcome::Authenticated(method);
            }
            // Only an intact object establishes refusal. Serde accepts positional
            // arrays and lossy decoding can hide damage outside the ID field.
            Ok(_) => {
                let std::borrow::Cow::Borrowed(text) = body else {
                    return ProbeOutcome::UnconfirmedRejection;
                };
                if !text.trim_start().starts_with('{') {
                    return ProbeOutcome::UnconfirmedRejection;
                }
                return ProbeOutcome::AuthRejected;
            }
            Err(error) => {
                // 200 OK but body is not valid whoami JSON — server is behaving unexpectedly.
                tracing::debug!(%method, "whoami returned 200 but body is not valid whoami JSON");
                return ProbeOutcome::MalformedResponse(MalformedProbeResponse::new(
                    "whoami", method, error,
                ));
            }
        }
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        tracing::debug!("rest/whoami not available on this server");
        return ProbeOutcome::NotFound;
    }
    tracing::debug!(%status, %method, "whoami auth probe failed");
    server_failure.map_or(ProbeOutcome::AuthRejected, ProbeOutcome::ServerFailure)
}

#[cfg(test)]
#[path = "whoami_tests.rs"]
mod tests;

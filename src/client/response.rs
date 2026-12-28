//! Response-body handling for [`BugzillaClient`]: JSON parsing, Bugzilla
//! HTTP-200 error classification, multi-envelope tolerance, and redacted
//! body previews for diagnostics.

mod update;
pub(crate) use update::strict_json;

use serde::{Deserialize, Deserializer};

use crate::error::{BzrError, Result};
use crate::types::bug::{deserialize_optional_string_list, UpdateReceipt, UpdateRecord};
use crate::types::{BugAdjacencyBug, BugAdjacencyError};

use super::BugzillaClient;
use crate::types::deserialization::JsonObject;

#[derive(Clone, Copy)]
pub(super) enum ErrorPreview {
    Standard,
    BugUpdate,
    Collision,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Evidence {
    Collision,
    Undo,
}

#[derive(Deserialize)]
struct ErrorResponse {
    #[serde(default)]
    error: bool,
    #[serde(default = "default_error_code", deserialize_with = "deserialize_code")]
    code: i64,
    #[serde(default)]
    message: Option<String>,
}

impl ErrorResponse {
    fn classified_code(&self) -> Option<i64> {
        (self.error && self.code != default_error_code()).then_some(self.code)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictAdjacencyEnvelope {
    #[serde(default)]
    bugs: Vec<JsonObject<StrictAdjacencyBug>>,
    #[serde(default)]
    faults: Vec<JsonObject<StrictAdjacencyFault>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictAdjacencyBug {
    id: u64,
    #[serde(default, deserialize_with = "deserialize_optional_detail")]
    summary: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_detail")]
    status: Option<String>,
    resolution: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_detail")]
    product: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_string_list")]
    version: Option<Vec<String>>,
    #[serde(default, deserialize_with = "deserialize_optional_detail")]
    assigned_to: Option<String>,
    #[serde(
        rename = "assigned_to_detail",
        default,
        deserialize_with = "deserialize_present_object"
    )]
    _assigned_to_detail: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, deserialize_with = "deserialize_optional_detail")]
    last_change_time: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_detail")]
    target_milestone: Option<String>,
    blocks: Vec<u64>,
    depends_on: Vec<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictAdjacencyFault {
    id: serde_json::Value,
    #[serde(rename = "faultCode")]
    code: i64,
    #[serde(
        rename = "faultString",
        default,
        deserialize_with = "deserialize_present_string"
    )]
    _message: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictAdjacencyResourceError {
    error: bool,
    #[serde(deserialize_with = "deserialize_strict_resource_code")]
    code: i64,
    #[serde(
        rename = "message",
        default,
        deserialize_with = "deserialize_present_string"
    )]
    _message: Option<String>,
    #[serde(
        rename = "documentation",
        default,
        deserialize_with = "deserialize_present_string"
    )]
    _documentation: Option<String>,
}

fn deserialize_optional_detail<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer)
        .map(|value| value.filter(|detail| !detail.is_empty()))
}

fn deserialize_present_object<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<serde_json::Map<String, serde_json::Value>>, D::Error>
where
    D: Deserializer<'de>,
{
    serde_json::Map::<String, serde_json::Value>::deserialize(deserializer).map(Some)
}

fn deserialize_present_string<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

fn deserialize_strict_resource_code<'de, D>(deserializer: D) -> std::result::Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de;

    struct StrictResourceCodeVisitor;

    impl de::Visitor<'_> for StrictResourceCodeVisitor {
        type Value = i64;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("the integer or exact decimal string 100, 101, or 102")
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> std::result::Result<i64, E> {
            matches!(value, 100..=102)
                .then_some(value)
                .ok_or_else(|| E::custom("unsupported strict Bug.get resource code"))
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> std::result::Result<i64, E> {
            let value = i64::try_from(value).map_err(E::custom)?;
            self.visit_i64(value)
        }

        fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<i64, E> {
            match value {
                "100" => Ok(100),
                "101" => Ok(101),
                "102" => Ok(102),
                _ => Err(E::custom("unsupported strict Bug.get resource code")),
            }
        }
    }

    deserializer.deserialize_any(StrictResourceCodeVisitor)
}

fn default_error_code() -> i64 {
    -1
}

/// Bugzilla returns error codes as integers on some versions and as
/// strings on others (e.g. `"32610"` on Bugzilla 5.3). Accept both.
/// This remains specialized because signed API codes and the `-1` default
/// cannot use the shared unsigned number-or-string adapter.
fn deserialize_code<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<i64, D::Error> {
    use serde::de;

    struct CodeVisitor;

    impl de::Visitor<'_> for CodeVisitor {
        type Value = i64;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("an integer or string-encoded integer")
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<i64, E> {
            Ok(v)
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<i64, E> {
            i64::try_from(v).map_err(E::custom)
        }

        fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<i64, E> {
            v.parse::<i64>().map_err(E::custom)
        }
    }

    deserializer.deserialize_any(CodeVisitor)
}

/// Bugzilla response keys that can carry real data alongside an error
/// payload. When one of them holds actual content, the error is a
/// non-fatal server-side warning (e.g. from a Bugzilla extension) and the
/// data should be used. Presence alone is not enough — see
/// [`value_carries_data`].
const DATA_KEYS: &[&str] = &[
    "bugs",
    "comments",
    "attachments",
    "products",
    "groups",
    "users",
    "fields",
    "extensions",
    "classifications",
    "ids",
];

/// A candidate envelope extractor: the key to look for in the top-level
/// JSON object and a function that receives a borrowed `Value` and returns
/// the typed result. Used by [`BugzillaClient::try_envelopes`].
type EnvelopeCandidate<T> = (&'static str, fn(&serde_json::Value) -> Result<T>);

impl BugzillaClient {
    pub(super) async fn parse_strict_bug_adjacency_response(
        &self,
        response: reqwest::Response,
        requested: &str,
    ) -> Result<std::result::Result<BugAdjacencyBug, BugAdjacencyError>> {
        let status = response.status();
        let delay = crate::http::retry_after_secs(&response);
        let body = crate::http::read_body_bytes_within(
            response,
            "strict Bug.get",
            crate::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await
        .map_err(|error| {
            let error = BzrError::from(error);
            if status.is_success() {
                error
            } else {
                error.with_http_response(status.as_u16(), delay, None)
            }
        })?;
        if !status.is_success() {
            if status.is_client_error() {
                return std::str::from_utf8(&body)
                    .map_err(|_| {
                        BzrError::DataIntegrity("invalid UTF-8 in strict Bug.get error".into())
                    })
                    .and_then(|text| parse_strict_adjacency_resource_error(text, requested))
                    .map_err(|error| error.with_http_response(status.as_u16(), delay, None));
            }
            return Err(BzrError::HttpStatus {
                status: status.as_u16(),
                body: crate::http::bounded_response_preview(&String::from_utf8_lossy(&body)),
            }
            .with_http_response(status.as_u16(), delay, None));
        }

        let JsonObject(envelope): JsonObject<StrictAdjacencyEnvelope> =
            serde_json::from_slice(&body).map_err(|error| {
                BzrError::DataIntegrity(format!(
                    "invalid strict Bug.get response for '{requested}': {error}"
                ))
            })?;
        match (envelope.bugs.as_slice(), envelope.faults.as_slice()) {
            ([JsonObject(bug)], []) => Ok(Ok(strict_bug_to_public(bug, requested)?)),
            ([], [JsonObject(fault)]) => Ok(Err(strict_fault_to_public(fault, requested)?)),
            _ => Err(BzrError::DataIntegrity(format!(
                "strict Bug.get for '{requested}' must return exactly one bug or fault"
            ))),
        }
    }

    /// Check whether a JSON object carries real Bugzilla data alongside any
    /// error fields — i.e. a known data key whose value holds content.
    fn has_data_fields(map: &serde_json::Map<String, serde_json::Value>) -> bool {
        DATA_KEYS
            .iter()
            .any(|key| map.get(*key).is_some_and(value_carries_data))
    }

    /// Validate a mutation (PUT) response body for a 200-status error
    /// envelope. An empty body is treated as success; a non-empty body that
    /// isn't valid JSON surfaces as a deserialization error, matching the
    /// read path's strictness.
    pub(super) async fn check_mutation_response(&self, resp: reqwest::Response) -> Result<()> {
        let safe_url = crate::http::safe_url(resp.url());
        let body = crate::http::read_body_bounded(resp, "mutation response").await?;
        if body.trim().is_empty() {
            return Ok(());
        }
        Self::parse_body_to_value(&body, &safe_url)?;
        Ok(())
    }

    /// A complete envelope decides the mutation. Extracting the optional
    /// receipt must never turn an accepted write into a retryable error.
    pub(super) async fn parse_bug_update(resp: reqwest::Response, id: u64) -> Result<UpdateRecord> {
        let status = resp.status();
        let url = crate::http::safe_url(resp.url());
        let bytes = crate::http::read_body_bytes_within(
            resp,
            "mutation response",
            crate::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await?;
        let body = String::from_utf8_lossy(&bytes);
        let json = if body.trim().is_empty() {
            "null"
        } else {
            &body
        };
        let update::UpdateJson(mut value) = serde_json::from_str(json).map_err(|error| {
            BzrError::Deserialize(format!(
                "failed to parse update response: {}",
                crate::http::diagnostic_text(&error.to_string())
            ))
        })?;
        let row = value
            .get_mut("bugs")
            .and_then(serde_json::Value::as_array_mut)
            .and_then(|bugs| match bugs.as_mut_slice() {
                [bug] if bug.get("id").and_then(serde_json::Value::as_u64) == Some(id) => {
                    Some(bug.take())
                }
                _ => None,
            });
        Self::check_bugzilla_200_error(&value, url.as_str(), row.is_some()).map_err(|error| {
            // An API-shaped redirect is not proof that the server refused the update.
            if status.is_redirection() {
                error.with_http_response(status.as_u16(), None, None)
            } else {
                error
            }
        })?;
        if !status.is_success() || status == reqwest::StatusCode::ACCEPTED {
            return Ok(UpdateRecord::unknown(id));
        }
        let receipt = if let std::borrow::Cow::Borrowed(_) = body {
            row.and_then(update_receipt)
        } else {
            None
        };
        Ok(UpdateRecord::confirmed(id, receipt))
    }

    /// A missing page, a mixed failure and a successful empty page have distinct meanings.
    pub(super) async fn complete_search_response(
        resp: reqwest::Response,
    ) -> Result<Vec<crate::types::Bug>> {
        #[derive(Deserialize)]
        struct Page {
            bugs: Vec<JsonObject<crate::types::Bug>>,
            #[serde(default)]
            faults: Vec<serde::de::IgnoredAny>,
        }

        let status = resp.status();
        let body = crate::http::read_body_bytes_within(
            resp,
            "Bug.search",
            crate::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await?;
        if !status.is_success() {
            return Err(BzrError::HttpStatus {
                status: status.as_u16(),
                body: crate::http::bounded_response_preview(&String::from_utf8_lossy(&body)),
            });
        }
        let invalid = |_| BzrError::DataIntegrity("invalid Bug.search response".into());
        let JsonObject(error): JsonObject<ErrorResponse> =
            serde_json::from_slice(&body).map_err(invalid)?;
        if error.error {
            return Err(BzrError::Api {
                code: error.code,
                message: error.message.unwrap_or_else(|| "Bug.search failed".into()),
            });
        }
        let JsonObject(page): JsonObject<Page> = serde_json::from_slice(&body).map_err(invalid)?;
        if !page.faults.is_empty() {
            return Err(BzrError::DataIntegrity("Bug.search returned faults".into()));
        }
        Ok(page.bugs.into_iter().map(|row| row.0).collect())
    }

    pub(super) async fn collision_json(
        &self,
        path: &str,
        since: &str,
    ) -> Result<serde_json::Value> {
        let request = self.http.get(self.url(path)).query(&[("new_since", since)]);
        self.evidence_json(request, Evidence::Collision).await
    }

    pub(super) async fn evidence_json(
        &self,
        request: reqwest::RequestBuilder,
        purpose: Evidence,
    ) -> Result<serde_json::Value> {
        let context = match purpose {
            Evidence::Collision => "collision evidence",
            Evidence::Undo => "undo evidence",
        };
        let request = self.apply_auth(request);
        let response = self
            .send_with_retries(
                request,
                None,
                self.alternate_read_key(),
                ErrorPreview::Collision,
            )
            .await?;
        if response.status() == reqwest::StatusCode::PARTIAL_CONTENT
            || (purpose == Evidence::Undo
                && response.status().is_success()
                && response.status() != reqwest::StatusCode::OK)
        {
            return Err(BzrError::Deserialize(format!("partial {context} response"))
                .with_http_response(response.status().as_u16(), None, None));
        }
        if !response.status().is_success() {
            return Err(BzrError::HttpStatus {
                status: response.status().as_u16(),
                body: String::new(),
            });
        }
        let url = Self::diagnostic_url(&response);
        let body = crate::http::read_body_bytes_within(
            response,
            context,
            crate::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await?;
        let value = strict_json(&body)
            .map_err(|_| BzrError::Deserialize(format!("malformed {context}")))?;
        if value.get("error").is_some_and(|flag| !flag.is_boolean()) {
            return Err(BzrError::Deserialize("invalid Bugzilla error flag".into()));
        }
        // Mixed envelopes can inform a collision report but cannot authorize a write.
        let usable_data =
            purpose == Evidence::Collision && value.as_object().is_some_and(Self::has_data_fields);
        Self::check_bugzilla_200_error(&value, url.as_str(), usable_data)?;
        Ok(value)
    }

    pub(super) async fn parse_json<T: serde::de::DeserializeOwned>(
        &self,
        resp: reqwest::Response,
    ) -> Result<T> {
        let safe_url = Self::diagnostic_url(&resp);
        let body = crate::http::read_body_bounded(resp, "response body").await?;
        let value = Self::parse_body_to_value(&body, &safe_url)?;
        serde_json::from_value(value).map_err(|e| {
            BzrError::Deserialize(format!(
                "failed to deserialize response from {safe_url}: {e}\nbody preview ({} chars): {}",
                preview_char_count(&body),
                crate::http::single_line_body_preview(&body),
            ))
        })
    }

    /// Parse a response body to a generic [`serde_json::Value`].
    ///
    /// Performs the same body-read, JSON-parse, and 200-error check as
    /// [`Self::parse_json`], but stops short of typed deserialization.
    /// Used by callers that need to inspect the response envelope before
    /// committing to a concrete type (see [`Self::try_envelopes`]).
    pub(super) async fn parse_json_value(
        &self,
        resp: reqwest::Response,
    ) -> Result<serde_json::Value> {
        let safe_url = crate::http::safe_url(resp.url());
        let body = crate::http::read_body_bounded(resp, "response body").await?;
        Self::parse_body_to_value(&body, &safe_url)
    }

    pub(super) fn parse_body_to_value(
        body: &str,
        safe_url: &crate::http::SafeDiagnosticUrl,
    ) -> Result<serde_json::Value> {
        tracing::trace!(
            url = safe_url.as_str(),
            body = crate::http::redacted_body_excerpt(body, BODY_TRACE_MAX_BYTES).as_str(),
            "response body"
        );

        let value: serde_json::Value = serde_json::from_str(body).map_err(|e| {
            tracing::debug!(
                url = safe_url.as_str(),
                error = %e,
                body_preview = crate::http::redacted_body_excerpt(body, BODY_PREVIEW_MAX_BYTES).as_str(),
                "JSON deserialization failed"
            );
            BzrError::Deserialize(format!(
                "failed to parse response from {safe_url}: {e}\nbody preview ({} chars): {}",
                preview_char_count(body),
                crate::http::single_line_body_preview(body),
            ))
        })?;

        let has_data = value.as_object().is_some_and(Self::has_data_fields);
        Self::check_bugzilla_200_error(&value, safe_url.as_str(), has_data)?;
        Ok(value)
    }

    /// Detect Bugzilla error payloads that arrive with HTTP 200 status.
    ///
    /// Some servers (e.g. IBM LTC Bugzilla) include error fields alongside
    /// valid data — only treat the error as fatal when the response doesn't
    /// also carry real data (a common Bugzilla result key holding content).
    ///
    /// The data must be non-empty, not merely present: a server answering a
    /// restricted-bug lookup with an error and an empty `bugs: []` placeholder
    /// has told us only the error, and swallowing it leaves an empty result
    /// that the caller reports as "bug not found" (issue #504, ADR 0015).
    fn check_bugzilla_200_error(
        value: &serde_json::Value,
        url: &str,
        has_data: bool,
    ) -> Result<()> {
        let is_error = value
            .get("error")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if !is_error {
            return Ok(());
        }

        let error = parse_error_response_value(value, url)?;
        let code = error.code;
        let message = error.message;

        tracing::debug!(
            url,
            code,
            error_message =
                crate::http::diagnostic_text(message.as_deref().unwrap_or("unknown")).as_str(),
            has_data,
            "error payload in 200 response"
        );

        if !has_data {
            return Err(BzrError::Api {
                code,
                message: message.unwrap_or_else(|| "unknown API error".into()),
            });
        }
        tracing::warn!(url, "server returned error alongside data; using data");
        Ok(())
    }

    /// Try each envelope shape in order, returning the first that succeeds.
    ///
    /// `candidates` is a slice of `(envelope_key, extractor)` pairs. The
    /// helper inspects the parsed JSON's top-level keys: it tries the
    /// extractors whose `envelope_key` is present first, then any
    /// remaining as fallbacks. On total failure, returns the first
    /// candidate's error annotated with the list of envelopes tried and
    /// a redacted body preview built from a bounded re-serialization of the
    /// `Value` (so the user sees what shape the server actually sent).
    ///
    /// Used to tolerate response-shape variants between Bugzilla
    /// deployments — e.g. `bug/<id>/attachment` returns `bugs`-keyed on
    /// stock 5.0.x but `attachments`-keyed on some IBM-style deployments.
    pub(super) fn try_envelopes<T>(
        value: &serde_json::Value,
        candidates: &[EnvelopeCandidate<T>],
    ) -> Result<T> {
        let is_present = |key: &str| value.as_object().is_some_and(|m| m.contains_key(key));

        let mut first_error: Option<BzrError> = None;

        // First pass: try candidates whose envelope key is present.
        for (key, extractor) in candidates {
            if is_present(key) {
                match extractor(value) {
                    Ok(v) => return Ok(v),
                    Err(e) if first_error.is_none() => first_error = Some(e),
                    Err(_) => {}
                }
            }
        }

        // Second pass: try remaining candidates as fallbacks.
        for (key, extractor) in candidates {
            if !is_present(key) {
                match extractor(value) {
                    Ok(v) => return Ok(v),
                    Err(e) if first_error.is_none() => first_error = Some(e),
                    Err(_) => {}
                }
            }
        }

        let envelope_list = candidates
            .iter()
            .map(|(k, _)| *k)
            .collect::<Vec<_>>()
            .join(", ");
        let underlying =
            first_error.map_or_else(|| "no candidates provided".to_string(), |e| e.to_string());
        // Re-serialize the parsed Value so the user sees what envelope shape
        // the server actually sent — the only diagnostic available once
        // typed deserialization has failed against every known shape.
        let body_str = serialized_preview_source(value);
        let preview = crate::http::single_line_body_preview(&body_str);
        let preview_chars = preview_char_count(&body_str);
        Err(BzrError::Deserialize(format!(
            "no matching envelope (tried envelopes: {envelope_list}): {underlying}\nbody preview ({preview_chars} chars): {preview}"
        )))
    }

    pub(super) async fn check_response_status(
        &self,
        response: reqwest::Response,
        preview: ErrorPreview,
    ) -> Result<reqwest::Response> {
        let status = response.status();
        let delay = crate::http::retry_after_secs(&response);
        if crate::http::is_error_status(status) {
            let body = crate::http::read_refused_body(response, "error response").await?;
            let mut error = Self::error_from_status_body(status, &body, preview);
            // Pinned clients bypass send_raw's alternate-auth classification.
            if status == reqwest::StatusCode::UNAUTHORIZED
                && self.pinned_auth_method == Some(crate::types::transport::AuthMethod::Header)
                && Self::initial_bugzilla_error_code(&body) == Some(102)
            {
                if let (Some(super::PreparedAuth::Header(_)), BzrError::Api { message, .. }) =
                    (&self.auth, &mut error)
                {
                    message.push_str(
                        "\nHint: stock Bugzilla 5.0/5.2 servers ignore the API-key header on REST. \
                         In the server profile, change auth_method = \"header\" to \
                         auth_method = \"query_param\" and keep auth_method_source = \"pinned\".",
                    );
                }
            }
            return Err(error.with_http_response(status.as_u16(), delay, None));
        }
        Ok(response)
    }

    /// Classify an HTTP error status and its already-read body into the error
    /// bzr reports for it. Shared with the 401 alternate-auth fallback, which
    /// must consume the retried body to classify it and so cannot hand the
    /// response back to [`Self::check_response_status`] (ADR 0057).
    pub(super) fn error_from_status_body(
        status: reqwest::StatusCode,
        body: &str,
        preview: ErrorPreview,
    ) -> BzrError {
        let envelope = match preview {
            ErrorPreview::Collision => {
                serde_json::from_str::<JsonObject<ErrorResponse>>(body).map(|error| error.0)
            }
            ErrorPreview::Standard | ErrorPreview::BugUpdate => {
                serde_json::from_str::<ErrorResponse>(body)
            }
        };
        // Even a refused update can include private changes. Keep the typed error
        // and plain text diagnostics, but never preview a possible receipt object.
        let body = match preview {
            ErrorPreview::Collision => "<response omitted>",
            ErrorPreview::BugUpdate if body.contains('{') => "<bug update response omitted>",
            _ => body,
        };
        tracing::debug!(
            %status,
            body = crate::http::redacted_body_excerpt(body, BODY_PREVIEW_MAX_BYTES).as_str(),
            "API error response"
        );
        if let Ok(err) = envelope {
            if err.error {
                return BzrError::Api {
                    code: err.code,
                    message: err.message.unwrap_or_else(|| status.to_string()),
                };
            }
        }
        BzrError::HttpStatus {
            status: status.as_u16(),
            body: crate::http::bounded_response_preview(body),
        }
    }

    /// The Bugzilla error code an error body carries, or `None` when the body
    /// is not a Bugzilla error envelope (`error: true`) or carries no `code`.
    /// [`ErrorResponse`] defaults a missing `code` to [`default_error_code`],
    /// and Bugzilla emits no code of `-1`, so reading that sentinel back as
    /// `None` cannot swallow a real code. `None` means the response offered no
    /// signal about *why* it was refused.
    pub(super) fn bugzilla_error_code(body: &str) -> Option<i64> {
        let envelope: ErrorResponse = serde_json::from_str(body).ok()?;
        envelope.classified_code()
    }

    /// Only named fields in an object can classify the initial response (ADR 0123).
    pub(super) fn initial_bugzilla_error_code(body: &str) -> Option<i64> {
        let JsonObject(envelope): JsonObject<ErrorResponse> = serde_json::from_str(body).ok()?;
        envelope.classified_code()
    }
}

fn parse_strict_adjacency_resource_error(
    body: &str,
    requested: &str,
) -> Result<std::result::Result<BugAdjacencyBug, BugAdjacencyError>> {
    let JsonObject(resource): JsonObject<StrictAdjacencyResourceError> = serde_json::from_str(body)
        .map_err(|error| {
            BzrError::DataIntegrity(format!(
                "invalid strict Bug.get resource error for '{requested}': {error}"
            ))
        })?;
    if !resource.error {
        return Err(BzrError::DataIntegrity(format!(
            "strict Bug.get resource response for '{requested}' is not an error"
        )));
    }
    Ok(Err(strict_adjacency_error(resource.code, requested)?))
}

fn strict_bug_to_public(wire: &StrictAdjacencyBug, requested: &str) -> Result<BugAdjacencyBug> {
    validate_strict_identity(wire.id, requested, "bug")?;
    validate_strict_id(wire.id, "bug ID")?;
    validate_strict_ids(&wire.blocks, "blocks")?;
    validate_strict_ids(&wire.depends_on, "depends_on")?;
    let mut bug = BugAdjacencyBug {
        id: wire.id,
        summary: wire.summary.clone(),
        status: wire.status.clone(),
        resolution: wire.resolution.clone(),
        product: wire.product.clone(),
        version: wire.version.clone(),
        assigned_to: wire.assigned_to.clone(),
        last_change_time: wire.last_change_time.clone(),
        target_milestone: wire.target_milestone.clone(),
        blocks: wire.blocks.clone(),
        depends_on: wire.depends_on.clone(),
    };
    bug.canonicalize_relations();
    Ok(bug)
}

fn strict_fault_to_public(
    fault: &StrictAdjacencyFault,
    requested: &str,
) -> Result<BugAdjacencyError> {
    validate_strict_fault_identity(&fault.id, requested)?;
    strict_adjacency_error(fault.code, requested)
}

fn strict_adjacency_error(code: i64, requested: &str) -> Result<BugAdjacencyError> {
    let numeric = super::parse_adjacency_numeric(requested).is_some();
    match code {
        100 if !numeric => Ok(BugAdjacencyError::NotFoundAlias),
        101 if numeric => Ok(BugAdjacencyError::NotFoundId),
        102 => Ok(BugAdjacencyError::Inaccessible),
        _ => Err(BzrError::DataIntegrity(format!(
            "strict Bug.get returned uncorrelated fault code {code} for '{requested}'"
        ))),
    }
}

fn validate_strict_fault_identity(identity: &serde_json::Value, requested: &str) -> Result<()> {
    if let Some(requested_id) = super::parse_adjacency_numeric(requested) {
        let observed = identity.as_i64().or_else(|| {
            identity
                .as_str()
                .and_then(|value| value.parse::<i64>().ok())
        });
        if observed == Some(requested_id) {
            return Ok(());
        }
    } else if identity.as_str() == Some(requested) {
        return Ok(());
    }
    Err(BzrError::DataIntegrity(format!(
        "strict Bug.get fault identity does not match requested '{requested}'"
    )))
}

fn validate_strict_identity(id: u64, requested: &str, kind: &str) -> Result<()> {
    if let Some(requested_id) = super::parse_adjacency_numeric(requested) {
        if id != u64::try_from(requested_id).unwrap_or(u64::MAX) {
            return Err(BzrError::DataIntegrity(format!(
                "strict Bug.get {kind} ID {id} does not match requested '{requested}'"
            )));
        }
    }
    Ok(())
}

fn validate_strict_ids(ids: &[u64], field: &str) -> Result<()> {
    for id in ids {
        validate_strict_id(*id, field)?;
    }
    Ok(())
}

fn validate_strict_id(id: u64, field: &str) -> Result<()> {
    if id > u64::try_from(i64::MAX).unwrap_or(u64::MAX) {
        return Err(BzrError::DataIntegrity(format!(
            "strict Bug.get {field} exceeds the signed 64-bit range"
        )));
    }
    Ok(())
}

/// Whether a Bugzilla data key's value actually carries a result.
///
/// An empty array, an empty object, and `null` are placeholders the server
/// emits beside an error, not data. Any other scalar counts as content.
fn value_carries_data(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => false,
        serde_json::Value::Array(items) => !items.is_empty(),
        serde_json::Value::Object(map) => !map.is_empty(),
        _ => true,
    }
}

fn update_receipt(row: serde_json::Value) -> Option<UpdateReceipt> {
    let changes = row.get("changes")?.as_object()?;
    if !changes.values().all(serde_json::Value::is_object) {
        return None;
    }
    let receipt: UpdateReceipt = serde_json::from_value(row).ok()?;
    let time = &receipt.last_change_time;
    if time.len() <= 10
        || crate::validation::parse_iso8601_or_date(time, "last_change_time").is_err()
    {
        return None;
    }
    Some(receipt)
}

fn parse_error_response_value(value: &serde_json::Value, url: &str) -> Result<ErrorResponse> {
    serde_json::from_value(value.clone()).map_err(|e| {
        BzrError::Deserialize(format!(
            "failed to deserialize Bugzilla error response from {url}: {e}"
        ))
    })
}

/// Maximum length of the body excerpt embedded in deserialization errors.
/// 512 bytes is enough to capture the top-level keys of any realistic
/// Bugzilla envelope while keeping the error message human-scaled.
const BODY_PREVIEW_MAX_BYTES: usize = crate::http::DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES;

/// Maximum length of the response body logged at `trace` level. Larger than
/// [`BODY_PREVIEW_MAX_BYTES`] because trace logs are opt-in diagnostics where
/// seeing more of the payload outweighs message compactness.
const BODY_TRACE_MAX_BYTES: usize = 2048;

/// Bytes in which [`BODY_PREVIEW_MAX_BYTES`] characters always fit.
const PREVIEW_LABEL_SCAN_BYTES: usize = 4 * BODY_PREVIEW_MAX_BYTES;

/// Character count shown beside a preview: the body's length in characters,
/// capped at [`BODY_PREVIEW_MAX_BYTES`], without scanning past the cap.
fn preview_char_count(body: &str) -> usize {
    body.chars().take(BODY_PREVIEW_MAX_BYTES).count()
}

/// Serialized bytes of a `Value` that a preview of the whole serialization
/// can depend on: enough for the char label, the preview cut, and the
/// credential lookahead past that cut.
///
/// Trimming a character split at the limit loses at most three bytes. That
/// still leaves [`BODY_PREVIEW_MAX_BYTES`] whole characters, and the trimmed
/// character starts after any key or marker that ends inside the limit, so
/// no slack is needed.
fn preview_capture_limit() -> usize {
    let cut_lookahead = BODY_PREVIEW_MAX_BYTES + crate::bugzilla_auth::api_key_preview_lookahead();
    PREVIEW_LABEL_SCAN_BYTES.max(cut_lookahead)
}

/// Serialize `value` only as far as [`preview_capture_limit`] bytes.
///
/// [`crate::http::single_line_body_preview`] and [`preview_char_count`] give
/// the same result on this source as on the full serialization, without materializing a payload
/// that may be tens of MiB.
fn serialized_preview_source(value: &serde_json::Value) -> String {
    let mut capture = PreviewCapture::new(preview_capture_limit());
    match serde_json::to_writer(&mut capture, value) {
        Err(_) if !capture.full => "<value not serializable>".to_string(),
        _ => capture.into_utf8_prefix(),
    }
}

/// An `io::Write` sink that keeps the first `limit` bytes and then fails,
/// which stops the serializer walking the rest of the tree.
struct PreviewCapture {
    bytes: Vec<u8>,
    limit: usize,
    full: bool,
}

impl PreviewCapture {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(limit),
            limit,
            full: false,
        }
    }

    /// The captured bytes up to the last complete UTF-8 character.
    fn into_utf8_prefix(mut self) -> String {
        let valid_len = match std::str::from_utf8(&self.bytes) {
            Ok(text) => text.len(),
            Err(error) => error.valid_up_to(),
        };
        self.bytes.truncate(valid_len);
        String::from_utf8(self.bytes).unwrap_or_default()
    }
}

impl std::io::Write for PreviewCapture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let room = self.limit - self.bytes.len();
        if buf.len() > room {
            self.bytes.extend_from_slice(&buf[..room]);
            self.full = true;
            return Err(std::io::Error::other("diagnostic preview capture is full"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "response_tests.rs"]
mod tests;

impl BugzillaClient {
    /// A partial success or a fault beside valid data cannot establish an empty queue.
    pub(super) async fn request_evidence<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
        operation: &'static str,
    ) -> Result<T> {
        let response = self.send_strict_once(request).await?;
        let response = self
            .check_response_status(response, ErrorPreview::Standard)
            .await?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(BzrError::HttpStatus {
                status: response.status().as_u16(),
                body: format!("expected HTTP 200 for {operation}"),
            });
        }
        let body = crate::http::read_body_bytes_within(
            response,
            operation,
            crate::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await?;
        let invalid =
            || BzrError::DataIntegrity(format!("invalid {operation} response for bug requests"));
        // Ignored JSON strings can bypass UTF-8 validation in the byte deserializer.
        let body = std::str::from_utf8(&body).map_err(|_| invalid())?;
        let JsonObject(error): JsonObject<ErrorResponse> =
            serde_json::from_str(body).map_err(|_| invalid())?;
        if error.error {
            return Err(BzrError::Api {
                code: error.code,
                message: error
                    .message
                    .unwrap_or_else(|| format!("{operation} failed")),
            });
        }
        let JsonObject(value) = serde_json::from_str(body).map_err(|_| invalid())?;
        Ok(value)
    }
}

use std::collections::BTreeMap;

use crate::bugzilla_auth::AUTH_QUERY_PARAM;
use crate::error::{BzrError, Result};
use crate::xmlrpc::protocol::call::build_request;
use crate::xmlrpc::protocol::parsing::{parse_complete_response, parse_response};
use crate::xmlrpc::protocol::Value;

/// The XML-RPC methods bzr sends that only read. Every call is an HTTP POST,
/// so the method name is the only replay-safety signal: a listed method is
/// retried like a REST GET, any other only after a connect error (ADR 0153).
const READ_ONLY_METHODS: [&str; 7] = [
    "Bug.attachments",
    "Bug.comments",
    "Bug.get",
    "Bug.possible_duplicates",
    "Bug.search",
    "Bugzilla.extensions",
    "Group.get",
];

pub struct XmlRpcClient {
    http: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    retry_max: u32,
    tls_error_policy: crate::tls::TlsErrorPolicy,
    server_name: String,
}

impl XmlRpcClient {
    pub fn new(http: reqwest::Client, base_url: &str, api_key: Option<&str>) -> Self {
        XmlRpcClient {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.map(String::from),
            retry_max: 0,
            tls_error_policy: crate::tls::TlsErrorPolicy::Ordinary,
            server_name: String::new(),
        }
    }

    /// Set the transient-retry budget for non-strict calls (`--retry`).
    pub(crate) fn set_retry_max(&mut self, retry_max: u32) {
        self.retry_max = retry_max;
    }

    pub(crate) fn set_tls_error_policy(
        &mut self,
        policy: crate::tls::TlsErrorPolicy,
        server: &str,
    ) {
        self.tls_error_policy = policy;
        server.clone_into(&mut self.server_name);
    }

    // SECURITY: When configured, the request body contains Bugzilla_api_key in
    // plain text. Never log the request body. Redact response body diagnostics:
    // extensions and intermediary servers can echo request URLs or credentials.
    //
    // NOTE: XML-RPC transmits the API key in the request body (as a method
    // parameter), regardless of the REST AuthMethod detected for this server.
    // This is an inherent XML-RPC protocol constraint; there is no header-based
    // auth equivalent for XML-RPC calls.
    pub(crate) async fn call(
        &self,
        method: &str,
        params: BTreeMap<String, Value>,
    ) -> Result<Value> {
        self.call_with_status_policy(method, params, false).await
    }

    pub(crate) async fn call_strict(
        &self,
        method: &str,
        params: BTreeMap<String, Value>,
    ) -> Result<Value> {
        self.call_with_status_policy(method, params, true).await
    }

    pub(crate) async fn call_complete(
        &self,
        method: &str,
        params: BTreeMap<String, Value>,
    ) -> Result<Value> {
        let search = method == "Bug.search";
        let operation = if search {
            "Bug.search"
        } else {
            "duplicate lookup"
        };
        let resp = self.send_call(method, params, false).await?;
        if search && !resp.status().is_success() {
            return Err(BzrError::HttpStatus {
                status: resp.status().as_u16(),
                body: "unexpected status for XML-RPC Bug.search".into(),
            });
        }
        Self::read_complete_response(resp, method, operation).await
    }

    pub(crate) async fn read_complete_response(
        resp: reqwest::Response,
        method: &str,
        operation: &str,
    ) -> Result<Value> {
        let body = crate::http::read_body_bytes_within(
            resp,
            &format!("XML-RPC {method}"),
            crate::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await?;
        let body_text = std::str::from_utf8(&body)
            .map_err(|_| BzrError::XmlRpc(format!("invalid UTF-8 in {operation} response")))?;
        tracing::trace!(body_len = body_text.len(), "XML-RPC response received");
        // Parser diagnostics may quote server fields. Decoded faults carry their
        // own error variants, so their codes and reasons pass through unchanged.
        // Bug.comments can use a bare array for an empty thread. Other complete
        // reads still require the data wrapper even when the result is empty.
        let result = if method == "Bug.comments" {
            parse_complete_response::<true>(body_text)
        } else {
            parse_complete_response::<false>(body_text)
        };
        result.map_err(|error| match error {
            BzrError::XmlRpc(_) => {
                BzrError::XmlRpc(format!("malformed XML-RPC {operation} response"))
            }
            other => other,
        })
    }

    async fn call_with_status_policy(
        &self,
        method: &str,
        params: BTreeMap<String, Value>,
        require_success: bool,
    ) -> Result<Value> {
        let resp = self.send_call(method, params, require_success).await?;
        if require_success {
            // Strict Bug.get must reject duplicate identity members before conversion to a map.
            return Self::read_complete_response(resp, method, method).await;
        }
        let body_text = crate::http::read_body_bounded(resp, &format!("XML-RPC {method}")).await?;
        tracing::trace!(body_len = body_text.len(), "XML-RPC response received");

        parse_response(&body_text)
    }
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
        let url = crate::server_url::xmlrpc(&self.base_url);
        tracing::debug!(method, "XML-RPC call");

        let request = self
            .http
            .post(&url)
            .header("Content-Type", "text/xml")
            .body(body);
        // Strict callers stay outside the retry loop (ADR 0147); only a read
        // method is replayed after a status or read timeout (ADR 0153).
        let resp = if require_success {
            send_logged(request).await
        } else {
            let safe = READ_ONLY_METHODS.contains(&method);
            crate::http::send_with_retry_budget(
                request,
                safe,
                self.retry_max,
                send_logged,
                self.tls_error_policy,
            )
            .await
        }
        .map_err(|error| self.tls_error_policy.map_error(error, &self.server_name))?;

        let status = resp.status();
        let delay = crate::http::retry_after_secs(&resp);
        if crate::http::is_error_status(status) || (require_success && !status.is_success()) {
            // An over-limit refusal stays `ResponseTooLarge` (with the status):
            // reported as `HttpStatus` it would read as a transport failure, and
            // `dispatch_xmlrpc_first` would answer it by re-fetching over REST —
            // the second bounded read the bound exists to prevent.
            let body = crate::http::read_refused_body(resp, "XML-RPC error response").await?;
            // Strict lookups expose only status in diagnostics, even on a refused request.
            if !require_success {
                trace_http_error(status, &body);
            }
            return Err(BzrError::HttpStatus {
                status: status.as_u16(),
                body: crate::http::bounded_response_preview(&body),
            }
            .with_http_response(status.as_u16(), delay, None));
        }

        Ok(resp)
    }
}

async fn send_logged(request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let resp = request.send().await?;
    tracing::debug!(
        url = crate::http::safe_url(resp.url()).as_str(),
        status = %resp.status(),
        "XML-RPC response"
    );
    Ok(resp)
}

fn trace_http_error(status: reqwest::StatusCode, body: &str) {
    tracing::debug!(
        %status,
        body = crate::http::redacted_body_excerpt(
            body,
            crate::http::DIAGNOSTIC_BODY_PREVIEW_MAX_BYTES
        ).as_str(),
        "XML-RPC HTTP error"
    );
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

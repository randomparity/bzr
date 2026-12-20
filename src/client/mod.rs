pub(crate) use auth::detect_version_with_auth_method;
pub(crate) mod attachment_stream;
pub(crate) mod auth;
pub(crate) use auth::{
    detect_server_settings, detect_server_settings_without_auth, DetectedServerSettings,
};
mod request;
mod resources;
mod response;
mod transport;
mod version;
pub(crate) use version::parse_major_minor;

use reqwest::header::HeaderValue;
use serde::Deserialize;

use crate::error::{BzrError, Result};
use crate::types::deserialization::u64_from_number_or_string;
use crate::types::transport::{ApiMode, AuthMethod};
use crate::types::user::BugzillaUser;
use crate::xmlrpc::protocol::XmlRpcClient;

/// Default fields for user queries (basic info).
pub(super) const USER_FIELDS_BASIC: &str = "id,name,real_name,email,groups";
/// Extended fields for detailed user queries.
pub(super) const USER_FIELDS_DETAILED: &str = "id,name,real_name,email,can_login,groups";

/// Field detail level for APIs that return users.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserDetailLevel {
    Basic,
    Detailed,
}

impl UserDetailLevel {
    pub(crate) const fn from_details(details: bool) -> Self {
        if details {
            Self::Detailed
        } else {
            Self::Basic
        }
    }

    const fn include_fields(self) -> &'static str {
        match self {
            Self::Basic => USER_FIELDS_BASIC,
            Self::Detailed => USER_FIELDS_DETAILED,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct UserSearchResponse {
    pub(super) users: Vec<BugzillaUser>,
}

fn safe_base_url(base: &str) -> crate::http::SafeDiagnosticUrl {
    reqwest::Url::parse(base).map_or_else(
        |_| crate::http::SafeDiagnosticUrl::label("<invalid URL>"),
        |url| crate::http::safe_url(&url),
    )
}

pub(super) fn encode_path(segment: &str) -> String {
    use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
    utf8_percent_encode(segment, NON_ALPHANUMERIC).to_string()
}

/// Encode an exact REST resource identifier as a single path segment.
fn encode_rest_identifier(identifier: &str, resource: &str) -> Result<String> {
    // The URL parser normalizes whole dot segments even when percent encoded.
    match identifier {
        "" | "." | ".." => Err(BzrError::input_field(
            format!(
                "{resource} identifier {identifier:?} cannot be used in a REST path. \
                 Supply a different identifier."
            ),
            resource,
            Some(identifier.to_owned()),
        )),
        _ => Ok(encode_path(identifier)),
    }
}

pub(crate) fn parse_adjacency_numeric(requested: &str) -> Option<i64> {
    (!requested.is_empty() && requested.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| requested.parse::<i64>().ok())
        .flatten()
}

enum PreparedAuth {
    Header(HeaderValue),
    QueryParam(String),
    Bearer(HeaderValue),
    Token(String),
}

impl PreparedAuth {
    fn is_empty(&self) -> bool {
        match self {
            Self::Header(value) | Self::Bearer(value) => value.is_empty(),
            Self::QueryParam(value) | Self::Token(value) => value.is_empty(),
        }
    }
}

/// Bugzilla API client for REST, XML-RPC, and Hybrid transport modes.
///
/// The client owns the shared HTTP stack, authentication material, API-mode
/// preference, and XML-RPC adapter used by resource methods. Hybrid behavior is
/// operation-specific: some reads are REST-first with XML-RPC fallback, while
/// comments and attachments use XML-RPC first because it carries the API key
/// in the request body, so it is unaffected by a REST endpoint that ignores
/// the configured auth method (ADR-0059).
///
/// Update methods use `&str` identifiers for resources that accept name-based
/// addressing, such as products and users.
pub struct BugzillaClient {
    pub(super) http: reqwest::Client,
    pub(super) strict_http: reqwest::Client,
    pub(super) base_url: String,
    auth: Option<PreparedAuth>,
    rest_read_auth_alternate: bool,
    /// Explicit profile choice, distinct from the effective detected auth method.
    pub(crate) pinned_auth_method: Option<AuthMethod>,
    pub(super) api_key: Option<String>,
    pub(super) api_mode: ApiMode,
    /// Whether the caller selected a mode rather than connection discovery.
    pub(crate) api_mode_explicit: bool,
    pub(super) xmlrpc: XmlRpcClient,
    pub(super) strict_xmlrpc: Box<XmlRpcClient>,
    /// Email hint for the Bugzilla 5.0/5.2 whoami fallback via user lookup.
    email_hint: Option<String>,
    /// The configured/inline server name this client resolved against, surfaced
    /// by `whoami` so a single call reports which server the identity belongs to.
    server_name: String,
    /// Config destination established while connecting, shared by later cache writes.
    pub(crate) config_path: Option<std::path::PathBuf>,
    /// Transient-retry budget (429 / 5xx / timeout). 0 disables retries.
    retry_max: u32,
    tls_error_policy: crate::tls::TlsErrorPolicy,
}

/// Configuration needed to construct a [`BugzillaClient`].
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct BugzillaClientConfig<'a> {
    pub base_url: &'a str,
    pub credential: Option<&'a str>,
    pub token: Option<&'a str>,
    pub auth_method: Option<AuthMethod>,
    pub api_mode: ApiMode,
    pub email_hint: Option<&'a str>,
    pub server_name: &'a str,
    pub tls_config: &'a crate::tls::TlsConfig,
    pub request_timeout: std::time::Duration,
    pub retry_max: u32,
}

/// Generic response for endpoints that return a single `id` field.
/// Used by bug creation, comment creation, product/component/user/group creation.
#[derive(Deserialize)]
pub(super) struct IdResponse {
    #[serde(deserialize_with = "deserialize_id_response_id")]
    pub id: u64,
}

fn deserialize_id_response_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<u64, D::Error> {
    u64_from_number_or_string(
        deserializer,
        "an unsigned integer or decimal numeric string resource ID",
        "expected an unsigned integer resource ID",
    )
}

impl BugzillaClient {
    /// The resolved server base URL this client actually talks to.
    ///
    /// Callers that persist something *about* the connected server must key it
    /// on this rather than on a fresh config read: the config can change
    /// between connect and write, and a cached answer stamped with the wrong
    /// host is exactly the fail-open the key exists to prevent.
    pub(crate) fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn new(config: BugzillaClientConfig<'_>) -> Result<Self> {
        let BugzillaClientConfig {
            base_url,
            credential,
            token,
            auth_method,
            api_mode,
            email_hint,
            server_name,
            tls_config,
            request_timeout,
            retry_max,
        } = config;

        if token.is_some() && api_mode != ApiMode::Rest {
            return Err(BzrError::config(
                "login tokens support REST only; use API mode REST",
            ));
        }

        let auth = if token.is_none() && crate::bugzilla_auth::uses_red_hat_bearer_auth(base_url) {
            credential
                .map(crate::bugzilla_auth::bearer_header_value)
                .transpose()?
                .map(PreparedAuth::Bearer)
        } else {
            match (credential, token, auth_method) {
                (Some(key), None, Some(AuthMethod::Header)) => {
                    let value = HeaderValue::from_str(key)
                        .map_err(|_| BzrError::config("invalid API key characters"))?;
                    Some(PreparedAuth::Header(value))
                }
                (Some(key), None, Some(AuthMethod::QueryParam)) => {
                    Some(PreparedAuth::QueryParam(key.to_string()))
                }
                (None, Some(token), None) => Some(PreparedAuth::Token(token.to_string())),
                (None, Some(_), Some(_)) => {
                    return Err(BzrError::config(
                        "internal: login token must not use an API key auth method",
                    ));
                }
                (None, None, None) => None,
                (Some(_), Some(_), _) => {
                    return Err(BzrError::config(
                        "internal: API key and token both provided",
                    ));
                }
                (Some(_), None, None) => {
                    return Err(BzrError::config(
                        "internal: credential provided without detected auth method",
                    ));
                }
                (None, None, Some(_)) => {
                    return Err(BzrError::config(
                        "internal: auth method provided without credential",
                    ));
                }
            }
        };

        let (http, strict_http) = crate::tls::build_tls_client_pair(tls_config, request_timeout)?;

        // Always construct the XML-RPC client — even in REST mode, some
        // methods (e.g. Group.get on Bugzilla 5.3+) require XML-RPC fallback
        // because the REST endpoint is broken for them.
        if api_mode != ApiMode::Rest && auth_method == Some(AuthMethod::Header) {
            tracing::info!(
                "XML-RPC always sends API key in request body, \
                 overriding configured header auth for XML-RPC calls"
            );
        }
        let mut xmlrpc = XmlRpcClient::new(http.clone(), base_url, credential);
        xmlrpc.set_retry_max(retry_max);
        let strict_xmlrpc = Box::new(XmlRpcClient::new(strict_http.clone(), base_url, credential));

        tracing::debug!(
            base_url = safe_base_url(base_url).as_str(),
            ?auth_method,
            %api_mode,
            "created Bugzilla client"
        );

        Ok(BugzillaClient {
            http,
            strict_http,
            base_url: base_url.trim_end_matches('/').to_string(),
            auth,
            rest_read_auth_alternate: false,
            pinned_auth_method: None,
            api_key: credential.map(String::from),
            api_mode,
            api_mode_explicit: true,
            xmlrpc,
            strict_xmlrpc,
            email_hint: email_hint.map(String::from),
            server_name: server_name.to_string(),
            config_path: None,
            retry_max,
            tls_error_policy: crate::tls::TlsErrorPolicy::Ordinary,
        })
    }

    pub(crate) fn set_tls_error_policy(&mut self, policy: crate::tls::TlsErrorPolicy) {
        self.tls_error_policy = policy;
        self.xmlrpc.set_tls_error_policy(policy, &self.server_name);
        self.strict_xmlrpc
            .set_tls_error_policy(policy, &self.server_name);
    }

    pub(crate) fn is_terminal_tls_error(&self, error: &BzrError) -> bool {
        self.tls_error_policy.blocks_recovery(error)
    }

    fn permits_transport_fallback(&self, error: &BzrError) -> bool {
        error.is_transport_failure() && !self.is_terminal_tls_error(error)
    }

    fn map_tls_error(&self, error: BzrError) -> BzrError {
        self.tls_error_policy.map_error(error, &self.server_name)
    }

    pub(crate) fn allow_rest_read_auth_alternate(&mut self) {
        // The REST operation suffix must belong to the parsed request path.
        self.rest_read_auth_alternate = reqwest::Url::parse(&self.base_url).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.query().is_none()
                && url.fragment().is_none()
        });
    }

    /// The configured/inline server name this client resolved against.
    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    /// How this connection is authenticated: [`crate::types::AuthMode::ApiKey`]
    /// when a credential was supplied, [`crate::types::AuthMode::Anonymous`]
    /// otherwise.
    pub fn auth_mode(&self) -> crate::types::AuthMode {
        match self.auth {
            Some(PreparedAuth::Token(_)) => crate::types::AuthMode::Token,
            Some(_) => crate::types::AuthMode::ApiKey,
            None => crate::types::AuthMode::Anonymous,
        }
    }

    /// Prove the configured credentials through `rest/valid_login` once.
    ///
    /// The proof uses the current auth method only and disables redirects via
    /// the strict client. It is intentionally not an auth-detection fallback.
    pub async fn prove_current_credentials(&self) -> Result<()> {
        let login = self
            .email_hint
            .as_deref()
            .filter(|login| !login.is_empty())
            .ok_or_else(|| {
                BzrError::Auth(
                    "current credential proof requires a configured email for rest/valid_login"
                        .to_owned(),
                )
            })?;
        let auth = self
            .auth
            .as_ref()
            .filter(|auth| !auth.is_empty())
            .ok_or_else(|| {
                BzrError::Auth(
                    "current credential proof requires a configured credential".to_owned(),
                )
            })?;

        auth::prove_valid_login_current_method(&self.strict_http, &self.base_url, login, auth)
            .await
            .map_err(|error| self.map_tls_error(error))
    }

    /// Override the transient-retry budget. Used by tests to exercise the
    /// retry path without mutating the process-wide `--retry` global (which
    /// would race other tests).
    #[cfg(test)]
    pub(crate) fn set_retry_max(&mut self, n: u32) {
        self.retry_max = n;
        self.xmlrpc.set_retry_max(n);
    }

    pub(super) fn url(&self, path: &str) -> String {
        format!("{}/rest/{}", self.base_url, path.trim_start_matches('/'))
    }

    pub(super) fn xmlrpc_client(&self) -> &XmlRpcClient {
        &self.xmlrpc
    }

    pub(super) fn strict_xmlrpc_client(&self) -> &XmlRpcClient {
        &self.strict_xmlrpc
    }

    /// Dispatch an operation across the detected API mode. In Hybrid mode the
    /// XML-RPC path is tried first and a transport failure falls back to REST
    /// (the shape shared by the per-resource read methods). `op` names the
    /// operation for the fallback log line.
    pub(super) async fn dispatch_xmlrpc_first<T>(
        &self,
        op: &str,
        rest: impl AsyncFnOnce() -> Result<T>,
        xmlrpc: impl AsyncFnOnce() -> Result<T>,
    ) -> Result<T> {
        match self.api_mode {
            ApiMode::Rest => rest().await,
            ApiMode::XmlRpc => xmlrpc().await,
            ApiMode::Hybrid => match xmlrpc().await {
                Ok(v) => Ok(v),
                Err(e) if self.permits_transport_fallback(&e) => {
                    tracing::info!(op, error = %e, "XML-RPC {op} failed, retrying via REST");
                    rest().await
                }
                Err(e) => Err(e),
            },
        }
    }
}

#[cfg(test)]
pub(super) mod test_helpers;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "no_input_tests.rs"]
mod no_input_tests;

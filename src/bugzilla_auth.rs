use std::borrow::Cow;
use std::cell::RefCell;

/// Bugzilla's non-standard auth header (not `Authorization`).
pub(crate) const AUTH_HEADER_NAME: &str = "X-BUGZILLA-API-KEY";
/// Red Hat Bugzilla's documented REST API-key destination.
pub(crate) const RED_HAT_BUGZILLA_HOST: &str = "bugzilla.redhat.com";

/// Whether a resolved REST base URL is the one documented Red Hat production
/// endpoint. This parses the URL instead of trusting a substring in user input.
pub(crate) fn uses_red_hat_bearer_auth(base_url: &str) -> bool {
    crate::server_url::hostname(base_url)
        .is_some_and(|host| host.eq_ignore_ascii_case(RED_HAT_BUGZILLA_HOST))
}

pub(crate) fn bearer_header_value(
    api_key: &str,
) -> crate::error::Result<reqwest::header::HeaderValue> {
    reqwest::header::HeaderValue::from_str(&format!("Bearer {api_key}"))
        .map_err(|_| crate::error::BzrError::config("API key contains invalid header characters"))
}

const MIN_BARE_KEY_LEN: usize = 8;

/// Credential wire names and echoed-value spellings share one declaration.
macro_rules! credential_fields {
    ($($constant:ident = $field:literal),+;
     $bound:ident = $model:ty, $member:ident $(,)?) => {
        $(pub(crate) const $constant: &str = $field;)+
        pub(crate) const $bound: &str = stringify!($member);
        const _: fn(&$model) = |params| {
            let _: &Option<String> = &params.$member;
        };
        const CREDENTIAL_MARKERS: &[&str] = &[
            $(concat!($field, "="), concat!($field, "%3D"), concat!($field, "%3d"),)+
            concat!(stringify!($member), "="),
            concat!(stringify!($member), "%3D"),
            concat!(stringify!($member), "%3d"),
        ];
        #[cfg(test)]
        pub(crate) const CREDENTIAL_FIELDS: &[&str] = &[$($constant),+, $bound];
    };
}
credential_fields! {
    AUTH_QUERY_PARAM = "Bugzilla_api_key",
    TOKEN_QUERY_PARAM = "Bugzilla_token";
    PASSWORD_PARAM = crate::types::user::CreateUserParams, password
}

/// Bytes past a preview cut needed to finish a credential marker crossing it,
/// or to see whether a marker ending at the cut carries a value.
const MARKER_PREVIEW_LOOKAHEAD: usize = longest_len(CREDENTIAL_MARKERS);

const fn longest_len(items: &[&str]) -> usize {
    let mut longest = 0;
    let mut index = 0;
    while index < items.len() {
        if items[index].len() > longest {
            longest = items[index].len();
        }
        index += 1;
    }
    longest
}

thread_local! {
    static ACTIVE_API_KEY: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(crate) fn clear_active_api_key() {
    ACTIVE_API_KEY.with(|slot| *slot.borrow_mut() = None);
}

/// Owns the context only during one sequential dispatch invocation.
pub(crate) struct DispatchRedactionGuard;

impl DispatchRedactionGuard {
    pub(crate) fn new() -> Self {
        clear_active_api_key();
        crate::server_url::forget_last_base();
        Self
    }
}

impl Drop for DispatchRedactionGuard {
    fn drop(&mut self) {
        clear_active_api_key();
        crate::server_url::forget_last_base();
    }
}

pub(crate) fn register_active_credential(credential: &str) {
    if !credential.is_empty() {
        ACTIVE_API_KEY.with(|slot| *slot.borrow_mut() = Some(credential.to_string()));
    }
}

#[cfg(test)]
pub(crate) struct ActiveApiKeyTestGuard {
    previous: Option<String>,
}

#[cfg(test)]
impl Drop for ActiveApiKeyTestGuard {
    fn drop(&mut self) {
        ACTIVE_API_KEY.with(|slot| *slot.borrow_mut() = self.previous.take());
    }
}

#[cfg(test)]
pub(crate) fn active_api_key_test_guard(api_key: Option<&str>) -> ActiveApiKeyTestGuard {
    let previous = ACTIVE_API_KEY.with(|slot| slot.replace(api_key.map(String::from)));
    ActiveApiKeyTestGuard { previous }
}

/// Apply a pre-validated header value or query-param key to a request builder.
///
/// This is the shared auth-application primitive. Both the pre-client
/// [`apply_auth`] and [`crate::client::BugzillaClient::apply_auth`] delegate here.
pub(crate) fn apply_auth_to_request(
    builder: reqwest::RequestBuilder,
    header: Option<&reqwest::header::HeaderValue>,
    query_key: Option<&str>,
) -> reqwest::RequestBuilder {
    if let Some(val) = header {
        builder.header(AUTH_HEADER_NAME, val.clone())
    } else if let Some(key) = query_key {
        builder.query(&[(AUTH_QUERY_PARAM, key)])
    } else {
        builder
    }
}

pub(crate) fn apply_token_to_request(
    builder: reqwest::RequestBuilder,
    token: &str,
) -> reqwest::RequestBuilder {
    builder.query(&[(TOKEN_QUERY_PARAM, token)])
}

/// Apply auth credentials to a request builder based on the configured method.
///
/// This is the fallible version used during auth detection, before a
/// [`crate::client::BugzillaClient`] is constructed. Returns `Err` if the
/// API key contains characters invalid for HTTP headers.
pub(crate) fn apply_auth(
    builder: reqwest::RequestBuilder,
    base_url: &str,
    api_key: &str,
    method: crate::types::transport::AuthMethod,
) -> crate::error::Result<reqwest::RequestBuilder> {
    if uses_red_hat_bearer_auth(base_url) {
        return Ok(builder.header(
            reqwest::header::AUTHORIZATION,
            bearer_header_value(api_key)?,
        ));
    }
    match method {
        crate::types::transport::AuthMethod::Header => {
            let val = reqwest::header::HeaderValue::from_str(api_key).map_err(|_| {
                crate::error::BzrError::config("API key contains invalid header characters")
            })?;
            Ok(apply_auth_to_request(builder, Some(&val), None))
        }
        crate::types::transport::AuthMethod::QueryParam => {
            Ok(apply_auth_to_request(builder, None, Some(api_key)))
        }
    }
}

/// Ends an API key value in free text: any whitespace, or a URL/markup
/// delimiter.
///
/// None of these can truncate a redaction early, whatever charset a server's
/// key generator uses: [`apply_auth_to_request`] passes the key through
/// reqwest's `.query()`, which percent-encodes it, so the URL a server can echo
/// back never contains one of these characters unescaped.
///
/// Whitespace is a terminator because a raw HTTP error body is multi-line —
/// scanning past a newline would swallow the start of the following line and,
/// in the same motion, run over a second occurrence of the marker and leave
/// that key exposed.
fn ends_api_key_value(c: char) -> bool {
    c.is_whitespace() || matches!(c, '&' | ')' | '"' | '\'' | '<' | '>' | '#')
}

/// Redact the value after every `marker` occurrence, or `None` when `msg` has none.
///
/// Each value runs up to the next whitespace or `&`, `)`, `"`, `'`, `<`, `>`, `#`.
/// Every occurrence is redacted, not just the first: this runs over raw HTTP
/// error bodies (`BzrError::HttpStatus`), and an error page from a proxy or
/// `CGI::Carp` typically echoes the request URI more than once.
fn redact_marked_api_key(msg: &str, marker: &str) -> Option<String> {
    let mut next = Some(msg.find(marker)?);
    let mut out = String::with_capacity(msg.len());
    let mut rest = msg;
    while let Some(idx) = next {
        out.push_str(&rest[..idx + marker.len()]);
        out.push_str("[REDACTED]");
        let value = &rest[idx + marker.len()..];
        let end = value.find(ends_api_key_value).unwrap_or(value.len());
        rest = &value[end..];
        next = rest.find(marker);
    }
    out.push_str(rest);
    Some(out)
}

/// Redact marked credential values and the active bare key, borrowing `msg`
/// unchanged when neither occurs.
fn redact_credentials(msg: &str) -> Cow<'_, str> {
    let mut redacted = Cow::Borrowed(msg);
    for &marker in CREDENTIAL_MARKERS {
        if let Some(rewritten) = redact_marked_api_key(&redacted, marker) {
            redacted = Cow::Owned(rewritten);
        }
    }
    ACTIVE_API_KEY.with(|slot| match slot.borrow().as_deref() {
        Some(key) if key.len() >= MIN_BARE_KEY_LEN && redacted.contains(key) => {
            Cow::Owned(redacted.replace(key, "[REDACTED]"))
        }
        _ => redacted,
    })
}

/// Redact marked API keys, login tokens and login passwords for safe display.
///
/// Values after each marker in [`CREDENTIAL_MARKERS`] become `[REDACTED]`, as does
/// every occurrence of the active bare key of at least `MIN_BARE_KEY_LEN` bytes.
/// A string with neither is returned byte-for-byte unchanged at the cost of the
/// returned `String` alone. Re-running the marker redaction over its own output
/// is a no-op.
pub(crate) fn redact_api_key(msg: &str) -> String {
    redact_credentials(msg).into_owned()
}

/// Move a response-preview boundary before any credential it would split.
///
/// Keys wholly before the boundary remain raw for the final error-display
/// redaction seam. Only an active bare key or marked value intersected by the
/// cut moves the boundary, preventing a credential prefix from being retained.
pub(crate) fn safe_api_key_preview_boundary(body: &str, boundary: usize) -> usize {
    // Later bytes than the marker lookahead cannot move the cut.
    let marked_body =
        crate::http::utf8_prefix(body, boundary.saturating_add(MARKER_PREVIEW_LOOKAHEAD));
    let mut boundary = boundary;
    for &marker in CREDENTIAL_MARKERS {
        let mut offset = 0;
        while let Some(relative_start) = marked_body[offset..].find(marker) {
            let marker_start = offset + relative_start;
            let value_start = marker_start + marker.len();
            let value_end = marked_body[value_start..]
                .find(ends_api_key_value)
                .map_or(marked_body.len(), |end| value_start + end);
            if marker_start < boundary && value_end > boundary {
                boundary = marker_start;
            }
            offset = value_start;
        }
    }

    ACTIVE_API_KEY.with(|slot| {
        let key = slot.borrow();
        let Some(key) = key.as_deref().filter(|key| key.len() >= MIN_BARE_KEY_LEN) else {
            return boundary;
        };
        // A full match beginning before the cut needs at most one key of lookahead.
        let bare_body = crate::http::utf8_prefix(body, boundary.saturating_add(key.len()));
        for (key_start, _) in bare_body.match_indices(key) {
            if key_start < boundary && key_start + key.len() > boundary {
                boundary = boundary.min(key_start);
            }
        }
        boundary
    })
}

/// Bytes past a preview cut that [`safe_api_key_preview_boundary`] may read.
///
/// A caller that materializes only a prefix of a larger body must keep at
/// least this many bytes beyond its cut for the safe boundary to equal the one
/// computed on the whole body.
pub(crate) fn api_key_preview_lookahead() -> usize {
    let active_key_len = ACTIVE_API_KEY.with(|slot| {
        slot.borrow()
            .as_deref()
            .filter(|key| key.len() >= MIN_BARE_KEY_LEN)
            .map_or(0, str::len)
    });
    MARKER_PREVIEW_LOOKAHEAD.max(active_key_len)
}

#[cfg(test)]
#[path = "bugzilla_auth_tests.rs"]
mod tests;

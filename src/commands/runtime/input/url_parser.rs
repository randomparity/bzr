//! Parse Bugzilla `buglist.cgi` URLs into `SavedQuery` structs.

use url::Url;

use crate::config::Config;
use crate::error::{BzrError, Result};
use crate::types::bug::{FieldMapping, FIELD_MAPPINGS};
use crate::types::query::SavedQuery;

/// Parameters containing credentials that must not be stored or forwarded.
const CREDENTIAL_PARAMS: &[&str] = &["bugzilla_api_key", "token", "api_key"];

/// Parameters ignored during URL parsing (display/session metadata).
const IGNORED_PARAMS: &[&str] = &["columnlist", "list_id", "query_format"];

/// Classification of a URL query-pair key.
enum ParamKind {
    Ignored,
    KnownName,
    QueryBasedOn,
    Limit,
    IncludeFields,
    ExcludeFields,
    Mapped(&'static FieldMapping),
    Credential,
    Raw,
}

/// Classify a URL query-pair key into a `ParamKind`. Pure dispatch — no I/O,
/// no allocation other than ASCII lowercasing for credential matching.
fn classify_param(key: &str) -> ParamKind {
    if IGNORED_PARAMS.contains(&key) {
        return ParamKind::Ignored;
    }
    match key {
        "known_name" => return ParamKind::KnownName,
        "query_based_on" => return ParamKind::QueryBasedOn,
        "limit" => return ParamKind::Limit,
        "include_fields" | "fields" => return ParamKind::IncludeFields,
        "exclude_fields" => return ParamKind::ExcludeFields,
        _ => {}
    }
    if let Some(mapping) = FIELD_MAPPINGS.iter().find(|m| m.url_param == key) {
        return ParamKind::Mapped(mapping);
    }
    if CREDENTIAL_PARAMS.contains(&key.to_ascii_lowercase().as_str()) {
        return ParamKind::Credential;
    }
    ParamKind::Raw
}

/// Result of parsing a Bugzilla URL.
#[derive(Debug)]
#[non_exhaustive]
pub(crate) struct ParsedUrl {
    pub(crate) query: SavedQuery,
    pub(crate) hostname: String,
    /// Suggested name extracted from URL's `known_name` or `query_based_on` param.
    pub(crate) suggested_name: Option<String>,
}

/// Strip credentials from a URL, returning the sanitized string.
fn sanitize_url(url: &Url) -> Result<String> {
    let mut sanitized = url.clone();
    sanitized.set_username("").map_err(|()| {
        BzrError::input_field(
            "URL username could not be removed".into(),
            "--from-url",
            None,
        )
    })?;
    sanitized.set_password(None).map_err(|()| {
        BzrError::input_field(
            "URL password could not be removed".into(),
            "--from-url",
            None,
        )
    })?;
    let pairs: Vec<(String, String)> = sanitized
        .query_pairs()
        .filter(|(k, _)| !CREDENTIAL_PARAMS.contains(&k.to_ascii_lowercase().as_str()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.is_empty() {
        sanitized.set_query(None);
    } else {
        sanitized.query_pairs_mut().clear().extend_pairs(pairs);
    }
    Ok(sanitized.to_string())
}

/// Strip backslashes that precede URL-significant characters (`?`, `&`, `=`).
///
/// When a user pastes a raw URL into zsh without quotes, the shell
/// auto-escapes these characters (e.g. `buglist.cgi\?foo\=bar\&baz`).
/// If the escaped form is then quoted or copied, the backslashes become
/// literal and pollute every query-param name and value (`chfield%5C`).
/// Backslashes before these characters are never valid in HTTP URLs, so
/// stripping them is always safe.
fn strip_shell_backslashes(url: &str) -> String {
    if !url.contains('\\') {
        return url.to_string();
    }
    tracing::warn!(
        "URL contains backslash-escaped characters (e.g. \\? \\& \\=); \
         stripping shell escapes — quote the URL to avoid this"
    );
    let mut out = String::with_capacity(url.len());
    let mut chars = url.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && matches!(chars.peek(), Some('?' | '&' | '=' | '%')) {
            continue;
        }
        out.push(ch);
    }
    out
}

fn parse_buglist_url(url_str: &str) -> Result<Url> {
    let cleaned = strip_shell_backslashes(url_str);
    let url = Url::parse(&cleaned)
        .map_err(|e| BzrError::input_field(format!("invalid URL: {e}"), "--from-url", None))?;

    if !url.path().contains("buglist.cgi") {
        return Err(BzrError::input_field(
            "URL must be a Bugzilla buglist.cgi URL".into(),
            "--from-url",
            None,
        ));
    }

    Ok(url)
}

/// Parse a Bugzilla `buglist.cgi` URL into a `SavedQuery`.
///
/// Recognized parameters are mapped to structured `SavedQuery` fields.
/// Unrecognized parameters are stored in `raw_params` for verbatim
/// passthrough to the REST API. Display/session params are ignored.
/// Credential parameters are stripped from both `source_url` and `raw_params`.
pub(crate) fn parse_bugzilla_url(
    url_str: &str,
    config: &Config,
    active_server_url: Option<&str>,
) -> Result<ParsedUrl> {
    let url = parse_buglist_url(url_str)?;

    let url_host = url
        .host_str()
        .ok_or_else(|| BzrError::input_field("URL has no hostname".into(), "--from-url", None))?;

    let server = config.server_name_for_hostname(url_host);
    let active_server_host = active_server_url
        .and_then(|active_url| Url::parse(active_url).ok())
        .and_then(|active_url| active_url.host_str().map(String::from));
    if let Some(active_host) = active_server_host.as_deref() {
        if active_host != url_host {
            tracing::warn!(
                "URL hostname '{url_host}' does not match inline server hostname \
                 '{active_host}'; using inline server"
            );
        }
    } else {
        if server.is_none() && config.default_server.is_none() {
            return Err(BzrError::config(format!(
                "URL hostname '{url_host}' does not match any configured server \
                 and no default server is set. Run `bzr config set-server` first."
            )));
        }
        if server.is_none() {
            tracing::warn!(
                "URL hostname '{url_host}' does not match any configured server; \
                 using default server"
            );
        }
    }

    let mut query = SavedQuery {
        source_url: Some(sanitize_url(&url)?),
        server: server.map(String::from),
        ..SavedQuery::default()
    };

    let mut known_name: Option<String> = None;
    let mut query_based_on: Option<String> = None;

    for (key, value) in url.query_pairs() {
        let key = key.as_ref();
        let value = value.as_ref();

        match classify_param(key) {
            ParamKind::Ignored => {}
            ParamKind::KnownName => {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    known_name = Some(trimmed.to_string());
                }
            }
            ParamKind::QueryBasedOn => {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    query_based_on = Some(trimmed.to_string());
                }
            }
            ParamKind::Limit => {
                let trimmed = value.trim();
                // An empty `limit=` carries no value; treat it as absent
                // (consistent with the other trimmed params above).
                if !trimmed.is_empty() {
                    // `limit=0` is accepted verbatim: Bugzilla interprets 0 as
                    // "no limit" (return all matches). Non-numeric or
                    // out-of-range values (e.g. `abc`, `99999999999`) are
                    // rejected here rather than silently dropped.
                    let n = trimmed.parse::<u32>().map_err(|_| {
                        BzrError::input_field(
                            format!(
                                "URL limit '{trimmed}' is not a valid integer in 0..={}",
                                u32::MAX
                            ),
                            "--from-url",
                            None,
                        )
                    })?;
                    query.limit = Some(n);
                }
            }
            ParamKind::IncludeFields => {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    query.fields = Some(trimmed.to_string());
                }
            }
            ParamKind::ExcludeFields => {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    query.exclude_fields = Some(trimmed.to_string());
                }
            }
            ParamKind::Mapped(mapping) => {
                query.get_field_mut(mapping.field).push(value.to_string());
            }
            ParamKind::Credential => {
                tracing::warn!("stripping credential parameter '{key}' from URL");
            }
            ParamKind::Raw => {
                query.raw_params.push((key.to_string(), value.to_string()));
            }
        }
    }

    Ok(ParsedUrl {
        hostname: url_host.to_owned(),
        query,
        suggested_name: known_name.or(query_based_on),
    })
}

#[cfg(test)]
#[path = "url_parser_tests.rs"]
mod tests;

//! Shared URL mechanics keep request, hostname, endpoint and web contracts distinct.

use std::borrow::Cow;
use std::ops::Range;

use crate::error::{BzrError, Result};

pub(crate) fn rest(base: &str, encoded_path: &str) -> String {
    endpoint(
        base,
        &format!("rest/{}", encoded_path.trim_start_matches('/')),
    )
}

pub(crate) fn xmlrpc(base: &str) -> String {
    endpoint(base, "xmlrpc.cgi")
}

fn endpoint(base: &str, suffix: &str) -> String {
    // Parse after adding the separator so trailing spaces/backslashes keep their wire meaning.
    let base = sendable(base);
    let prepared = format!("{}/", base.trim_end_matches('/'));
    if let Ok(mut url) = url::Url::parse(&prepared) {
        if (url.scheme() == "http" || url.scheme() == "https")
            && url.query().is_none()
            && url.fragment().is_none()
        {
            url.set_path(&format!("{}{suffix}", url.path()));
            return url.into();
        }
    }
    // ADR0231/D195: preserve unusual destinations and reqwest's existing error timing.
    format!("{prepared}{suffix}")
}

pub(crate) fn encode_path(segment: &str) -> String {
    use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
    utf8_percent_encode(segment, NON_ALPHANUMERIC).to_string()
}

/// Encode an exact REST resource identifier as a single path segment.
pub(crate) fn encode_rest_identifier(identifier: &str, resource: &str) -> Result<String> {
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

/// Credential-free destination for explicitly requested certificate capture (ADR0238).
/// Named profile spelling stays untouched; only the probe receives this origin.
pub(crate) fn certificate_probe_origin(base: &str) -> Result<String> {
    let message = "--tls-pin-now needs an HTTPS URL with a host; supply --url or a fingerprint";
    let invalid = || BzrError::input_field(message.into(), "--tls-pin-now", None);
    let url = url::Url::parse(base).map_err(|_| invalid())?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err(invalid());
    }
    Ok(url.origin().ascii_serialization())
}

/// Parsed hostname for selection; ports, scheme and installation paths do not participate.
pub(crate) fn hostname(base: &str) -> Option<String> {
    url::Url::parse(base).ok()?.host_str().map(str::to_owned)
}

/// Discovery identity is lexical: only trailing literal slashes are insignificant.
pub(crate) fn endpoint_key(base: &str) -> &str {
    base.trim_end_matches('/')
}

pub(crate) fn same_endpoint(left: &str, right: &str) -> bool {
    endpoint_key(left) == endpoint_key(right)
}

/// ADR0230 validates and serializes inline web bases only; named profiles keep raw spelling.
pub(crate) fn inline_web_base(base: &str) -> Option<url::Url> {
    url::Url::parse(base).ok().filter(|url| {
        (url.scheme() == "http" || url.scheme() == "https")
            && url.host_str().is_some()
            && url.query().is_none()
            && url.fragment().is_none()
    })
}

/// Printed and passed to the browser, so it never holds the base URL's login (ADR0272).
pub(crate) fn bug_web_url(base: &str, id: &str) -> String {
    format!(
        "{}/show_bug.cgi?id={}",
        without_login(endpoint_key(base)),
        encode_path(id)
    )
}

/// Bytes of the login in `base` as spelled, including its `@` (ADR0272).
fn login_span(base: &str) -> Option<Range<usize>> {
    let start = authority_start(base);
    let rest = &base[start..];
    let host = url::Url::parse(base)
        .ok()
        .filter(|url| start > 0 && url.has_host());
    let backslash_ends = host.as_ref().is_none_or(url::Url::is_special);
    let authority = rest.trim_start_matches(['/', '\\']);
    let authority_end = rest.len() - authority.len()
        + authority
            .find(|c| matches!(c, '/' | '?' | '#') || (backslash_ends && c == '\\'))
            .unwrap_or(authority.len());
    // Without a host, only the last `@` surely follows the login.
    let plain_end = host.map_or(rest.len(), |_| authority_end);
    let plain = rest[..plain_end].rfind('@');
    // No HTTP host can contain an encoded `@`.
    let encoded = rest[..authority_end].rfind("%40");
    let at = plain.max(encoded)?;
    let end = start + at + if rest[at..].starts_with('@') { 1 } else { 3 };
    let mut login = rest[..at].chars().filter(|c| !is_dropped_by_parser(*c));
    // "https://@host" and "https://:@host" have an empty login.
    let empty = matches!((login.next(), login.next()), (None | Some(':'), None));
    (!empty).then_some(start..end)
}

/// Start of the text after a scheme and slashes; 0 when the text before `:` may be a user name.
fn authority_start(base: &str) -> usize {
    let Some((scheme, rest)) = base.split_once(':') else {
        return 0;
    };
    let name: String = scheme
        .trim_start_matches(|c| c <= ' ')
        .chars()
        .filter(|c| !is_dropped_by_parser(*c))
        .collect();
    // The parser accepts any number of slashes after these schemes.
    let special = ["http", "https", "ftp", "ws", "wss"]
        .iter()
        .any(|known| name.eq_ignore_ascii_case(known));
    let authority = if special {
        rest.trim_start_matches(|c| matches!(c, '/' | '\\') || is_dropped_by_parser(c))
    } else {
        rest.strip_prefix("//").unwrap_or(base)
    };
    base.len() - authority.len()
}

fn is_dropped_by_parser(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r')
}

/// The base URL for output: as spelled, without its login.
pub(crate) fn without_login(base: &str) -> Cow<'_, str> {
    login_span(base).map_or(Cow::Borrowed(base), |login| {
        Cow::Owned(format!("{}{}", &base[..login.start], &base[login.end..]))
    })
}

/// Reject a URL that would save a login in the config file. The error never repeats the URL.
pub(crate) fn refuse_login(url: &str, what: &str, field: Option<&str>) -> Result<()> {
    if login_span(url).is_none() {
        return Ok(());
    }
    Err(BzrError::InputValidation {
        message: format!(
            "{what} must not contain credentials: remove the user name and password \
             before '@' and configure an API key separately"
        ),
        field: field.map(str::to_owned),
        value: None,
    })
}

/// The base URL for requests. reqwest turns a login into a header, but leaves one that it cannot
/// decode in the URL, unsent and visible in its logs.
pub(crate) fn sendable(base: &str) -> Cow<'_, str> {
    let undecodable = |text: &str| {
        percent_encoding::percent_decode_str(text)
            .decode_utf8()
            .is_err()
    };
    let kept_by_client = url::Url::parse(base).is_ok_and(|url| {
        undecodable(url.username())
            || (url.username().is_empty() && url.password().is_some_and(undecodable))
    });
    if kept_by_client {
        without_login(base)
    } else {
        Cow::Borrowed(base)
    }
}

pub(crate) fn scheme(base: &str) -> Option<String> {
    url::Url::parse(base)
        .ok()
        .map(|url| url.scheme().to_owned())
}

/// Redirect identity requires a tuple origin; opaque URLs never share one.
pub(crate) fn same_tuple_origin(left: &url::Url, right: &url::Url) -> bool {
    let origin = left.origin();
    origin.is_tuple() && origin == right.origin()
}

pub(crate) fn origin_display(url: &url::Url) -> String {
    url.origin().ascii_serialization()
}

/// Diagnostic components only; this is not a request destination.
pub(crate) fn diagnostic_display(url: &url::Url) -> String {
    if !url.has_host() && login_span(url.as_str()).is_some() {
        // The parser put the login into the path.
        return origin_display(url);
    }
    format!("{}{}", origin_display(url), url.path())
}

#[cfg(test)]
#[path = "server_url_tests.rs"]
mod tests;

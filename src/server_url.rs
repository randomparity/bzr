//! Shared URL mechanics keep request, hostname, endpoint and web contracts distinct.

use std::borrow::Cow;
use std::cell::RefCell;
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
    LAST_BASE.with(|slot| *slot.borrow_mut() = shown_request(endpoint_key(base)));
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

/// The destination of a request that only reads a certificate, before the server is trusted: the
/// origin (ADR0273). The client refuses a URL without one and sends nothing.
pub(crate) fn certificate_request(base: &str) -> Cow<'_, str> {
    url::Url::parse(base)
        .ok()
        .filter(|url| url.has_host() && url.origin().is_tuple())
        .map_or(Cow::Borrowed(base), |url| Cow::Owned(origin_display(&url)))
}

/// Let the error of a request to a server URL name that URL, in its display form.
pub(crate) fn error_for(base: &str, error: reqwest::Error) -> reqwest::Error {
    match url::Url::parse(&for_display(base)) {
        Ok(url) => error.with_url(url),
        Err(_) => error,
    }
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
    // Remove a login first: the parser can split it (ADR0273).
    url::Url::parse(&without_login(base)).ok().filter(|url| {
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

/// Bytes of the first login in `base` as spelled, including its `@` (ADR0272/0273).
fn login_span(base: &str) -> Option<Range<usize>> {
    let mut start = authority_start(base);
    let mut url = parse_host(base, start);
    loop {
        if let Some(login) = login_at(base, start, url.as_ref()) {
            return Some(login);
        }
        // Without a host, `login_at` has searched all of the text.
        start = second_authority(base, start, url?.host_str()?)?;
        url = url::Url::parse(&format!("https://{}", &base[start..])).ok();
    }
}

/// The parsed URL if it has a host at `start`.
fn parse_host(base: &str, start: usize) -> Option<url::Url> {
    url::Url::parse(base)
        .ok()
        .filter(|url| start > 0 && url.has_host())
}

/// Start of the host part after a doubled scheme: `host` is one word, and slashes follow.
fn second_authority(base: &str, start: usize, host: &str) -> Option<usize> {
    let known = host == "http" || host == "https";
    let one_word = !host.contains('.') && !host.starts_with('[');
    let rest = &base[start..];
    let rest = &rest[rest.find(['/', '\\', '?', '#'])?..];
    let next = rest.trim_start_matches(|c| matches!(c, '/' | '\\') || is_dropped_by_parser(c));
    let slashes = rest[..rest.len() - next.len()].matches(['/', '\\']).count();
    let has_host = !next.is_empty() && !next.starts_with(['?', '#']);
    (one_word && has_host && slashes >= if known { 1 } else { 2 })
        .then_some(base.len() - next.len())
}

/// The login in the host part at `start`. `host` is the parsed URL, if it has a host.
fn login_at(base: &str, start: usize, host: Option<&url::Url>) -> Option<Range<usize>> {
    let rest = &base[start..];
    let backslash_ends = host.is_none_or(url::Url::is_special);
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

fn cut(base: &str, span: &Range<usize>) -> String {
    format!("{}{}", &base[..span.start], &base[span.end..])
}

/// The base URL as spelled, without logins. Output uses `for_display`; only links keep a query.
fn without_login(base: &str) -> Cow<'_, str> {
    login_span(base).map_or(Cow::Borrowed(base), |login| {
        Cow::Owned(without_login(&cut(base, &login)).into_owned())
    })
}

/// The base URL for output: as spelled, without logins, and with `...` in place of the content of
/// a query or fragment (ADR0273).
pub(crate) fn for_display(base: &str) -> Cow<'_, str> {
    if let Some(login) = login_span(base) {
        // Without a host, the text after the last `@` can belong to the query.
        return Cow::Owned(if base[login.clone()].contains(['?', '#']) {
            format!("{}?...", &base[..login.start])
        } else {
            for_display(&cut(base, &login)).into_owned()
        });
    }
    let fragment = base.find('#').unwrap_or(base.len());
    let query = base[..fragment].find('?').unwrap_or(fragment);
    if query == base.len() {
        return Cow::Borrowed(base);
    }
    Cow::Owned(format!(
        "{}{}{}",
        &base[..query],
        mark(&base[query..fragment]),
        mark(&base[fragment..])
    ))
}

/// `text` is empty or starts with `?` or `#`.
fn mark(text: &str) -> Cow<'_, str> {
    if text.len() > 1 {
        Cow::Owned(format!("{}...", &text[..1]))
    } else {
        Cow::Borrowed(text)
    }
}

thread_local! {
    /// The `shown_request` of the last server URL. Dispatch clears it (ADR0180).
    static LAST_BASE: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(crate) fn forget_last_base() {
    LAST_BASE.with(|slot| *slot.borrow_mut() = None);
}

/// The text that replaces each request URL in output if a part of the server URL's path, query or
/// fragment is hidden. A redirect can repeat that part in any place, so nothing of the request URL
/// is shown (ADR0273). The client sends an ordinary login as a header, so no request URL has it.
fn shown_request(base: &str) -> Option<String> {
    // As in a request: without the separator, the parser drops trailing spaces from the path.
    let separator = if base.contains(['?', '#']) { "" } else { "/" };
    let base = format!("{base}{separator}");
    let url = url::Url::parse(&base).ok()?;
    let shown = base_diagnostic(&base)?;
    let hidden = shown != format!("{}{}", origin_display(&url), url.path());
    hidden.then(|| format!("{}/...", shown.trim_end_matches('/')))
}

fn last_base() -> Option<String> {
    LAST_BASE.with(|slot| slot.borrow().clone())
}

/// A request URL for error text.
pub(crate) fn request_display(url: &url::Url) -> String {
    last_base().unwrap_or_else(|| without_login(url.as_str()).into_owned())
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
    if !kept_by_client {
        return Cow::Borrowed(base);
    }
    // Only the login that the client reads: other text is part of the request path.
    let start = authority_start(base);
    login_at(base, start, parse_host(base, start).as_ref())
        .map_or(Cow::Borrowed(base), |login| Cow::Owned(cut(base, &login)))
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

/// Diagnostic components of a request URL; this is not a request destination.
pub(crate) fn diagnostic_display(url: &url::Url) -> String {
    last_base().unwrap_or_else(|| origin_and_path(url, url.as_str()))
}

/// Diagnostic components of a server URL, with a mark for its query and fragment.
pub(crate) fn base_diagnostic(base: &str) -> Option<String> {
    let url = url::Url::parse(base).ok()?;
    let filled = |part: Option<&str>| part.is_some_and(|part| !part.is_empty());
    let query = if filled(url.query()) { "?..." } else { "" };
    let fragment = if filled(url.fragment()) { "#..." } else { "" };
    Some(format!("{}{query}{fragment}", origin_and_path(&url, base)))
}

/// `url` is parsed from `text`. The parser puts a login into the path if the URL has no host or a
/// doubled scheme.
fn origin_and_path(url: &url::Url, text: &str) -> String {
    let mut shown = origin_display(url);
    if url.has_host() || login_span(text).is_none() {
        if let Ok(clean) = url::Url::parse(&for_display(text)) {
            shown.push_str(clean.path());
        }
    }
    shown
}

#[cfg(test)]
#[path = "server_url_tests.rs"]
mod tests;

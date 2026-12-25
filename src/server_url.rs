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
    let shown = ShownBase::new(&format!("{}/", endpoint_key(base)));
    LAST_BASE.with(|slot| *slot.borrow_mut() = shown.filter(ShownBase::hides_text));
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

/// How output shows a server URL whose text it must partly hide.
struct ShownBase {
    /// The path as the parser reads it: it can hold a login after a doubled scheme.
    path: String,
    shown_path: String,
    query: &'static str,
    fragment: &'static str,
}

thread_local! {
    /// The server URL of the last request, if output hides a part of it. A request URL alone does
    /// not tell which part came from the server URL (ADR0273). Dispatch clears it (ADR0180).
    static LAST_BASE: RefCell<Option<ShownBase>> = const { RefCell::new(None) };
}

pub(crate) fn forget_last_base() {
    LAST_BASE.with(|slot| *slot.borrow_mut() = None);
}

impl ShownBase {
    fn new(base: &str) -> Option<Self> {
        let url = url::Url::parse(base).ok()?;
        // Requests add a separator to the base, also after an empty query.
        let filled = |text: Option<&str>| text.is_some_and(|text| !matches!(text, "" | "/"));
        // Without a host, the parser puts a login into the path.
        let has_path = url.has_host() || login_span(base).is_none();
        let shown = url::Url::parse(&for_display(base)).ok();
        Some(Self {
            path: url.path().to_owned(),
            shown_path: shown
                .filter(|_| has_path)
                .map_or_else(String::new, |shown| shown.path().to_owned()),
            query: if filled(url.query()) { "?..." } else { "" },
            fragment: if filled(url.fragment()) { "#..." } else { "" },
        })
    }

    fn hides_text(&self) -> bool {
        self.path != self.shown_path || !self.query.is_empty() || !self.fragment.is_empty()
    }

    /// Whether `url` is a redirect target that can repeat the hidden path in another form.
    fn may_be_repeated_in(&self, url: &url::Url) -> bool {
        self.path != self.shown_path && !url.path().starts_with(without_last_slash(&self.path))
    }

    /// Origin and path of a request to this server.
    fn request_path(&self, url: &url::Url) -> String {
        if self.may_be_repeated_in(url) {
            return format!("{}/...", origin_display(url));
        }
        match url.path().strip_prefix(without_last_slash(&self.path)) {
            Some(rest) => format!(
                "{}{}{rest}",
                origin_display(url),
                without_last_slash(&self.shown_path)
            ),
            None => origin_and_path(url),
        }
    }
}

fn without_last_slash(path: &str) -> &str {
    path.strip_suffix('/').unwrap_or(path)
}

/// A request URL for error text: only the parts that come from the server URL are hidden.
pub(crate) fn request_display(url: &url::Url) -> String {
    LAST_BASE.with(|slot| match &*slot.borrow() {
        Some(base) => {
            let own_query = url.query().filter(|_| base.query.is_empty());
            let own_query = own_query.map_or_else(String::new, |query| {
                if !query.is_empty() && base.may_be_repeated_in(url) {
                    "?...".to_owned()
                } else {
                    format!("?{query}")
                }
            });
            let path = base.request_path(url);
            format!("{path}{own_query}{}{}", base.query, base.fragment)
        }
        None => without_login(url.as_str()).into_owned(),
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
    LAST_BASE.with(|slot| match &*slot.borrow() {
        Some(base) => format!("{}{}{}", base.request_path(url), base.query, base.fragment),
        None => origin_and_path(url),
    })
}

/// Diagnostic components of a server URL, with a mark for its query and fragment.
pub(crate) fn base_diagnostic(base: &str) -> Option<String> {
    let url = url::Url::parse(base).ok()?;
    let shown = ShownBase::new(base)?;
    let origin = origin_display(&url);
    Some(format!(
        "{origin}{}{}{}",
        shown.shown_path, shown.query, shown.fragment
    ))
}

/// The parser puts a login into the path if the URL has no host or a doubled scheme.
fn origin_and_path(url: &url::Url) -> String {
    let mut shown = origin_display(url);
    if url.has_host() || login_span(url.as_str()).is_none() {
        if let Ok(clean) = url::Url::parse(&for_display(url.as_str())) {
            shown.push_str(clean.path());
        }
    }
    shown
}

#[cfg(test)]
#[path = "server_url_tests.rs"]
mod tests;

//! Shared URL mechanics keep request, hostname, endpoint and web contracts distinct.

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

pub(crate) fn bug_web_url(base: &str, id: &str) -> String {
    format!("{}/show_bug.cgi?id={}", endpoint_key(base), encode_path(id))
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
    format!("{}{}", origin_display(url), url.path())
}

#[cfg(test)]
#[path = "server_url_tests.rs"]
mod tests;

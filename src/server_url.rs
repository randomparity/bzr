//! Request destinations share URL path operations; identity and display have separate owners.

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

#[cfg(test)]
#[path = "server_url_tests.rs"]
mod tests;

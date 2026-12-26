/// Check if an error message string contains TLS-related keywords.
pub(crate) fn looks_like_tls_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("cert") || lower.contains("ssl") || lower.contains("tls")
}

/// Pure predicate underlying [`is_tls_cert_error`], split out so the
/// connect-and-TLS-keyword logic can be unit tested without a live
/// `reqwest::Error` (which has no public constructor). Also called directly by
/// `format_http_error` to avoid recomputing the error chain.
pub(crate) fn is_connect_tls_error(is_connect: bool, error_chain: &str) -> bool {
    is_connect && looks_like_tls_error(error_chain)
}

/// Check if a reqwest error looks like a TLS certificate verification failure.
pub(crate) fn is_tls_cert_error(err: &reqwest::Error) -> bool {
    is_connect_tls_error(err.is_connect(), &crate::error::format_error_chain(err))
}

/// Invocation policy for certificate verification refusals.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum TlsErrorPolicy {
    #[default]
    Ordinary,
    Terminal,
}

impl TlsErrorPolicy {
    pub(crate) fn for_no_input(no_input: bool) -> Self {
        if no_input {
            Self::Terminal
        } else {
            Self::Ordinary
        }
    }

    pub(crate) fn blocks_http_recovery(self, error: &reqwest::Error) -> bool {
        match self {
            Self::Ordinary => false,
            Self::Terminal => {
                let Some(cause) = std::error::Error::source(error) else {
                    return false;
                };
                is_connect_tls_error(error.is_connect(), &crate::error::format_error_chain(cause))
                    || super::pin_failure::classify_http_cause(error).is_some()
            }
        }
    }

    pub(crate) fn blocks_recovery(self, error: &crate::error::BzrError) -> bool {
        if let Self::Ordinary = self {
            return false;
        }
        if let crate::error::BzrError::Http(error) = error {
            return self.blocks_http_recovery(error);
        }
        if let crate::error::BzrError::PinMismatch { .. }
        | crate::error::BzrError::IssuerChanged { .. } = error
        {
            return true;
        }
        false
    }

    pub(crate) fn map_error(
        self,
        error: crate::error::BzrError,
        server: &str,
    ) -> crate::error::BzrError {
        if let Self::Terminal = self {
            if let crate::error::BzrError::Http(http) = &error {
                if let Some(failure) = super::pin_failure::classify_http_cause(http) {
                    return failure.into_error(server);
                }
            }
        }
        error
    }
}

/// Whether a failed connection refused the server's certificate, pin or issuer.
///
/// [`is_tls_cert_error`] also matches a handshake that ended before a verdict. This check leaves
/// out the errors that prove such an end, and keeps every other match: when in doubt, the user
/// must see the certificate error.
pub(crate) fn refuses_certificate(error: &reqwest::Error) -> bool {
    TlsErrorPolicy::Terminal.blocks_http_recovery(error) && !ended_without_verdict(error)
}

/// The server closed the connection, rejected the handshake, or shares no TLS parameters with bzr.
fn ended_without_verdict(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut closed = false;
    let mut next = Some(error);
    while let Some(cause) = next {
        if let Some(tls) = cause.downcast_ref::<rustls::Error>() {
            return matches!(
                tls,
                rustls::Error::AlertReceived(_) | rustls::Error::PeerIncompatible(_)
            );
        }
        next = cause.source();
        // `source` of an `io::Error` skips the error that it wraps.
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            closed |= io.kind() == std::io::ErrorKind::UnexpectedEof;
            if let Some(inner) = io.get_ref() {
                next = Some(inner);
            }
        }
    }
    closed
}

/// Hint text appended to TLS certificate errors.
pub(crate) const TLS_HINT: &str =
    "\n  hint: to trust this server's certificate, re-run interactively,\n    \
     or pre-pin with:  bzr config set-server <NAME> --tls-pin-now\n    \
     or provide a CA:  bzr config set-server <NAME> --tls-ca-cert <PATH>\n    \
     or skip verification: bzr config set-server <NAME> --tls-insecure";

/// Append a TLS trust hint to a message when a certificate error is detected.
pub(crate) fn tls_hint(base_msg: &str, err: &reqwest::Error) -> String {
    let mut msg = base_msg.to_string();
    if is_tls_cert_error(err) {
        msg.push_str(TLS_HINT);
    }
    msg
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

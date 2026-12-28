use std::path::PathBuf;
use std::sync::Arc;

pub(crate) mod error;
pub(crate) mod fingerprint;
pub(crate) mod pin_failure;
pub(crate) mod tofu;
pub(crate) mod verifier;

pub(crate) use error::{
    is_connect_tls_error, is_tls_cert_error, refuses_certificate, tls_hint, TlsErrorPolicy,
    TLS_HINT,
};

/// Get the default crypto provider, falling back to ring.
pub(crate) fn default_provider() -> Arc<rustls::crypto::CryptoProvider> {
    rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| {
            #[expect(
                deprecated,
                reason = "Keep the ring fallback until a separate provider migration"
            )]
            Arc::new(rustls::crypto::ring::default_provider())
        })
}

/// Create a `rustls::ConfigBuilder` with the default provider and safe
/// protocol versions. Shared by the custom CA and pin verifier builders and
/// the server certificate probe.
pub(crate) fn base_tls_builder(
    context: &str,
) -> crate::error::Result<rustls::ConfigBuilder<rustls::ClientConfig, rustls::WantsVerifier>> {
    rustls::ClientConfig::builder_with_provider(default_provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| {
            crate::error::BzrError::config(format!("failed to configure TLS {context}: {e}"))
        })
}

/// TLS configuration for a server connection.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TlsConfig {
    pub insecure: bool,
    pub ca_cert_path: Option<PathBuf>,
    pub pin_sha256: Option<String>,
    /// Base64-encoded raw DER bytes of the pinned issuer SEQUENCE.
    pub pin_issuer_der: Option<String>,
    pub server_name: Option<String>,
}

enum Verification {
    Default,
    Insecure,
    Custom(verifier::PreparedVerifier),
}

impl Verification {
    fn prepare(config: &TlsConfig) -> crate::error::Result<Self> {
        if config.insecure {
            return Ok(Self::Insecure);
        }
        if let Some(ca_path) = &config.ca_cert_path {
            return verifier::prepare_ca_cert_verifier(ca_path).map(Self::Custom);
        }
        if let Some(pin) = &config.pin_sha256 {
            return verifier::prepare_pin_verifier(
                pin,
                config.pin_issuer_der.as_deref(),
                config.server_name.as_deref().unwrap_or("unknown"),
            )
            .map(Self::Custom);
        }
        Ok(Self::Default)
    }
}

/// Redirect history length at which the API client refuses another hop.
const MAX_REDIRECTS: usize = 10;

fn validate_redirect(previous: &[reqwest::Url], target: &reqwest::Url) -> Result<(), String> {
    if !previous
        .first()
        .is_some_and(|initial| crate::server_url::same_tuple_origin(initial, target))
    {
        if previous.first().is_some_and(|initial| {
            initial.scheme() == "http"
                && target.scheme() == "https"
                && initial.host_str() == target.host_str()
                && (initial.port() == target.port()
                    || initial.port_or_known_default() == target.port_or_known_default())
        }) {
            let target = crate::server_url::origin_display(target);
            return Err(format!(
                "refusing to follow redirect to {target}: server redirects to HTTPS; \
                 configure the server URL with https:// to avoid sending credentials over HTTP"
            ));
        }
        let target = crate::server_url::origin_display(target);
        return Err(format!(
            "refusing to follow cross-origin redirect to {target} (would leak credentials)"
        ));
    }
    if previous.len() >= MAX_REDIRECTS {
        return Err(format!("exceeded {MAX_REDIRECTS} redirects"));
    }
    Ok(())
}

tokio::task_local! {
    static FOLLOWED_REDIRECT: std::cell::Cell<bool>;
}

/// The final URL alone cannot distinguish a PUT from a redirected GET to
/// that same URL. Observe the policy only while polling this request.
pub(crate) async fn observe_redirects<T>(request: impl AsyncFnOnce() -> T) -> (T, bool) {
    FOLLOWED_REDIRECT
        .scope(std::cell::Cell::new(false), async {
            let result = request().await;
            (result, FOLLOWED_REDIRECT.with(std::cell::Cell::get))
        })
        .await
}

fn same_origin_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        match validate_redirect(attempt.previous(), attempt.url()) {
            Ok(()) => {
                // Ordinary requests have no observer.
                let _ = FOLLOWED_REDIRECT.try_with(|seen| seen.set(true));
                attempt.follow()
            }
            Err(error) => attempt.error(error),
        }
    })
}

/// Build a `reqwest::Client` with the configured TLS verification mode.
/// Used for real API calls; follows only same-origin redirects so credentials
/// cannot reach another origin (see
/// [`same_origin_redirect_policy`]).
pub fn build_tls_client(
    config: &TlsConfig,
    request_timeout: std::time::Duration,
) -> crate::error::Result<reqwest::Client> {
    build_client(
        &Verification::prepare(config)?,
        request_timeout,
        same_origin_redirect_policy(),
    )
}

/// Build a `reqwest::Client` with the configured TLS verification mode and
/// automatic redirects disabled.
pub(crate) fn build_no_redirect_tls_client(
    config: &TlsConfig,
    request_timeout: std::time::Duration,
) -> crate::error::Result<reqwest::Client> {
    build_client(
        &Verification::prepare(config)?,
        request_timeout,
        reqwest::redirect::Policy::none(),
    )
}

/// Build the ordinary and strict HTTP clients for the same trust profile.
pub(crate) fn build_tls_client_pair(
    config: &TlsConfig,
    request_timeout: std::time::Duration,
) -> crate::error::Result<(reqwest::Client, reqwest::Client)> {
    let verification = Verification::prepare(config)?;
    let ordinary = build_client(
        &verification,
        request_timeout,
        same_origin_redirect_policy(),
    )?;
    let strict = build_client(
        &verification,
        request_timeout,
        reqwest::redirect::Policy::none(),
    )?;
    Ok((ordinary, strict))
}

fn build_client(
    verification: &Verification,
    request_timeout: std::time::Duration,
    redirect: reqwest::redirect::Policy,
) -> crate::error::Result<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .connect_timeout(crate::http::CONNECT_TIMEOUT)
        .timeout(request_timeout)
        .redirect(redirect);
    let builder = match verification {
        Verification::Default => builder,
        Verification::Insecure => builder.danger_accept_invalid_certs(true),
        Verification::Custom(prepared) => {
            // Finalization gives each HTTP client its own TLS session state.
            builder.use_preconfigured_tls(prepared.clone().with_no_client_auth())
        }
    };
    builder.build().map_err(crate::error::BzrError::Http)
}

/// Build a `reqwest::Client` for cert-detection probes.
///
/// Same TLS verification mode as `build_tls_client`, but redirects are
/// disabled so the probe only validates the certificate presented by the
/// configured URL itself. Following a redirect off-host would surface a
/// TLS error (or pin mismatch) for an endpoint the user did not
/// configure, and any subsequent prompt would describe one host while
/// trusting another.
pub(crate) fn build_probe_client(
    config: &TlsConfig,
    request_timeout: std::time::Duration,
) -> crate::error::Result<reqwest::Client> {
    build_no_redirect_tls_client(config, request_timeout)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

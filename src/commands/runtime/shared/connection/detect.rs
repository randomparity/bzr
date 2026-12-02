//! Server-settings detection and persistence glue: running the auth/version
//! probes (with or without credentials), persisting detected settings under
//! the config lock, and the TOFU/rotation-aware detection wrapper.

use crate::client::BugzillaClient;
use crate::client::DetectedServerSettings;
use crate::config::{
    Config, ConfigChange, ConfigValidation, ServerConfig, AUTH_METHOD_SOURCE_DETECTED,
    AUTH_METHOD_SOURCE_PINNED,
};
use crate::error::Result;
use crate::tls::TlsConfig;
use crate::types::transport::AuthMethod;

use super::target::ConnectContext;
use super::tls_trust::classify_and_handle_tls_failure;

/// The explicit operator choice, if the profile has both a method and its pin marker.
pub(super) fn pinned_auth_method(server: &ServerConfig) -> Option<AuthMethod> {
    server
        .auth_method
        .filter(|_| server.auth_method_source.as_deref() == Some(AUTH_METHOD_SOURCE_PINNED))
}

/// Persist detected server settings to config under the lock.
/// Persists `auth_method` when `persist_auth` is true and detection produced
/// one and the operator has not since pinned a new choice. Mode and version
/// require successful version detection. The auth stamp requires that the method was
/// genuinely probed (`auth_method_probed`) — a transport fallback stays unstamped
/// and is retried on the next connect (ADR-0069). Emits one `warn` when a
/// re-detection overturns a previously persisted method.
///
/// A removed or repointed profile skips persistence under the lock.
pub(super) fn persist_detected_settings(
    ctx: &ConnectContext,
    settings: &DetectedServerSettings,
    persist_auth: bool,
) -> Result<()> {
    let server_name = ctx.server_name.as_str();
    let probed_url = ctx.url.trim_end_matches('/');
    let config_path = ctx.config_path_override.as_deref();
    Config::update_locked_if_at(config_path, ConfigValidation::Required, |config| {
        let Some(srv) = config
            .servers
            .get_mut(server_name)
            .filter(|srv| srv.url.trim_end_matches('/') == probed_url)
        else {
            tracing::debug!(
                "server '{server_name}' removed or repointed; skipping settings persist"
            );
            return Ok(ConfigChange::Skip);
        };
        let mut change = ConfigChange::Skip;
        let new_auth_pin =
            pinned_auth_method(srv).is_some_and(|method| Some(method) != ctx.initial_auth_pin);
        if persist_auth && !new_auth_pin {
            if let Some(auth_method) = settings.auth_method {
                warn_on_auth_method_change(server_name, srv.auth_method, auth_method);
                change.set(&mut srv.auth_method, Some(auth_method));
                // A transport fallback clears a stale stamp so the next connection retries.
                let source = settings
                    .auth_method_probed
                    .then(|| AUTH_METHOD_SOURCE_DETECTED.to_owned());
                change.set(&mut srv.auth_method_source, source);
            }
        }
        if settings.server_version.is_some() {
            change.set(&mut srv.api_mode, Some(settings.api_mode));
            change.set(&mut srv.server_version, settings.server_version.clone());
        }
        Ok(change)
    })?;
    Ok(())
}

/// Announce a re-detection that overturned a persisted `auth_method`.
///
/// This is the only user-visible signal that an upgrade changed how a server is
/// authenticated: the stale value produced partial results with exit 0 and no
/// diagnostic (ADR-0059), so the correction must not be silent either. Silent
/// when nothing changed, or on the first detection for a server, so a normal
/// connect stays quiet.
///
/// The message describes how to pin the old method rather than spelling out a
/// runnable command: `config set-server` replaces an entry rather than merging
/// into it, so a command short enough to log would drop the server's credential
/// and TLS settings if pasted.
fn warn_on_auth_method_change(
    server_name: &str,
    previous: Option<AuthMethod>,
    detected: AuthMethod,
) {
    let Some(previous) = previous else { return };
    if previous == detected {
        return;
    }
    tracing::warn!(
        "server '{server_name}': re-detected auth method {detected} (was {previous}); \
         if {previous} was deliberate, re-run the full `bzr config set-server {server_name}` \
         line that created this server with `--auth-method {previous}` added — set-server \
         replaces the entry, so keep its existing credential, email and TLS flags"
    );
}

/// Detect server settings and build a client, persisting the detected
/// settings to config. Shared tail logic for TOFU and pin rotation flows.
pub(super) async fn detect_and_build_client(
    ctx: &ConnectContext,
    tls_config: &TlsConfig,
) -> Result<BugzillaClient> {
    let settings = detect_settings(ctx, tls_config).await?;
    ctx.persist_settings(&settings, true)?;
    let api_mode = ctx.api_override.unwrap_or(settings.api_mode);
    ctx.build_client(settings.auth_method, api_mode, tls_config)
}

pub(super) async fn detect_settings(
    ctx: &ConnectContext,
    tls_config: &TlsConfig,
) -> Result<DetectedServerSettings> {
    if let Some(api_key) = ctx.api_key.as_deref() {
        crate::client::detect_server_settings(
            &ctx.url,
            api_key,
            ctx.email_hint(),
            tls_config,
            ctx.request_timeout,
        )
        .await
    } else {
        crate::client::detect_server_settings_without_auth(
            &ctx.url,
            tls_config,
            ctx.request_timeout,
        )
        .await
    }
}

/// Run `detect_server_settings` and handle TLS errors with TOFU or
/// pin rotation flows as appropriate.
pub(super) async fn detect_with_tofu_fallback(
    ctx: &ConnectContext,
    tls_config: &TlsConfig,
) -> Result<DetectOrClient> {
    let err = match detect_settings(ctx, tls_config).await {
        Ok(settings) => return Ok(DetectOrClient::Settings(settings)),
        Err(e) => e,
    };
    match classify_and_handle_tls_failure(&err, ctx, tls_config).await? {
        Some(client) => Ok(DetectOrClient::Client(Box::new(client))),
        None => Err(err),
    }
}

/// Either detected settings (continue normal flow) or a fully-built
/// client (TOFU/rotation handled everything).
pub(super) enum DetectOrClient {
    Settings(DetectedServerSettings),
    Client(Box<BugzillaClient>),
}

#[cfg(test)]
#[path = "detect_tests.rs"]
mod tests;

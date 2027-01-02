//! Server-settings detection and persistence glue: running the auth/version
//! probes (with or without credentials), persisting detected settings under
//! the config lock, and the TOFU/rotation-aware detection wrapper.

use crate::client::BugzillaClient;
use crate::client::DetectedServerSettings;
use crate::config::{
    Config, ConfigChange, ConfigValidation, LegacyRefresh, AUTH_METHOD_SOURCE_DETECTED,
};
use crate::error::Result;
use crate::tls::TlsConfig;
use crate::types::transport::AuthMethod;

use super::target::ConnectContext;
use super::tls_trust::classify_and_handle_tls_failure;

/// Merge observed settings into the same endpoint's locked profile.
pub(super) fn persist_detected_settings(
    ctx: &ConnectContext,
    settings: &DetectedServerSettings,
    persist_auth: bool,
) -> Result<()> {
    let server_name = ctx.server_name.as_str();
    let mut prior_method = None;
    Config::update_locked_if_at(
        ctx.config_path_override.as_deref(),
        ConfigValidation::Required,
        |config| {
            let Some(server) = config.servers.get_mut(server_name) else {
                return Ok(ConfigChange::Skip);
            };
            let pinned = server.pinned_auth_method().is_some();
            let explicit_mode = server.api_mode.is_some();
            let Some(cache) = server.discovery_mut(&ctx.url) else {
                return Ok(ConfigChange::Skip);
            };
            let mut change = ConfigChange::Skip;
            if let Some(method) = settings.auth_method.filter(|_| persist_auth && !pinned) {
                if settings.auth_method_probed {
                    prior_method = cache.previous_auth_for_diagnostic();
                    change.set(&mut cache.auth_method, Some(method));
                    change.set(
                        &mut cache.auth_method_source,
                        Some(AUTH_METHOD_SOURCE_DETECTED.to_owned()),
                    );
                    change.set(&mut cache.legacy_auth_method, None);
                } else if method == AuthMethod::Header
                    && cache.confirmed_auth() == ctx.initial_cached_auth
                {
                    change.set(&mut cache.auth_method, Some(method));
                    change.set(&mut cache.auth_method_source, None);
                }
            }
            if let Some(version) = &settings.server_version {
                change.set(&mut cache.api_mode, Some(settings.api_mode));
                change.set(&mut cache.server_version, Some(version.clone()));
            }
            let has_mode = explicit_mode || cache.version().is_some();
            let has_auth = pinned || cache.confirmed_auth().is_some();
            let mut refresh = cache.legacy_refresh.clone();
            refresh.retain(|kind| match kind {
                LegacyRefresh::AnonymousMode => !has_mode,
                LegacyRefresh::ApiKeySettings => !has_mode || !has_auth,
            });
            change.set(&mut cache.legacy_refresh, refresh);
            Ok(change)
        },
    )?;
    if let Some(method) = settings.auth_method.filter(|_| settings.auth_method_probed) {
        warn_on_auth_method_change(server_name, prior_method, method);
    }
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
pub(super) fn warn_on_auth_method_change(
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
    let api_mode = ctx.mode_after_detection(&settings);
    let pinned = ctx.api_key.as_ref().and(ctx.initial_auth_pin);
    ctx.build_client(pinned.or(settings.auth_method), api_mode, tls_config)
}

pub(super) async fn detect_settings(
    ctx: &ConnectContext,
    tls_config: &TlsConfig,
) -> Result<DetectedServerSettings> {
    if let Some(api_key) = ctx.api_key.as_deref() {
        if let Some(method) = ctx.initial_auth_pin {
            return if ctx.no_input {
                crate::client::auth::detect_version_with_auth_method_no_input(
                    &ctx.url,
                    api_key,
                    method,
                    tls_config,
                    ctx.request_timeout,
                )
                .await
            } else {
                crate::client::detect_version_with_auth_method(
                    &ctx.url,
                    api_key,
                    method,
                    tls_config,
                    ctx.request_timeout,
                )
                .await
            };
        }
        if ctx.no_input {
            crate::client::auth::detect_server_settings_checked(
                &ctx.url,
                api_key,
                ctx.email_hint(),
                tls_config,
                ctx.request_timeout,
            )
            .await
        } else {
            crate::client::detect_server_settings(
                &ctx.url,
                api_key,
                ctx.email_hint(),
                tls_config,
                ctx.request_timeout,
            )
            .await
        }
    } else if ctx.no_input {
        crate::client::auth::detect_server_settings_without_auth_no_input(
            &ctx.url,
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

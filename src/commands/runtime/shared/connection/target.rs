//! Connection-target resolution: turning a [`CommandContext`] (inline
//! `--server-url` or named config server) into a [`ConnectContext`] plus its
//! TLS config and any cached auth/mode, and the per-target persistence and
//! client-construction helpers that hang off [`ConnectContext`].

use std::path::{Path, PathBuf};

use crate::client::BugzillaClient;
use crate::client::DetectedServerSettings;
use crate::commands::runtime::invocation::inline_server::{InlineServer, INLINE_SERVER_NAME};
use crate::commands::runtime::invocation::CommandContext;
use crate::config::{Config, ConfigChange, ConfigValidation, ServerConfig};
use crate::credentials::ResolvedCredential;
use crate::error::Result;
use crate::tls::TlsConfig;
use crate::types::transport::{ApiMode, AuthMethod};

use super::detect::{persist_detected_settings, pinned_auth_method};

pub(super) struct ConnectContext {
    pub(super) server_name: String,
    pub(super) url: String,
    /// Explicit auth choice when this target was resolved, for the locked settings write.
    pub(super) initial_auth_pin: Option<AuthMethod>,
    pub(super) api_key: Option<String>,
    pub(super) token: Option<String>,
    pub(super) email: Option<String>,
    pub(super) api_override: Option<ApiMode>,
    pub(super) request_timeout: std::time::Duration,
    pub(super) retry_max: u32,
    pub(super) config_path_override: Option<PathBuf>,
    /// Whether detected settings (and TOFU pins) may be written back to the
    /// config file. `false` for an inline `--server-url` server, which has no
    /// config entry and must leave the filesystem untouched.
    pub(super) persist: bool,
}

impl ConnectContext {
    pub(super) fn email_hint(&self) -> Option<&str> {
        self.email.as_deref()
    }

    /// Persist detected settings to config, unless this is an ephemeral
    /// (inline) server — in which case it is a no-op so a stateless invocation
    /// writes nothing to disk.
    pub(super) fn persist_settings(
        &self,
        settings: &DetectedServerSettings,
        persist_auth: bool,
    ) -> Result<()> {
        if self.persist {
            persist_detected_settings(self, settings, persist_auth)?;
        }
        Ok(())
    }

    /// Apply `mutator` to the config under the lock, unless this is an ephemeral
    /// (inline) server. Routes the TOFU/rotation pin writes through the same
    /// `persist` gate as [`Self::persist_settings`]. The locked lookup also binds
    /// the decision to the captured endpoint, since a profile can be repointed
    /// while its trust prompt is open.
    pub(super) fn persist_pin_update(
        &self,
        mutator: impl FnOnce(&mut ServerConfig) -> ConfigChange,
    ) -> Result<()> {
        if self.persist {
            Config::update_locked_if_at(
                self.config_path_override.as_deref(),
                ConfigValidation::Required,
                |config| {
                    Ok(config
                        .servers
                        .get_mut(&self.server_name)
                        .filter(|server| {
                            server.url.trim_end_matches('/') == self.url.trim_end_matches('/')
                        })
                        .map_or(ConfigChange::Skip, mutator))
                },
            )?;
        }
        Ok(())
    }

    pub(super) fn hostname(&self) -> String {
        extract_hostname(&self.url)
    }

    pub(super) fn build_client(
        &self,
        auth_method: Option<AuthMethod>,
        api_mode: ApiMode,
        tls_config: &TlsConfig,
    ) -> Result<BugzillaClient> {
        let mut client = BugzillaClient::new(crate::client::BugzillaClientConfig {
            base_url: &self.url,
            credential: self.api_key.as_deref(),
            token: self.token.as_deref(),
            auth_method,
            api_mode,
            email_hint: self.email_hint(),
            server_name: &self.server_name,
            tls_config,
            request_timeout: self.request_timeout,
            retry_max: self.retry_max,
        })?;
        if self.initial_auth_pin.is_none() {
            client.allow_rest_read_auth_alternate();
        }
        client.config_path.clone_from(&self.config_path_override);
        Ok(client)
    }
}

/// Extract the hostname from a URL string, falling back to the raw URL
/// if parsing fails.
pub(super) fn extract_hostname(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(String::from))
        .unwrap_or_else(|| url.to_string())
}

pub(super) fn server_tls_config(server: &ServerConfig, server_name: &str) -> TlsConfig {
    TlsConfig {
        insecure: server.tls_insecure,
        ca_cert_path: server.tls_ca_cert.clone(),
        pin_sha256: server.tls_pin_sha256.clone(),
        pin_issuer_der: server.tls_pin_issuer_der.clone(),
        server_name: Some(server_name.to_string()),
    }
}

/// A resolved connection target: the [`ConnectContext`] plus the TLS config and
/// any cached auth/mode. Produced from either an inline `--server-url`
/// definition or a named config server.
pub(super) struct ConnectTarget {
    pub(super) ctx: ConnectContext,
    pub(super) tls_config: TlsConfig,
    pub(super) tls_insecure_acknowledged: bool,
    pub(super) cached_auth: Option<AuthMethod>,
    pub(super) cached_mode: Option<ApiMode>,
    pub(super) pin_current_cert: bool,
    /// Whether this target has a cached `auth_method` that was withheld only
    /// because its provenance stamp is missing or unrecognised (ADR-0066).
    ///
    /// Such a server connected without touching the config file before the
    /// stamp existed, so failing it outright when the stamp cannot be written
    /// back would turn a working read-only-config deployment into a permanent
    /// error. The re-detection still runs; only its persistence is best-effort.
    pub(super) auth_stamp_refresh: bool,
}

/// Resolve the connection target. When an inline server is set on the command
/// context, builds an ephemeral, never-persisted target and skips the config
/// file entirely — so a fully stateless invocation needs no config. Otherwise
/// loads config and resolves the named (or default) server.
pub(super) async fn resolve_connect_target(command: &CommandContext) -> Result<ConnectTarget> {
    let api_override = command.api();
    if let Some(inline) = command.inline_server() {
        return resolve_inline_target(command, inline, api_override);
    }
    resolve_config_target(command, api_override).await
}

fn resolve_inline_target(
    command: &CommandContext,
    inline: &InlineServer,
    api_override: Option<ApiMode>,
) -> Result<ConnectTarget> {
    let mut srv = match inline.api_key_env.as_ref() {
        Some(api_key_env) => ServerConfig::from_url_with_env_key(
            inline.url.clone(),
            api_key_env.clone(),
            inline.email.clone(),
        ),
        None => ServerConfig {
            url: inline.url.clone(),
            email: inline.email.clone(),
            ..ServerConfig::default()
        },
    };
    srv.tls_insecure = inline.tls.insecure;
    srv.tls_ca_cert.clone_from(&inline.tls.ca_cert_path);
    srv.tls_pin_sha256.clone_from(&inline.tls.pin_sha256);
    srv.validate(INLINE_SERVER_NAME)?;

    let tls_config = server_tls_config(&srv, INLINE_SERVER_NAME);
    let ctx = ConnectContext {
        server_name: INLINE_SERVER_NAME.to_string(),
        url: srv.url.clone(),
        initial_auth_pin: None,
        api_key: crate::credentials::resolve_optional_api_key(&srv, INLINE_SERVER_NAME)?,
        token: None,
        email: srv.email.clone(),
        api_override,
        request_timeout: command.request_timeout(),
        retry_max: command.retry_max(),
        config_path_override: None,
        persist: false,
    };
    Ok(ConnectTarget {
        ctx,
        tls_config,
        tls_insecure_acknowledged: false,
        cached_auth: None,
        cached_mode: None,
        pin_current_cert: inline.tls.pin_now,
        auth_stamp_refresh: false,
    })
}

async fn resolve_config_target(
    command: &CommandContext,
    api_override: Option<ApiMode>,
) -> Result<ConnectTarget> {
    let mut config = Config::load_at(command.config_path_override())?;
    let mut config_path = command.config_path_override().map(Path::to_path_buf);
    if config
        .resolve_server(command.server())?
        .1
        .api_key_command
        .is_some()
    {
        let trusted_path = Config::trusted_command_path_at(command.config_path_override())?;
        // A verified alias can move after the check. Read every connection input from
        // the operator's standard path, including the URL, TLS policy and default name.
        config = Config::load_at(Some(&trusted_path))?;
        command.verify_inferred_server(&config)?;
        config_path = Some(trusted_path);
    }
    let (server_name, srv) = config.resolve_server(command.server())?;
    let tls_config = server_tls_config(srv, server_name);
    let credential =
        crate::credentials::resolve_optional_credential(srv, server_name, command.command_cache())
            .await?;
    let (api_key, token) = match credential {
        Some(ResolvedCredential::ApiKey(value)) => (Some(value), None),
        Some(ResolvedCredential::Token(value)) => (None, Some(value)),
        None => (None, None),
    };
    // A cached auth method is trusted only while its provenance stamp names a
    // marker this build knows (ADR-0066). An unstamped value may predate the
    // differential probe and be silently wrong for this server, so report no
    // cached auth and let the caller's detect arm re-probe and re-stamp it.
    let auth_trusted = srv.auth_method_is_trusted();
    let cached_auth = if api_key.is_some() && auth_trusted {
        srv.auth_method
    } else {
        None
    };
    let auth_stamp_refresh = api_key.is_some() && srv.auth_method.is_some() && !auth_trusted;
    let ctx = ConnectContext {
        server_name: server_name.to_string(),
        url: srv.url.clone(),
        initial_auth_pin: pinned_auth_method(srv),
        api_key,
        token,
        email: srv.email.clone(),
        api_override,
        request_timeout: command.request_timeout(),
        retry_max: command.retry_max(),
        config_path_override: config_path,
        persist: true,
    };
    Ok(ConnectTarget {
        ctx,
        tls_config,
        tls_insecure_acknowledged: srv.tls_insecure_acknowledged,
        cached_auth,
        cached_mode: srv.api_mode,
        pin_current_cert: false,
        auth_stamp_refresh,
    })
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;

//! Connection-target resolution: turning a [`CommandContext`] (inline
//! `--server-url` or named config server) into a [`ConnectContext`] plus its
//! TLS config and any cached auth/mode, and the per-target persistence and
//! client-construction helpers that hang off [`ConnectContext`].

use std::path::{Path, PathBuf};

use crate::client::BugzillaClient;
use crate::client::DetectedServerSettings;
use crate::commands::runtime::invocation::inline_server::{InlineServer, INLINE_SERVER_NAME};
use crate::commands::runtime::invocation::CommandContext;
use crate::config::{Config, ConfigChange, ConfigValidation, LegacyRefresh, ServerConfig};
use crate::credentials::ResolvedCredential;
use crate::error::Result;
use crate::tls::TlsConfig;
use crate::types::transport::{ApiMode, AuthMethod};

use super::detect::{persist_detected_settings, warn_on_auth_method_change};

pub(super) struct ConnectContext {
    pub(super) server_name: String,
    pub(super) url: String,
    /// Explicit auth choice when this target was resolved, for the locked settings write.
    pub(super) initial_auth_pin: Option<AuthMethod>,
    pub(super) initial_cached_auth: Option<AuthMethod>,
    pub(super) prior_auth_for_diagnostic: Option<AuthMethod>,
    pub(super) bound_mode: Option<ApiMode>,
    pub(super) best_effort_settings: bool,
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
    pub(super) no_input: bool,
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
        if !self.persist {
            return Ok(());
        }
        match persist_detected_settings(self, settings, persist_auth) {
            Err(error) if self.best_effort_settings => {
                if let Some(method) = settings.auth_method.filter(|_| {
                    persist_auth && settings.auth_method_probed && self.initial_auth_pin.is_none()
                }) {
                    warn_on_auth_method_change(
                        &self.server_name,
                        self.prior_auth_for_diagnostic,
                        method,
                    );
                }
                tracing::warn!(
                    "could not record re-detected auth or version settings for server '{}': {error}; \
                     continuing with the detected values, which will be detected again next run",
                    self.server_name
                );
                Ok(())
            }
            result => result,
        }
    }

    pub(super) fn mode_after_detection(&self, settings: &DetectedServerSettings) -> ApiMode {
        let observed = settings.server_version.as_ref().map(|_| settings.api_mode);
        self.api_override
            .or(observed)
            .or(self.bound_mode)
            .unwrap_or(settings.api_mode)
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
        client.set_tls_error_policy(crate::tls::TlsErrorPolicy::for_no_input(self.no_input));
        client.pinned_auth_method = self.initial_auth_pin;
        if self.initial_auth_pin.is_none() {
            client.allow_rest_read_auth_alternate();
        }
        client.api_mode_explicit = self.api_override.is_some();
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
        initial_cached_auth: None,
        prior_auth_for_diagnostic: None,
        bound_mode: None,
        best_effort_settings: false,
        api_key: crate::credentials::resolve_optional_api_key(&srv, INLINE_SERVER_NAME)?,
        token: None,
        email: srv.email.clone(),
        api_override,
        request_timeout: command.request_timeout(),
        retry_max: command.retry_max(),
        config_path_override: None,
        persist: false,
        no_input: command.no_input(),
    };
    Ok(ConnectTarget {
        ctx,
        tls_config,
        tls_insecure_acknowledged: false,
        cached_auth: None,
        cached_mode: None,
        pin_current_cert: inline.tls.pin_now,
    })
}

async fn resolve_config_target(
    command: &CommandContext,
    api_override: Option<ApiMode>,
) -> Result<ConnectTarget> {
    let selected_server = command.selected_server()?;
    let mut config = Config::load_at(command.config_path_override())?;
    let mut config_path = command.config_path_override().map(Path::to_path_buf);
    reject_command_input(command, config.resolve_server(selected_server)?.1)?;
    if config
        .resolve_server(selected_server)?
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
    let (server_name, srv) = config.resolve_server(selected_server)?;
    reject_command_input(command, srv)?;
    let tls_config = server_tls_config(srv, server_name);
    let credential =
        crate::credentials::resolve_optional_credential(srv, server_name, command.command_cache())
            .await?;
    let (api_key, token) = match credential {
        Some(ResolvedCredential::ApiKey(value)) => (Some(value), None),
        Some(ResolvedCredential::Token(value)) => (None, Some(value)),
        None => (None, None),
    };
    let discovery = srv.discovery_for(&srv.url);
    let cached_auth = api_key.as_ref().and_then(|_| srv.reusable_auth_method());
    let bound_mode = srv.discovered_mode();
    let refresh_path = if api_key.is_some() {
        LegacyRefresh::ApiKeySettings
    } else {
        LegacyRefresh::AnonymousMode
    };
    let best_effort_settings = token.is_none()
        && discovery.is_some_and(|cache| {
            cache.legacy_refresh.contains(&refresh_path)
                || api_key.is_some() && !srv.auth_method_is_trusted() && cache.auth_method.is_some()
        });
    let ctx = ConnectContext {
        server_name: server_name.to_string(),
        url: srv.url.clone(),
        initial_auth_pin: srv.pinned_auth_method(),
        initial_cached_auth: discovery.and_then(crate::config::Discovery::confirmed_auth),
        prior_auth_for_diagnostic: discovery
            .and_then(crate::config::Discovery::previous_auth_for_diagnostic),
        bound_mode,
        best_effort_settings,
        api_key,
        token,
        email: srv.email.clone(),
        api_override: api_override.or(srv.api_mode),
        request_timeout: command.request_timeout(),
        retry_max: command.retry_max(),
        config_path_override: config_path,
        persist: true,
        no_input: command.no_input(),
    };
    Ok(ConnectTarget {
        ctx,
        tls_config,
        tls_insecure_acknowledged: srv.tls_insecure_acknowledged,
        cached_auth,
        cached_mode: srv.api_mode.or(bound_mode),
        pin_current_cert: false,
    })
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;

fn reject_command_input(command: &CommandContext, server: &ServerConfig) -> Result<()> {
    if command.no_input() && server.api_key_command.is_some() {
        return Err(crate::error::BzrError::input(
            "api_key_command cannot be used with --no-input; configure an \
            environment-backed API key with --api-key-env"
                .into(),
        ));
    }
    Ok(())
}

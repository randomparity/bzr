use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{BzrError, Result};
use crate::types::query::SavedQuery;
use crate::types::template::BugTemplate;
use crate::types::transport::{ApiMode, AuthMethod};

use super::discovery::Discovery;

#[derive(Debug, Serialize, Deserialize, Default)]
#[non_exhaustive]
pub struct Config {
    pub default_server: Option<String>,
    #[serde(default)]
    pub servers: HashMap<String, ServerConfig>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub templates: HashMap<String, BugTemplate>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub queries: HashMap<String, SavedQuery>,
}

/// Discovery provenance for a method confirmed by the differential probe (ADR 0056).
pub const AUTH_METHOD_SOURCE_DETECTED: &str = "differential-probe";

/// [`ServerConfig::auth_method_source`] marker for a value a user pinned with
/// `bzr config set-server --auth-method`. Never re-detected.
pub const AUTH_METHOD_SOURCE_PINNED: &str = "pinned";

#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ServerConfig {
    pub url: String,
    pub api_key: Option<String>,
    pub api_key_env: Option<String>,
    pub api_key_command: Option<Vec<String>>,
    pub api_key_keyring: Option<KeyringRef>,
    pub token: Option<String>,
    pub email: Option<String>,
    /// Explicit method from `config set-server --auth-method`.
    pub auth_method: Option<AuthMethod>,
    /// Provenance marker for the explicit auth choice.
    pub auth_method_source: Option<String>,
    /// Explicit transport override for this profile.
    pub api_mode: Option<ApiMode>,
    pub(crate) discovery: Option<Discovery>,
    /// Accept invalid TLS certificates (self-signed, expired, etc.).
    pub tls_insecure: bool,
    /// Explicitly acknowledge the disabled TLS verification warning.
    pub tls_insecure_acknowledged: bool,
    /// Path to a PEM-encoded CA certificate for this server.
    pub tls_ca_cert: Option<PathBuf>,
    /// SHA-256 fingerprint of the pinned server certificate.
    pub tls_pin_sha256: Option<String>,
    /// Issuer DN stored alongside the pin for rotation detection.
    pub tls_pin_issuer: Option<String>,
    /// Base64-encoded raw DER bytes of the issuer SEQUENCE for
    /// tamper-proof issuer comparison.
    pub tls_pin_issuer_der: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[non_exhaustive]
pub struct KeyringRef {
    /// Keyring service name. Defaults to "bzr" when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    /// Account/username within the service. Defaults to the server name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl KeyringRef {
    pub fn service_or_default(&self) -> &str {
        self.service.as_deref().unwrap_or("bzr")
    }

    pub fn account_or_default<'a>(&'a self, server_name: &'a str) -> &'a str {
        self.account.as_deref().unwrap_or(server_name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialSourceKind {
    Inline,
    Env,
    Command,
    Keyring,
    Token,
}

#[derive(Debug)]
pub enum CredentialSource<'a> {
    Inline(&'a str),
    EnvVar(&'a str),
    Command(&'a [String]),
    Keyring {
        service: &'a str,
        account: KeyringAccount<'a>,
    },
    Token(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringAccount<'a> {
    /// Use this exact keyring account string.
    Explicit(&'a str),
    /// Resolve the keyring account from the server name at lookup time.
    ServerDefault,
}

impl CredentialSource<'_> {
    pub fn kind(&self) -> CredentialSourceKind {
        match self {
            CredentialSource::Inline(_) => CredentialSourceKind::Inline,
            CredentialSource::EnvVar(_) => CredentialSourceKind::Env,
            CredentialSource::Command(_) => CredentialSourceKind::Command,
            CredentialSource::Keyring { .. } => CredentialSourceKind::Keyring,
            CredentialSource::Token(_) => CredentialSourceKind::Token,
        }
    }
}

fn validate_command_argv(argv: &[String]) -> Result<()> {
    let Some(program) = argv.first().filter(|program| !program.trim().is_empty()) else {
        return Err(BzrError::config(
            "api_key_command needs a nonempty program name",
        ));
    };
    if program.chars().any(char::is_control) || argv.iter().any(|arg| arg.contains('\0')) {
        return Err(BzrError::config(
            "remove control characters from the program and NUL from argv",
        ));
    }
    let path = std::path::Path::new(program);
    if !path.is_absolute() && path.file_name() != Some(path.as_os_str()) {
        return Err(BzrError::config(
            "use a bare program name or an absolute path in api_key_command",
        ));
    }
    Ok(())
}

impl ServerConfig {
    /// Build an ephemeral server backed by an environment-variable credential,
    /// for the inline `--server-url` flow. The result is never written to disk:
    /// auth method and API mode are left unset (detected per-invocation) and TLS
    /// uses the default OS trust store. Construction cannot fail; an unset or
    /// empty env var surfaces later during connection target resolution.
    #[must_use]
    pub fn from_url_with_env_key(url: String, api_key_env: String, email: Option<String>) -> Self {
        ServerConfig {
            url,
            api_key_env: Some(api_key_env),
            email,
            ..Self::default()
        }
    }

    /// Whether a pin or confirmed observation is available for this endpoint.
    #[must_use]
    pub fn auth_method_is_trusted(&self) -> bool {
        self.reusable_auth_method().is_some()
    }

    pub fn validate(&self, server_name: &str) -> Result<()> {
        self.credential_source()
            .map(|_| ())
            .map_err(|err| BzrError::config(format!("server '{server_name}': {err}")))?;
        self.validate_tls(server_name)
    }

    pub fn credential_source(&self) -> Result<Option<CredentialSource<'_>>> {
        let count = usize::from(self.api_key.is_some())
            + usize::from(self.api_key_env.is_some())
            + usize::from(self.api_key_command.is_some())
            + usize::from(self.api_key_keyring.is_some())
            + usize::from(self.token.is_some());
        match count {
            0 => Ok(None),
            1 => {
                if let Some(api_key) = self.api_key.as_deref() {
                    Ok(Some(CredentialSource::Inline(api_key)))
                } else if let Some(var_name) = self.api_key_env.as_deref() {
                    Ok(Some(CredentialSource::EnvVar(var_name)))
                } else if let Some(argv) = self.api_key_command.as_deref() {
                    validate_command_argv(argv)?;
                    Ok(Some(CredentialSource::Command(argv)))
                } else if let Some(token) = self.token.as_deref() {
                    Ok(Some(CredentialSource::Token(token)))
                } else {
                    let r = self.api_key_keyring.as_ref().ok_or_else(|| {
                        BzrError::config("internal: keyring credential unexpectedly missing")
                    })?;
                    let account = r
                        .account
                        .as_deref()
                        .map_or(KeyringAccount::ServerDefault, KeyringAccount::Explicit);
                    Ok(Some(CredentialSource::Keyring {
                        service: r.service_or_default(),
                        account,
                    }))
                }
            }
            _ => Err(BzrError::config(
                "server config cannot define multiple API key sources or tokens \
                 (api_key, api_key_env, api_key_command, api_key_keyring, token)",
            )),
        }
    }

    pub fn credential_source_kind(&self) -> Result<Option<CredentialSourceKind>> {
        Ok(self.credential_source()?.map(|source| source.kind()))
    }

    pub fn validate_tls(&self, server_name: &str) -> Result<()> {
        let ctx = |msg: &str| BzrError::config(format!("server '{server_name}': {msg}"));

        if self.tls_insecure_acknowledged && !self.tls_insecure {
            return Err(ctx(
                "tls_insecure_acknowledged requires tls_insecure = true",
            ));
        }
        if self.tls_insecure && self.tls_ca_cert.is_some() {
            return Err(ctx("tls_insecure and tls_ca_cert are mutually exclusive"));
        }
        if self.tls_insecure && self.tls_pin_sha256.is_some() {
            return Err(ctx(
                "tls_insecure and tls_pin_sha256 are mutually exclusive",
            ));
        }
        if self.tls_ca_cert.is_some() && self.tls_pin_sha256.is_some() {
            return Err(ctx("tls_ca_cert and tls_pin_sha256 are mutually exclusive"));
        }
        if let Some(path) = &self.tls_ca_cert {
            if !path.exists() {
                return Err(BzrError::config(format!(
                    "server '{server_name}': tls_ca_cert file not found: {}",
                    path.display()
                )));
            }
        }
        if let Some(pin) = &self.tls_pin_sha256 {
            crate::validation::parse_sha256_pin(pin)
                .map_err(|e| ctx(&format!("invalid tls_pin_sha256: {e}")))?;
        }
        Ok(())
    }
}

impl Config {
    pub(crate) fn server_name_for_hostname(&self, hostname: &str) -> Option<&str> {
        // Multiple names can share a host. HashMap order changes on each config load.
        self.servers
            .iter()
            .filter_map(|(name, server)| {
                let url = url::Url::parse(&server.url).ok()?;
                (url.host_str() == Some(hostname)).then_some(name.as_str())
            })
            .min()
    }

    pub fn resolve_server<'a>(
        &'a self,
        server_name: Option<&'a str>,
    ) -> Result<(&'a str, &'a ServerConfig)> {
        let name = self.resolve_server_name_only(server_name)?;
        let srv = self
            .servers
            .get(name)
            .ok_or_else(|| BzrError::config(format!("server '{name}' not found in config")))?;
        Ok((name, srv))
    }

    pub fn resolve_server_name_only<'a>(&'a self, server_name: Option<&'a str>) -> Result<&'a str> {
        server_name
            .or(self.default_server.as_deref())
            .ok_or_else(|| {
                BzrError::config(
                    "no server configured. Run `bzr config set-server <name> --url <url> --api-key-env <env-var>` first",
                )
            })
    }

    /// Validate every server entry. `pub(crate)` so commands that write through
    /// the unvalidated path (`config unset-keyring`) can report that the config
    /// they just rewrote is still not loadable.
    pub(crate) fn validate(&self) -> Result<()> {
        for (name, server) in &self.servers {
            server.validate(name)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;

use std::io::Write;

use serde::Serialize;

use crate::config::{
    CredentialSource, KeyringAccount, AUTH_METHOD_SOURCE_DETECTED, AUTH_METHOD_SOURCE_PINNED,
};
use crate::output::formatting::{
    escape_terminal_controls, write_field, write_formatted_projected, write_optional_field,
};
use crate::output::result_types::{ActionKind, ResourceKind};
use crate::types::output::OutputFormat;
use crate::types::transport::AuthMethod;
use crate::validation::fields::FieldProjection;

const CREDENTIAL_MASK: &str = "***";

fn auth_display(auth_method: Option<&AuthMethod>) -> String {
    auth_method.map_or_else(
        || "auto (not yet detected)".to_string(),
        ToString::to_string,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum DisplayCredentialSource {
    Inline,
    Env,
    Command,
    Keyring,
    Token,
    None,
    Invalid,
}

impl DisplayCredentialSource {
    fn as_str(self) -> &'static str {
        match self {
            DisplayCredentialSource::Inline => "inline",
            DisplayCredentialSource::Env => "env",
            DisplayCredentialSource::Command => "command",
            DisplayCredentialSource::Keyring => "keyring",
            DisplayCredentialSource::Token => "token",
            DisplayCredentialSource::None => "none",
            DisplayCredentialSource::Invalid => "invalid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum AuthMethodSourceDisplay {
    Pinned,
    Detected,
    Unstamped,
}

impl AuthMethodSourceDisplay {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pinned => "pinned",
            Self::Detected => "detected",
            Self::Unstamped => "unstamped",
        }
    }
}

/// Map a persisted `(auth_method, auth_method_source)` pair to its provenance for
/// display. `None` when there is no method to attribute.
fn auth_source_display(
    auth_method: Option<AuthMethod>,
    source: Option<&str>,
) -> Option<AuthMethodSourceDisplay> {
    let _ = auth_method?;
    match source {
        Some(AUTH_METHOD_SOURCE_PINNED) => Some(AuthMethodSourceDisplay::Pinned),
        Some(AUTH_METHOD_SOURCE_DETECTED) => Some(AuthMethodSourceDisplay::Detected),
        // Absent (pre-stamp) or an unrecognised marker: both re-detect, so both
        // read as unstamped.
        _ => Some(AuthMethodSourceDisplay::Unstamped),
    }
}

#[derive(Serialize)]
#[non_exhaustive]
pub struct ServerDisplayInfo {
    url: String,
    email: Option<String>,
    api_key: String,
    api_key_source: DisplayCredentialSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    auth_method: Option<AuthMethod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auth_method_source: Option<AuthMethodSourceDisplay>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    tls_insecure: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tls_ca_cert: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tls_pin: Option<String>,
}

impl ServerDisplayInfo {
    fn from_config(srv: &crate::config::ServerConfig) -> Self {
        let (api_key, api_key_source) = match srv.credential_source() {
            Ok(Some(CredentialSource::Inline(_))) => {
                (CREDENTIAL_MASK.to_string(), DisplayCredentialSource::Inline)
            }
            Ok(Some(CredentialSource::EnvVar(var_name))) => {
                (var_name.to_string(), DisplayCredentialSource::Env)
            }
            Ok(Some(CredentialSource::Command(argv))) => (
                serde_json::Value::from(argv.to_vec()).to_string(),
                DisplayCredentialSource::Command,
            ),
            Ok(Some(CredentialSource::Keyring { service, account })) => {
                let display = match account {
                    KeyringAccount::Explicit(account) => format!("{service}/{account}"),
                    KeyringAccount::ServerDefault => format!("{service}/<server-name>"),
                };
                (display, DisplayCredentialSource::Keyring)
            }
            Ok(Some(CredentialSource::Token(_))) => {
                (CREDENTIAL_MASK.to_string(), DisplayCredentialSource::Token)
            }
            Ok(None) => ("none".to_string(), DisplayCredentialSource::None),
            Err(_) => (
                "[invalid config]".to_string(),
                DisplayCredentialSource::Invalid,
            ),
        };
        let (auth_method, auth_method_source) = srv.displayed_auth();
        Self {
            url: crate::server_url::without_login(&srv.url).into_owned(),
            email: srv.email.clone(),
            api_key,
            api_key_source,
            auth_method,
            auth_method_source: auth_source_display(auth_method, auth_method_source),
            tls_insecure: srv.tls_insecure,
            tls_ca_cert: srv.tls_ca_cert.as_ref().map(|p| p.display().to_string()),
            tls_pin: srv.tls_pin_sha256.as_ref().map(|pin| {
                if let Some(issuer) = &srv.tls_pin_issuer {
                    format!("{pin} ({issuer})")
                } else {
                    pin.clone()
                }
            }),
        }
    }
}

#[derive(Serialize)]
#[non_exhaustive]
pub struct ConfigView {
    pub config_file: String,
    pub default_server: Option<String>,
    pub servers: std::collections::BTreeMap<String, ServerDisplayInfo>,
}

/// Serde JSON keys of [`ConfigView`], for `--fields` / `--exclude-fields`
/// validation on `config show`.
pub const CONFIG_FIELDS: &[&str] = &["config_file", "default_server", "servers"];

impl ConfigView {
    pub fn from_config(config: &crate::config::Config, path: &std::path::Path) -> Self {
        let servers = config
            .servers
            .iter()
            .map(|(name, srv)| (name.clone(), ServerDisplayInfo::from_config(srv)))
            .collect();
        Self {
            config_file: path.to_string_lossy().into_owned(),
            default_server: config.default_server.clone(),
            servers,
        }
    }
}

fn write_api_key(out: &mut (impl Write + ?Sized), s: &ServerDisplayInfo) {
    let label = match s.api_key_source {
        DisplayCredentialSource::Env => "API Key Env",
        DisplayCredentialSource::Command => "API Key Command",
        DisplayCredentialSource::Keyring => "Keyring",
        DisplayCredentialSource::Token => "Token",
        DisplayCredentialSource::Inline
        | DisplayCredentialSource::None
        | DisplayCredentialSource::Invalid => "API Key",
    };
    write_field(out, label, &s.api_key);
}

fn write_server(out: &mut (impl Write + ?Sized), name: &str, s: &ServerDisplayInfo) {
    let _ = writeln!(out, "\n[{}]", escape_terminal_controls(name));
    write_field(out, "URL", &s.url);
    write_optional_field(out, "Email", s.email.as_deref());
    write_api_key(out, s);
    write_field(out, "API Key Source", s.api_key_source.as_str());
    write_field(out, "Auth", &auth_display(s.auth_method.as_ref()));
    if let Some(source) = s.auth_method_source {
        write_field(out, "Auth Source", source.as_str());
    }
    if s.tls_insecure {
        write_field(out, "TLS", "insecure (certificate verification disabled)");
    }
    if let Some(ca) = &s.tls_ca_cert {
        write_field(out, "TLS CA Cert", ca);
    }
    if let Some(pin) = &s.tls_pin {
        write_field(out, "TLS Pin", pin);
    }
}

pub fn write_config<W: Write + ?Sized>(
    view: &ConfigView,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_formatted_projected(view, format, projection, out, |v, out| {
        let _ = writeln!(
            out,
            "Config file: {}\n",
            escape_terminal_controls(&v.config_file)
        );
        if let Some(ref def) = v.default_server {
            let _ = writeln!(out, "Default server: {}", escape_terminal_controls(def));
        }
        if v.servers.is_empty() {
            let _ = writeln!(out, "No servers configured.");
            return;
        }
        for (name, s) in &v.servers {
            write_server(out, name, s);
        }
    });
}

/// Import counts and destination, excluding imported credential material.
#[derive(Debug, Serialize)]
pub(crate) struct ImportResult<'a> {
    imported: usize,
    unsupported_password_credentials: usize,
    unsupported_certificates: usize,
    config_file: &'a str,
    resource: ResourceKind,
    action: ActionKind,
}

impl<'a> ImportResult<'a> {
    pub(crate) fn new(
        imported: usize,
        unsupported_password_credentials: usize,
        unsupported_certificates: usize,
        config_file: &'a str,
    ) -> Self {
        Self {
            imported,
            unsupported_password_credentials,
            unsupported_certificates,
            config_file,
            resource: ResourceKind::Config,
            action: ActionKind::Imported,
        }
    }
}

/// Typed result payload for config operations.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct ConfigResult {
    pub name: String,
    /// Prior alias for a `rename-server` operation; omitted otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_default: Option<bool>,
    pub config_file: String,
    pub resource: ResourceKind,
    pub action: ActionKind,
}

impl ConfigResult {
    pub fn configured(
        name: impl Into<String>,
        url: &str,
        is_default: bool,
        config_file: impl Into<String>,
        is_update: bool,
    ) -> Self {
        Self {
            name: name.into(),
            previous_name: None,
            url: Some(crate::server_url::without_login(url).into_owned()),
            is_default: Some(is_default),
            config_file: config_file.into(),
            resource: ResourceKind::Server,
            action: if is_update {
                ActionKind::Updated
            } else {
                ActionKind::Created
            },
        }
    }

    pub fn default_set(name: impl Into<String>, config_file: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            previous_name: None,
            url: None,
            is_default: None,
            config_file: config_file.into(),
            resource: ResourceKind::Server,
            action: ActionKind::Updated,
        }
    }

    /// Result for `config remove-server`: the server alias that was removed.
    pub fn removed(name: impl Into<String>, config_file: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            previous_name: None,
            url: None,
            is_default: None,
            config_file: config_file.into(),
            resource: ResourceKind::Server,
            action: ActionKind::Removed,
        }
    }

    /// Result for `config rename-server`: `name` is the new alias and
    /// `previous_name` carries the old one.
    pub fn renamed(
        old_name: impl Into<String>,
        new_name: impl Into<String>,
        config_file: impl Into<String>,
    ) -> Self {
        Self {
            name: new_name.into(),
            previous_name: Some(old_name.into()),
            url: None,
            is_default: None,
            config_file: config_file.into(),
            resource: ResourceKind::Server,
            action: ActionKind::Renamed,
        }
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;

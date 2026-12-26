use std::fmt::Write as _;
use std::path::PathBuf;

use crate::commands::runtime::invocation::CommandContext;
use crate::config::{Config, ServerConfig, AUTH_METHOD_SOURCE_PINNED};
use crate::error::Result;
use crate::output::resources::config::ConfigResult;
use crate::output::result_types::write_result;
use crate::output::writers::Writers;

#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors the independent set-server CLI switches"
)]
pub(super) struct SetServerArgs<'a> {
    pub(super) name: &'a str,
    pub(super) url: &'a str,
    pub(super) api_key: Option<&'a str>,
    pub(super) api_key_env: Option<&'a str>,
    pub(super) api_key_command: Option<&'a str>,
    pub(super) email: Option<&'a str>,
    pub(super) auth_method: Option<crate::types::transport::AuthMethod>,
    pub(super) tls_insecure: bool,
    pub(super) tls_insecure_acknowledged: bool,
    pub(super) tls_ca_cert: Option<&'a str>,
    pub(super) tls_pin_sha256: Option<&'a str>,
    pub(super) tls_pin_now: bool,
    pub(super) tls_pin_clear: bool,
}

impl SetServerArgs<'_> {
    fn parse_command_source(&self) -> Result<Option<Vec<String>>> {
        if [self.api_key, self.api_key_env, self.api_key_command]
            .iter()
            .flatten()
            .count()
            > 1
        {
            return Err(crate::error::BzrError::input(
                "provide at most one of --api-key, --api-key-env, or --api-key-command".into(),
            ));
        }
        self.api_key_command
            .map(serde_json::from_str)
            .transpose()
            .map_err(|_| {
                crate::error::BzrError::input_field(
                    "--api-key-command requires a JSON array of strings".into(),
                    "--api-key-command",
                    None,
                )
            })
    }
}

pub(super) async fn handle(
    args: &SetServerArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let SetServerArgs {
        name,
        url,
        api_key,
        api_key_env,
        api_key_command,
        email,
        auth_method,
        tls_insecure,
        tls_insecure_acknowledged,
        tls_ca_cert,
        tls_pin_sha256,
        tls_pin_now,
        tls_pin_clear,
    } = *args;

    if tls_pin_clear {
        return clear_pin(name, ctx, w);
    }
    crate::server_url::refuse_login(url, "the server URL", Some("--url"))?;

    let parsed_command = args.parse_command_source()?;
    let is_update = Config::load_at(ctx.config_path_override())?
        .servers
        .contains_key(name);
    let mut server_config = ServerConfig {
        url: url.to_owned(),
        api_key: api_key.map(str::to_owned),
        api_key_env: api_key_env.map(str::to_owned),
        api_key_command: parsed_command,
        email: email.map(str::to_owned),
        auth_method,
        // Mark an explicit `--auth-method` as a deliberate pin so a later
        // connect never re-detects over it (ADR-0066). Without the flag the
        // stamp stays unset and the first connect detects and stamps.
        auth_method_source: auth_method.map(|_| AUTH_METHOD_SOURCE_PINNED.to_owned()),
        tls_insecure,
        tls_insecure_acknowledged,
        tls_ca_cert: tls_ca_cert.map(PathBuf::from),
        tls_pin_sha256: tls_pin_sha256.map(str::to_owned),
        // Keyring reference, detected settings (api_mode, server_version,
        // capability cache) and TOFU issuer state all reset: `set-server`
        // replaces the entry rather than merging into it.
        ..Default::default()
    };

    // Handle --tls-pin-now: probe the server cert and ask user to confirm.
    if tls_pin_now && ctx.no_input() {
        return Err(crate::error::BzrError::input(
            "--tls-pin-now requires interactive certificate confirmation; \
                use --tls-pin-sha256 or --tls-ca-cert with --no-input"
                .into(),
        ));
    }
    if tls_pin_now {
        let (fingerprint, issuer, issuer_der) =
            crate::tls::tofu::probe_server_cert(&server_config.url, ctx.request_timeout()).await?;
        let _ = writeln!(w.err, "Certificate fingerprint: {fingerprint}");
        let _ = writeln!(w.err, "Issuer:                  {issuer}");
        let confirmed = crate::tls::tofu::confirm_pin()?;
        if confirmed {
            server_config.tls_pin_sha256 = Some(fingerprint);
            server_config.tls_pin_issuer = Some(issuer);
            server_config.tls_pin_issuer_der = issuer_der;
        } else {
            return Err(crate::error::BzrError::config(
                "certificate pinning cancelled by user".to_owned(),
            ));
        }
    }

    let updated = Config::update_locked_at(ctx.config_path_override(), move |config| {
        config.servers.insert(name.to_owned(), server_config);
        if config.default_server.is_none() {
            config.default_server = Some(name.to_owned());
        }
        Ok(())
    })?;
    let is_default = updated.default_server.as_deref() == Some(name);
    let path = Config::path_at(ctx.config_path_override())?;

    let verb = if is_update { "updated" } else { "configured" };
    let shown_url = crate::server_url::for_display(url);
    let mut human = format!("Server '{name}' {verb} at {shown_url}");
    if is_default {
        human.push_str("\nSet as default server.");
    }
    if let Some(var_name) = api_key_env {
        let _ = write!(human, "\nAPI key source: env var {var_name}");
    } else if api_key_command.is_some() {
        human.push_str("\nAPI key source: command");
    } else if api_key.is_some() {
        human.push_str("\nAPI key source: inline config value");
    } else {
        human.push_str("\nAPI key source: none (read-only)");
    }
    let _ = write!(human, "\nConfig file: {}", path.display());

    write_result(
        &ConfigResult::configured(name, url, is_default, path.to_string_lossy(), is_update),
        &human,
        ctx.format(),
        w.out,
    );
    Ok(())
}

fn clear_pin(name: &str, ctx: &CommandContext, w: &mut Writers<'_>) -> Result<()> {
    Config::update_locked_at(ctx.config_path_override(), |config| {
        let server = config.servers.get_mut(name).ok_or_else(|| {
            crate::error::BzrError::config(format!("server '{name}' not found — nothing to clear"))
        })?;
        server.tls_pin_sha256 = None;
        server.tls_pin_issuer = None;
        server.tls_pin_issuer_der = None;
        Ok(())
    })?;
    let _ = writeln!(w.err, "Certificate pin cleared for server '{name}'.");
    Ok(())
}

#[cfg(test)]
#[path = "set_server_tests.rs"]
mod tests;

use crate::cli::AuthAction;
use crate::client::{BugzillaClient, BugzillaClientConfig};
use crate::commands::runtime::invocation::{CommandCapabilities, CommandContext};
use crate::config::{Config, ConfigChange, ConfigValidation, ServerConfig};
use crate::error::{BzrError, Result};
use crate::output::result_types::write_result;
use crate::output::writers::Writers;
use crate::tls::TlsConfig;

pub(crate) async fn execute(
    action: &AuthAction,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    if ctx.inline_server().is_some() {
        return Err(BzrError::input_field(
            "auth commands require a named server so the login token can be stored".into(),
            "--server-url",
            None,
        ));
    }
    let selected_server = ctx.selected_server()?;
    let config = Config::load_at(ctx.config_path_override())?;
    let (name, server) = config.resolve_server(selected_server)?;
    match action {
        AuthAction::Login {
            email,
            password,
            password_env,
            password_stdin,
            restrict_login,
        } => {
            ensure_token_slot(server, name)?;
            let password = crate::commands::runtime::interaction::secret::read_secret(
                crate::commands::runtime::interaction::secret::SecretInput {
                    value: password.as_deref(),
                    env: password_env.as_deref(),
                    stdin: *password_stdin,
                },
                ctx.no_input(),
                "Bugzilla password (input hidden): ",
                "--password, --password-env or --password-stdin",
            )?;
            let client = unauthenticated_client(server, name, ctx).await?;
            let token = client.login(email, &password, *restrict_login).await?;
            Config::update_locked_at(ctx.config_path_override(), |config| {
                let server = config.servers.get_mut(name).ok_or_else(|| {
                    BzrError::config(format!(
                        "server '{name}' was removed while login was running"
                    ))
                })?;
                if server.url.trim_end_matches('/') != client.base_url() {
                    return Err(BzrError::config(format!(
                        "server '{name}' URL changed while login was running; retry auth login"
                    )));
                }
                ensure_token_slot(server, name)?;
                server.token = Some(token);
                server.email = Some(email.clone());
                Ok(())
            })?;
            write_result(
                &serde_json::json!({"server": name, "action": "logged-in"}),
                &format!("Logged in to server '{name}'."),
                ctx.format(),
                w.out,
            );
        }
        AuthAction::Logout => {
            let token = server.token.clone().ok_or_else(|| {
                BzrError::config(format!("server '{name}' has no saved login token"))
            })?;
            let client = unauthenticated_client(server, name, ctx).await?;
            client.logout(&token).await?;
            Config::update_locked_if_at(
                ctx.config_path_override(),
                ConfigValidation::Required,
                |config| {
                    let server = config.servers.get_mut(name).ok_or_else(|| {
                        BzrError::config(format!(
                            "server '{name}' was removed while logout was running"
                        ))
                    })?;
                    Ok(clear_token_if_matches(server, &token))
                },
            )?;
            write_result(
                &serde_json::json!({"server": name, "action": "logged-out"}),
                &format!("Logged out from server '{name}'."),
                ctx.format(),
                w.out,
            );
        }
    }
    Ok(())
}

fn ensure_token_slot(server: &ServerConfig, name: &str) -> Result<()> {
    if !matches!(
        server.credential_source()?,
        None | Some(crate::config::CredentialSource::Token(_))
    ) {
        return Err(BzrError::config(format!("server '{name}' already has an API-key credential source; remove it before using auth login")));
    }
    Ok(())
}

fn clear_token_if_matches(server: &mut ServerConfig, revoked_token: &str) -> ConfigChange {
    if server.token.as_deref() == Some(revoked_token) {
        server.token = None;
        ConfigChange::Write
    } else {
        ConfigChange::Skip
    }
}

async fn unauthenticated_client(
    server: &ServerConfig,
    name: &str,
    ctx: &CommandContext,
) -> Result<BugzillaClient> {
    let tls = TlsConfig {
        insecure: server.tls_insecure,
        ca_cert_path: server.tls_ca_cert.clone(),
        pin_sha256: server.tls_pin_sha256.clone(),
        pin_issuer_der: server.tls_pin_issuer_der.clone(),
        server_name: Some(name.to_owned()),
    };
    let mode = match ctx.api() {
        Some(mode) => mode,
        None => match server.api_mode.or_else(|| server.discovered_mode()) {
            Some(mode) => mode,
            None => {
                (if ctx.no_input() {
                    crate::client::auth::detect_server_settings_without_auth_no_input(
                        &server.url,
                        &tls,
                        ctx.request_timeout(),
                    )
                    .await
                } else {
                    crate::client::detect_server_settings_without_auth(
                        &server.url,
                        &tls,
                        ctx.request_timeout(),
                    )
                    .await
                })
                .map_err(|error| {
                    crate::tls::TlsErrorPolicy::for_no_input(ctx.no_input()).map_error(error, name)
                })?
                .api_mode
            }
        },
    };
    let mut client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.url,
        credential: None,
        token: None,
        auth_method: None,
        api_mode: mode,
        email_hint: server.email.as_deref(),
        server_name: name,
        tls_config: &tls,
        request_timeout: ctx.request_timeout(),
        retry_max: ctx.retry_max(),
    })?;
    client.set_tls_error_policy(crate::tls::TlsErrorPolicy::for_no_input(ctx.no_input()));
    Ok(client)
}

pub(crate) fn capabilities(_: &AuthAction) -> CommandCapabilities {
    CommandCapabilities::anonymous()
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;

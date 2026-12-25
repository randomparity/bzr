//! Configuration management commands.
//!
//! Most config operations use local file I/O; explicit certificate capture probes HTTPS.
//! Runtime authentication discovery is not required here. The async entry point also
//! matches sibling command modules.

use crate::cli::ConfigAction;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::writers::Writers;

mod import_bugzillarc;
mod keyring;
mod migrate;
mod remove;
mod rename;
mod set_default;
mod set_server;
mod show;
mod update_server;

#[expect(
    clippy::too_many_lines,
    reason = "flat exhaustive action mapping; behavior lives in leaf handlers"
)]
pub(crate) async fn execute(
    action: &ConfigAction,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    match action {
        ConfigAction::ImportBugzillarc { path } => {
            import_bugzillarc::handle(path.as_deref(), ctx, w)
        }
        ConfigAction::SetServer {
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
        } => {
            set_server::handle(
                &set_server::SetServerArgs {
                    name: name.as_str(),
                    url: url.as_str(),
                    api_key: api_key.as_deref(),
                    api_key_env: api_key_env.as_deref(),
                    api_key_command: api_key_command.as_deref(),
                    email: email.as_deref(),
                    auth_method: *auth_method,
                    tls_insecure: *tls_insecure,
                    tls_insecure_acknowledged: *tls_insecure_acknowledged,
                    tls_ca_cert: tls_ca_cert.as_deref(),
                    tls_pin_sha256: tls_pin_sha256.as_deref(),
                    tls_pin_now: *tls_pin_now,
                    tls_pin_clear: *tls_pin_clear,
                },
                ctx,
                w,
            )
            .await
        }
        ConfigAction::UpdateServer {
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
            clear,
        } => {
            update_server::handle(
                &update_server::UpdateServerArgs {
                    name,
                    url: url.as_deref(),
                    api_key: api_key.as_deref(),
                    api_key_env: api_key_env.as_deref(),
                    api_key_command: api_key_command.as_deref(),
                    email: email.as_deref(),
                    auth_method: *auth_method,
                    tls_insecure: *tls_insecure,
                    tls_insecure_acknowledged: *tls_insecure_acknowledged,
                    tls_ca_cert: tls_ca_cert.as_deref(),
                    tls_pin_sha256: tls_pin_sha256.as_deref(),
                    tls_pin_now: *tls_pin_now,
                    clear,
                },
                ctx,
                w,
            )
            .await
        }
        ConfigAction::SetDefault { name } => set_default::handle(name.as_str(), ctx, w),
        ConfigAction::Show { projection } => show::handle(projection, ctx, w),
        ConfigAction::SetKeyring {
            name,
            service,
            account,
            api_key_env,
            api_key_stdin,
        } => keyring::set(
            keyring::SetSpec {
                name,
                service: service.as_deref(),
                account: account.as_deref(),
                api_key_env: api_key_env.as_deref(),
                api_key_stdin: *api_key_stdin,
            },
            ctx,
            w,
        ),
        ConfigAction::UnsetKeyring { name } => keyring::unset(name.as_str(), ctx, w),
        ConfigAction::MigrateToKeyring {
            name,
            service,
            account,
        } => {
            let spec = migrate::MigrateSpec {
                name: name.as_str(),
                service: service.as_deref(),
                account: account.as_deref(),
            };
            migrate::handle(spec, ctx, w)
        }
        ConfigAction::RemoveServer { name } => remove::handle(name.as_str(), ctx, w),
        ConfigAction::RenameServer { old, new } => {
            rename::handle(old.as_str(), new.as_str(), ctx, w)
        }
    }
}

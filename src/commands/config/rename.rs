use crate::commands::runtime::invocation::CommandContext;
use crate::config::Config;
use crate::error::Result;
use crate::output::resources::config::ConfigResult;
use crate::output::result_types::write_result;
use crate::output::writers::Writers;

/// Rename a server alias, preserving credentials (including a keychain move
/// when the secret is stored under the default, server-name account).
pub(super) fn handle(
    old: &str,
    new: &str,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    if old == new {
        return Err(crate::error::BzrError::config(
            "new name must differ from the current name",
        ));
    }
    let cleanup_service = rename_locked(old, new, ctx.config_path_override())?;
    if let Some(service) = cleanup_service {
        crate::credentials::keyring::delete(&service, old)?;
    }
    let path = Config::path_at(ctx.config_path_override())?;

    let human = format!(
        "Renamed server '{old}' to '{new}'.\nConfig file: {}",
        path.display()
    );
    write_result(
        &ConfigResult::renamed(old, new, path.to_string_lossy()),
        &human,
        ctx.format(),
        w.out,
    );
    Ok(())
}

fn rename_locked(old: &str, new: &str, path: Option<&std::path::Path>) -> Result<Option<String>> {
    let mut cleanup_service = None;
    Config::update_locked_without_validation_at(path, |config| {
        let server = config
            .servers
            .get(old)
            .ok_or_else(|| crate::error::BzrError::config(format!("server '{old}' not found")))?;
        if config.servers.contains_key(new) {
            return Err(crate::error::BzrError::config(format!(
                "server '{new}' already exists; choose a different name or remove it first"
            )));
        }
        if let Some(entry) = &server.api_key_keyring {
            if entry.account.is_none() {
                let service = entry.service_or_default();
                if super::keyring::references_entry(config, service, new) {
                    return Err(crate::error::BzrError::Keyring(format!(
                        "destination keychain entry for service='{service}' account='{new}' \
                         is referenced by a configured server; choose a different server name \
                         or change that reference first"
                    )));
                }
                crate::credentials::keyring::require_absent(service, new)?;
                let secret = crate::credentials::keyring::retrieve(service, old)?;
                crate::credentials::keyring::store(service, new, &secret)?;
                cleanup_service = Some(service.to_owned());
            }
        }
        // No backend operation may precede the locked name and reference checks.
        let server = config
            .servers
            .remove(old)
            .ok_or_else(|| crate::error::BzrError::config(format!("server '{old}' disappeared")))?;
        config.servers.insert(new.to_owned(), server);
        if config.default_server.as_deref() == Some(old) {
            config.default_server = Some(new.to_owned());
        }
        if cleanup_service
            .as_ref()
            .is_some_and(|service| super::keyring::references_entry(config, service, old))
        {
            cleanup_service = None;
        }
        Ok(())
    })?;
    Ok(cleanup_service)
}

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;

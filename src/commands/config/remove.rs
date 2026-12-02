use crate::commands::runtime::invocation::CommandContext;
use crate::config::{Config, ConfigChange, ConfigValidation, KeyringRef};
use crate::error::Result;
use crate::output::result_types::{write_result, ConfigResult};
use crate::output::writers::Writers;

/// Remove a server alias, dropping its keychain entry only when unreferenced.
pub(super) fn handle(name: &str, ctx: &CommandContext, w: &mut Writers<'_>) -> Result<()> {
    // Advisory snapshot: read unvalidated so an unrelated invalid server does
    // not block the removal.
    let config = Config::read_unvalidated_at(ctx.config_path_override())?;
    if !config.servers.contains_key(name) {
        return Err(crate::error::BzrError::config(format!(
            "server '{name}' not found"
        )));
    }

    // Resolve the keychain coordinates from the config the mutator sees, not
    // from the advisory snapshot above: the snapshot is taken outside the lock,
    // so a concurrent `set-keyring` between the two would otherwise delete the
    // *old* entry and orphan the secret the removed server actually pointed at.
    let keyring_entry = remove_locked(name, ctx.config_path_override())?;

    // Drop an unreferenced entry only after the config write commits, so a failed
    // write never destroys the secret for a server that is still configured.
    // The reverse order loses the credential outright; this order can at worst
    // orphan an unreferenced entry. (Same ordering as `config rename-server`.)
    // Idempotent: a missing entry is not an error.
    if let Some(entry) = keyring_entry {
        crate::credentials::keyring::delete(
            entry.service_or_default(),
            entry.account_or_default(name),
        )?;
    }

    let path = Config::path_at(ctx.config_path_override())?;

    let human = format!("Removed server '{name}'.\nConfig file: {}", path.display());
    write_result(
        &ConfigResult::removed(name, path.to_string_lossy()),
        &human,
        ctx.format(),
        w.out,
    );
    Ok(())
}

fn remove_locked(name: &str, path: Option<&std::path::Path>) -> Result<Option<KeyringRef>> {
    let mut keyring_entry = None;
    Config::update_locked_if_at(path, ConfigValidation::Unvalidated, |config| {
        let clears_default = config.default_server.as_deref() == Some(name);
        if clears_default && config.servers.len() > 1 && config.servers.contains_key(name) {
            return Err(crate::error::BzrError::config(format!(
                "server '{name}' is the current default; set a different default first \
                 with `bzr config set-default <name>` before removing it"
            )));
        }
        let removed = config.servers.remove(name);
        if removed.is_none() && !clears_default {
            return Ok(ConfigChange::Skip);
        }
        // The surviving references must come from this removal snapshot, including
        // invalid profiles retained by the unvalidated repair path. Resolve account
        // defaults with each profile's own name before deciding whether to clean up.
        keyring_entry = removed
            .and_then(|server| server.api_key_keyring)
            .filter(|entry| {
                !config.servers.iter().any(|(survivor_name, server)| {
                    server.api_key_keyring.as_ref().is_some_and(|survivor| {
                        entry.service_or_default() == survivor.service_or_default()
                            && entry.account_or_default(name)
                                == survivor.account_or_default(survivor_name)
                    })
                })
            });
        if clears_default {
            config.default_server = None;
        }
        Ok(ConfigChange::Write)
    })?;
    Ok(keyring_entry)
}

#[cfg(test)]
#[path = "remove_tests.rs"]
mod tests;

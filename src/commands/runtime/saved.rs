//! Local saved-resource operations shared by query and template commands.

use std::collections::HashMap;

use crate::commands::runtime::invocation::CommandContext;
use crate::config::Config;
use crate::error::{BzrError, Result};

pub(crate) fn list<T>(
    ctx: &CommandContext,
    entries: fn(&Config) -> &HashMap<String, T>,
    write: impl FnOnce(&HashMap<String, T>),
) -> Result<()> {
    let config = Config::load_at(ctx.config_path_override())?;
    write(entries(&config));
    Ok(())
}

pub(crate) fn show<T>(
    ctx: &CommandContext,
    kind: &str,
    name: &str,
    entries: fn(&Config) -> &HashMap<String, T>,
    write: impl FnOnce(&T),
) -> Result<()> {
    let config = Config::load_at(ctx.config_path_override())?;
    let value = entries(&config)
        .get(name)
        .ok_or_else(|| missing(kind, name))?;
    write(value);
    Ok(())
}

pub(crate) fn delete<T>(
    ctx: &CommandContext,
    kind: &str,
    name: &str,
    entries: fn(&mut Config) -> &mut HashMap<String, T>,
    write: impl FnOnce(),
) -> Result<()> {
    Config::update_locked_at(ctx.config_path_override(), |config| {
        entries(config)
            .remove(name)
            .ok_or_else(|| missing(kind, name))?;
        Ok(())
    })?;
    write();
    Ok(())
}

pub(crate) fn missing(kind: &str, name: &str) -> BzrError {
    BzrError::config(format!("{kind} '{name}' not found"))
}

#[cfg(test)]
#[path = "saved_tests.rs"]
mod tests;

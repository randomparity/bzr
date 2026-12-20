//! Explicit secret acquisition shared by login and keyring import.

use crate::error::{BzrError, Result};
use std::io::{IsTerminal, Read};

#[derive(Clone, Copy)]
pub(crate) struct SecretInput<'a> {
    pub(crate) value: Option<&'a str>,
    pub(crate) env: Option<&'a str>,
    pub(crate) stdin: bool,
}

pub(crate) fn read_secret(
    input: SecretInput<'_>,
    no_input: bool,
    prompt: &str,
    flags: &str,
) -> Result<String> {
    if let Some(value) = resolve_explicit(input, &mut std::io::stdin(), flags)? {
        return Ok(value);
    }
    require_prompt_allowed(no_input, std::io::stdin().is_terminal(), flags)?;
    rpassword::prompt_password(prompt).map_err(|error| hidden_input_error(&error, flags))
}

fn hidden_input_error(error: &std::io::Error, flags: &str) -> BzrError {
    BzrError::Io(std::io::Error::new(
        error.kind(),
        format!("could not read hidden input; supply {flags}"),
    ))
}

fn require_prompt_allowed(no_input: bool, is_terminal: bool, flags: &str) -> Result<()> {
    if no_input || !is_terminal {
        return Err(BzrError::input(format!(
            "no secret supplied; provide {flags}; hidden input requires an \
            interactive terminal without --no-input"
        )));
    }
    Ok(())
}

fn resolve_explicit(
    input: SecretInput<'_>,
    reader: &mut impl Read,
    flags: &str,
) -> Result<Option<String>> {
    if usize::from(input.value.is_some())
        + usize::from(input.env.is_some())
        + usize::from(input.stdin)
        > 1
    {
        return Err(BzrError::input(format!(
            "secret sources are mutually exclusive: {flags}"
        )));
    }
    if let Some(value) = input.value {
        return Ok(Some(value.to_owned()));
    }
    if let Some(name) = input.env {
        let value = std::env::var(name).map_err(|_| {
            BzrError::input(format!(
                "cannot read selected secret environment variable {name:?}; \
                 provide {flags} with a set, nonempty UTF-8 value"
            ))
        })?;
        if value.is_empty() {
            return Err(BzrError::input(format!(
                "selected secret environment variable {name:?} is empty; provide {flags}"
            )));
        }
        return Ok(Some(value));
    }
    if !input.stdin {
        return Ok(None);
    }
    let mut value = String::new();
    reader.read_to_string(&mut value).map_err(|_| {
        BzrError::input(format!(
            "could not read UTF-8 secret input from stdin; provide {flags}"
        ))
    })?;
    if value.ends_with('\n') {
        value.pop();
        if value.ends_with('\r') {
            value.pop();
        }
    }
    if value.is_empty() {
        return Err(BzrError::input(format!(
            "secret stdin is empty; provide {flags}"
        )));
    }
    Ok(Some(value))
}

#[cfg(test)]
#[path = "secret_tests.rs"]
mod tests;

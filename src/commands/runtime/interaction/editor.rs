//! Generic `$EDITOR` launcher used by interactive composition flows
//! (`bzr comment add`, `bzr bug create`).
//!
//! This module is domain-agnostic: it manages a tempfile lifecycle
//! and spawns `$EDITOR` (or `vi` fallback). Callers own the buffer
//! template and any post-edit parsing/filtering rules.

use std::io::Write;
use std::path::Path;

use tempfile::{Builder, TempPath};

use crate::error::{io_with_context, BzrError, Result};

/// Seed the editor draft, then close the writer while retaining ownership of the path.
fn create_tempfile(prefix: &str, initial_content: &str) -> Result<TempPath> {
    let dir = std::env::temp_dir();
    let mut file = Builder::new()
        .prefix(&format!("bzr-{prefix}-"))
        .suffix(".txt")
        .tempfile_in(&dir)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => BzrError::config(format!(
                "could not create a unique editor temp file in '{}'",
                dir.display()
            )),
            _ => io_with_context(
                format!(
                    "failed to create editor temp file for '{prefix}' in '{}'",
                    dir.display()
                ),
                &e,
            ),
        })?;
    file.write_all(initial_content.as_bytes()).map_err(|e| {
        io_with_context(
            format!(
                "failed to write editor temp file '{}'",
                file.path().display()
            ),
            &e,
        )
    })?;
    Ok(file.into_temp_path())
}

/// Spawn `$EDITOR` (or `vi` fallback) on a freshly created tempfile
/// pre-populated with `initial`. Returns the post-edit file contents
/// as a UTF-8 string.
///
/// Errors:
/// - `BzrError::Io` if the tempfile cannot be created or read.
/// - `BzrError::Config` if no unique editor tempfile name is available.
/// - `BzrError::InputValidation` if `$EDITOR` exits non-zero.
pub(crate) fn launch(initial: &str, prefix: &str, quiet: bool) -> Result<String> {
    let editor = std::env::var("EDITOR").unwrap_or_else(|_| "vi".into());
    let tmpfile = create_tempfile(prefix, initial)?;

    let result = edit_file(&editor, &tmpfile, quiet);
    if let Err(e) = tmpfile.close() {
        tracing::debug!("failed to remove editor temp file: {e}");
    }
    result
}

fn edit_file(editor: &str, path: &Path, quiet: bool) -> Result<String> {
    let mut command = std::process::Command::new(editor);
    if quiet {
        command.stdout(std::process::Stdio::null());
    }
    let status = command.arg(path).status().map_err(|e| {
        io_with_context(
            format!(
                "failed to launch editor '{editor}' for '{}'",
                path.display()
            ),
            &e,
        )
    })?;

    if !status.success() {
        return Err(BzrError::input(format!(
            "{editor} exited with error while editing '{}'",
            path.display()
        )));
    }

    std::fs::read_to_string(path).map_err(|e| {
        io_with_context(
            format!("failed to read editor temp file '{}'", path.display()),
            &e,
        )
    })
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;

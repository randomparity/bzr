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

/// Quoting rules for an `EDITOR` value (ADR 0150).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grammar {
    /// POSIX shell quoting without expansion.
    Posix,
    /// Microsoft C runtime command-line rules.
    Windows,
}

impl Grammar {
    /// The grammar of the platform bzr was built for.
    const NATIVE: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Posix
    };
}

/// An `EDITOR` value split into a program and literal arguments.
#[derive(Debug)]
struct EditorCommand {
    /// The value as configured, quoted back in error messages.
    configured: String,
    program: String,
    args: Vec<String>,
}

impl EditorCommand {
    /// Whether the value starts with the program word written bare and then
    /// whitespace, as an unquoted path containing spaces does.
    fn program_ended_at_unquoted_whitespace(&self) -> bool {
        self.configured
            .trim_start_matches([' ', '\t', '\n'])
            .strip_prefix(self.program.as_str())
            .is_some_and(|rest| rest.starts_with([' ', '\t', '\n']))
    }
}

/// Words split from a value, or the reason the value is malformed.
type Words = std::result::Result<Vec<String>, &'static str>;

const UNTERMINATED: &str = "has an unterminated quote";

/// Split `value` into a program and arguments; nothing is expanded.
///
/// Errors: `BzrError::InputValidation` for an unterminated quote, a trailing
/// unescaped backslash (POSIX), or a value whose program word is empty.
fn parse_editor(value: &str, grammar: Grammar) -> Result<EditorCommand> {
    let words = match grammar {
        Grammar::Posix => split_posix(value),
        Grammar::Windows => split_windows(value),
    };
    let mut words = words
        .map_err(|reason| malformed_editor(value, reason))?
        .into_iter();
    match words.next() {
        Some(program) if !program.is_empty() => Ok(EditorCommand {
            configured: value.to_owned(),
            program,
            args: words.collect(),
        }),
        _ => Err(malformed_editor(value, "names no program")),
    }
}

fn malformed_editor(value: &str, reason: &str) -> BzrError {
    BzrError::input(format!(
        "EDITOR value '{value}' {reason}; quote a program path that contains spaces, \
         or unset EDITOR to use vi"
    ))
}

/// POSIX token recognition and quote removal, without any expansion.
fn split_posix(value: &str) -> Words {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' => words.extend(word.take()),
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(escaped) => word.get_or_insert_default().push(escaped),
                None => return Err("ends with an unescaped backslash"),
            },
            '\'' => posix_single_quoted(&mut chars, word.get_or_insert_default())?,
            '"' => posix_double_quoted(&mut chars, word.get_or_insert_default())?,
            other => word.get_or_insert_default().push(other),
        }
    }
    words.extend(word);
    Ok(words)
}

fn posix_single_quoted(
    chars: &mut std::str::Chars<'_>,
    word: &mut String,
) -> std::result::Result<(), &'static str> {
    for c in chars.by_ref() {
        if c == '\'' {
            return Ok(());
        }
        word.push(c);
    }
    Err(UNTERMINATED)
}

fn posix_double_quoted(
    chars: &mut std::str::Chars<'_>,
    word: &mut String,
) -> std::result::Result<(), &'static str> {
    while let Some(c) = chars.next() {
        match c {
            '"' => return Ok(()),
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(escaped @ ('$' | '`' | '"' | '\\')) => word.push(escaped),
                Some(other) => {
                    word.push('\\');
                    word.push(other);
                }
                None => break,
            },
            other => word.push(other),
        }
    }
    Err(UNTERMINATED)
}

/// Microsoft C runtime rules: a program word, then backslash-parity arguments.
fn split_windows(value: &str) -> Words {
    let value = value.trim_start_matches([' ', '\t']);
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let (program, rest) = windows_program(value)?;
    let mut words = vec![program];
    words.extend(windows_arguments(rest)?);
    Ok(words)
}

/// The program word: quotes toggle and are removed, backslashes are literal.
fn windows_program(value: &str) -> std::result::Result<(String, &str), &'static str> {
    let mut program = String::new();
    let mut quoted = false;
    for (index, c) in value.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => return Ok((program, &value[index..])),
            other => program.push(other),
        }
    }
    if quoted {
        Err(UNTERMINATED)
    } else {
        Ok((program, ""))
    }
}

fn windows_arguments(value: &str) -> Words {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut backslashes = 0;
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                let current = word.get_or_insert_default();
                push_backslashes(current, backslashes / 2);
                if backslashes % 2 == 1 || (quoted && chars.next_if_eq(&'"').is_some()) {
                    current.push('"');
                } else {
                    quoted = !quoted;
                }
                backslashes = 0;
            }
            ' ' | '\t' if !quoted => {
                flush_backslashes(&mut word, &mut backslashes);
                words.extend(word.take());
            }
            other => {
                flush_backslashes(&mut word, &mut backslashes);
                word.get_or_insert_default().push(other);
            }
        }
    }
    flush_backslashes(&mut word, &mut backslashes);
    if quoted {
        return Err(UNTERMINATED);
    }
    words.extend(word);
    Ok(words)
}

/// Emit a pending backslash run that no quote followed, literally.
fn flush_backslashes(word: &mut Option<String>, backslashes: &mut usize) {
    if *backslashes > 0 {
        push_backslashes(word.get_or_insert_default(), *backslashes);
        *backslashes = 0;
    }
}

fn push_backslashes(word: &mut String, count: usize) {
    word.extend(std::iter::repeat_n('\\', count));
}

/// Spawn `$EDITOR` (or `vi` fallback) on a freshly created tempfile
/// pre-populated with `initial`. Returns the post-edit file contents
/// as a UTF-8 string.
///
/// The value is split with the native grammar from ADR 0150; the draft path
/// follows the configured arguments as the last argument.
///
/// Errors:
/// - `BzrError::InputValidation` if `$EDITOR` is malformed (checked before the
///   draft is created) or exits non-zero.
/// - `BzrError::Io` if the editor cannot be launched or the tempfile cannot
///   be created or read.
/// - `BzrError::Config` if no unique editor tempfile name is available.
pub(crate) fn launch(initial: &str, prefix: &str, quiet: bool) -> Result<String> {
    let configured = match std::env::var("EDITOR") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => "vi".into(),
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err(BzrError::input("EDITOR must be valid UTF-8".into()));
        }
    };
    let editor = parse_editor(&configured, Grammar::NATIVE)?;
    let tmpfile = create_tempfile(prefix, initial)?;

    let result = edit_file(&editor, &tmpfile, quiet);
    if let Err(e) = tmpfile.close() {
        tracing::debug!("failed to remove editor temp file: {e}");
    }
    result
}

fn edit_file(editor: &EditorCommand, path: &Path, quiet: bool) -> Result<String> {
    let mut command = std::process::Command::new(&editor.program);
    command.args(&editor.args);
    if quiet {
        command.stdout(std::process::Stdio::null());
    }
    let status = command.arg(path).status().map_err(|e| {
        let hint = if editor.program_ended_at_unquoted_whitespace() {
            format!(
                " as program '{}'; quote a program path that contains spaces",
                editor.program
            )
        } else {
            String::new()
        };
        io_with_context(
            format!(
                "failed to launch editor '{}' for '{}'{hint}",
                editor.configured,
                path.display()
            ),
            &e,
        )
    })?;

    if !status.success() {
        return Err(BzrError::input(format!(
            "{} exited with error while editing '{}'",
            editor.configured,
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

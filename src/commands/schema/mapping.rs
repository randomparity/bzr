//! Which published schemas apply to each command (ADR 0258).

use std::sync::LazyLock;

use serde::Serialize;

use crate::error::{BzrError, Result};
use crate::output::result_types::write_result;
use crate::output::writers::Writers;
use crate::types::output::OutputFormat;

type Names = &'static [&'static str];

/// Every schema that one command can use, by role. The lists do not say which
/// flags select a schema. For an array, the schema describes one element.
#[derive(Debug, Serialize)]
pub(super) struct CommandSchemas {
    command: &'static str,
    input: Names,
    output: Names,
    dry_run: Names,
    progress: Names,
    note: Option<&'static str>,
}

/// A command that only prints results; the methods below add the other roles.
fn command(command: &'static str, output: Names) -> CommandSchemas {
    CommandSchemas {
        command,
        input: &[],
        output,
        dry_run: &[],
        progress: &[],
        note: None,
    }
}

impl CommandSchemas {
    fn input(mut self, input: Names) -> Self {
        self.input = input;
        self
    }

    fn dry_run(mut self, dry_run: Names) -> Self {
        self.dry_run = dry_run;
        self
    }

    /// Prints events of its own on stderr. The `error` event does not count:
    /// any command can print it under `--progress`.
    fn progress(mut self) -> Self {
        self.progress = &["progress-event"];
        self
    }

    /// Explains output that no schema describes.
    fn note(mut self, note: &'static str) -> Self {
        self.note = Some(note);
        self
    }

    /// The table-mode block: the command, then a line for each role in use.
    fn describe(&self) -> String {
        let mut lines = vec![self.command.to_owned()];
        for (label, names) in [
            ("input", self.input),
            ("output", self.output),
            ("dry run", self.dry_run),
            ("progress", self.progress),
        ] {
            if !names.is_empty() {
                lines.push(format!("  {label}: {}", names.join(", ")));
            }
        }
        lines.extend(self.note.map(|note| format!("  note: {note}")));
        lines.join("\n")
    }
}

/// Every command that runs, sorted by name. The tests compare this table with
/// the clap tree, the schema registry and the output of real commands.
pub(super) static COMMAND_SCHEMAS: LazyLock<Vec<CommandSchemas>> = LazyLock::new(|| {
    vec![
    command(
        "attachment download",
        &["download-result", "attachment-download-batch-result"],
    ),
    command("attachment list", &["attachment"]),
    command("attachment update", &["action-result"])
        .input(&["attachment-update-input"])
        .dry_run(&["dry-run-result"]),
    command(
        "attachment upload",
        &["upload-result", "attachment-upload-batch-result"],
    )
    .dry_run(&["dry-run-result"]),
    command("attachment view", &["attachment"]),
    command("auth login", &["auth-result"]),
    command("auth logout", &["auth-result"]),
    command("bug adjacency", &["bug-adjacency"]),
    command("bug blockers", &["bug-blockers"]),
    command("bug clone", &["action-result", "compound-create-result"]).dry_run(&["dry-run-result"]),
    command("bug close", &["action-result", "batch-result"]).dry_run(&["dry-run-result"]),
    command(
        "bug create",
        &[
            "action-result",
            "batch-create-result",
            "compound-create-result",
        ],
    )
    .input(&["bug-create-input"])
    .dry_run(&["dry-run-result", "batch-bug-dry-run-result"])
    .progress(),
    command("bug dup", &["action-result"]).dry_run(&["dry-run-result"]),
    command("bug external-bug add", &["external-bug-result"]).dry_run(&["dry-run-result"]),
    command("bug external-bug remove", &["external-bug-result"]).dry_run(&["dry-run-result"]),
    command("bug external-bug update", &["external-bug-result"]).dry_run(&["dry-run-result"]),
    command("bug history", &["history"]),
    command("bug links", &["bug-link"]).progress(),
    command("bug list", &["bug", "count-result"]).progress(),
    command("bug my", &["bug", "count-result"]).progress(),
    command("bug possible-duplicates", &["duplicate-candidate"]),
    command("bug reopen", &["action-result", "batch-result"]).dry_run(&["dry-run-result"]),
    command("bug requests", &["flag-request"]),
    command("bug resolve", &["action-result", "batch-result"]).dry_run(&["dry-run-result"]),
    command("bug search", &["bug", "count-result"]).progress(),
    command("bug tag", &["bug-tag-result"]).dry_run(&["dry-run-result"]),
    command("bug undo", &["bug-undo-result"]).dry_run(&["bug-undo-result"]),
    command(
        "bug update",
        &["action-result", "batch-result", "compound-update-result"],
    )
    .input(&["bug-update-input"])
    .dry_run(&["dry-run-result", "batch-bug-dry-run-result"])
    .progress(),
    command("bug view", &["bug", "bug-web-url", "multi-bug-view"]),
    command("classification list", &["classification"]),
    command("classification view", &["classification"]),
    command("comment add", &["action-result"]).dry_run(&["dry-run-result"]),
    command("comment list", &["comment"]),
    command("comment search-tags", &["search-result"]),
    command("comment tag", &["tag-result"]).dry_run(&["dry-run-result"]),
    command("completion", &[]).note("prints a shell script, not JSON"),
    command("component create", &["action-result"])
        .input(&["component-create-input"])
        .dry_run(&["dry-run-result"]),
    command("component list", &["component"]),
    command("component update", &["component-update-result"])
        .input(&["component-update-input"])
        .dry_run(&["component-update-dry-run-result"]),
    command("component view", &["component"]),
    command("config import-bugzillarc", &["config-import-result"]),
    command("config migrate-to-keyring", &["config-result"]),
    command("config remove-server", &["config-result"]),
    command("config rename-server", &["config-result"]),
    command("config set-default", &["config-result"]),
    command("config set-keyring", &["config-result"]),
    command("config set-server", &["config-result"]),
    command("config show", &["config"]),
    command("config unset-keyring", &["config-result"]),
    command("config update-server", &["config-result"]).dry_run(&["dry-run-result"]),
    command("field aliases", &["field-alias"]),
    command("field list", &["field-value", "field-name"]),
    command("group add-user", &["membership-result"]).dry_run(&["dry-run-result"]),
    command("group create", &["action-result"])
        .input(&["group-create-input"])
        .dry_run(&["dry-run-result"]),
    command("group list-users", &["user"]),
    command("group remove-user", &["membership-result"]).dry_run(&["dry-run-result"]),
    command("group update", &["action-result"])
        .input(&["group-update-input"])
        .dry_run(&["dry-run-result"]),
    command("group view", &["group"]),
    command("product create", &["action-result"])
        .input(&["product-create-input"])
        .dry_run(&["dry-run-result"]),
    command("product list", &["product"]),
    command("product update", &["action-result"])
        .input(&["product-update-input"])
        .dry_run(&["dry-run-result"]),
    command("product view", &["product"]),
    command("query compare", &["query-comparison"]),
    command("query delete", &["saved-result"]),
    command("query list", &["query-list"]),
    command("query run", &["bug", "count-result"]).progress(),
    command("query save", &["saved-result"]),
    command("query show", &["query"]),
    command("query snapshot", &["count-result"]),
    command("query update", &["saved-result"]),
    command("schema", &["command-schemas"]).note(
        "the list of schema names has no schema; a named schema prints as a JSON Schema document",
    ),
    command("server capabilities", &["server-capabilities"]),
    command("server info", &["server-info"]),
    command("skills install", &["skills-install-result"]).dry_run(&["skills-install-preview"]),
    command("skills list", &["skills-list"]),
    command("template delete", &["saved-result"]),
    command("template list", &["template-list"]),
    command("template save", &["saved-result"]),
    command("template show", &["template"]),
    command("template update", &["saved-result"]),
    command("user create", &["action-result"])
        .input(&["user-create-input"])
        .dry_run(&["dry-run-result"]),
    command("user search", &["user"]),
    command("user update", &["action-result"])
        .input(&["user-update-input"])
        .dry_run(&["dry-run-result"]),
    command("whoami", &["whoami"]),
]
});

/// Write the record of every command.
pub(super) fn write_all(format: OutputFormat, w: &mut Writers<'_>) {
    let blocks: Vec<_> = COMMAND_SCHEMAS
        .iter()
        .map(CommandSchemas::describe)
        .collect();
    write_result(&*COMMAND_SCHEMAS, &blocks.join("\n"), format, w.out);
}

/// Write the record of one command, named by its path after `bzr`.
pub(super) fn write_for(name: &str, format: OutputFormat, w: &mut Writers<'_>) -> Result<()> {
    let Some(entry) = COMMAND_SCHEMAS.iter().find(|entry| entry.command == name) else {
        return Err(unknown_command(name));
    };
    write_result(entry, &entry.describe(), format, w.out);
    Ok(())
}

fn unknown_command(name: &str) -> BzrError {
    let members: Vec<_> = COMMAND_SCHEMAS
        .iter()
        .map(|entry| entry.command)
        .filter(|command| {
            command
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with(' '))
        })
        .collect();
    let message = if members.is_empty() {
        format!("unknown command '{name}'; run `bzr schema --commands` to list the commands")
    } else {
        format!(
            "'{name}' is a group of commands; use one of: {}",
            members.join(", ")
        )
    };
    BzrError::input_field(message, "--for", Some(name.to_owned()))
}

#[cfg(test)]
#[path = "mapping_tests.rs"]
mod tests;

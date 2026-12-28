//! `bzr schema` — publish JSON Schemas for the tool's JSON contracts.
//!
//! Purely local: no config, network, or auth. Each schema describes either a
//! `--json` output body or a `--from-json` input payload so agents can
//! validate against a contract instead of branching per command. The schema
//! files are checked into `schemas/` at the repo root and embedded here at build
//! time; drift tests validate representative serialized values and structured
//! input parsers against them, so a contract change fails CI until the schema is
//! updated.
//!
//! The `mapping` module says which of these schemas apply to each command.

use crate::commands::runtime::invocation::CommandContext;
use crate::error::{BzrError, Result};
use crate::output::result_types::write_result;
use crate::output::writers::Writers;
use crate::types::output::OutputFormat;

mod mapping;

/// Every published schema as `(name, schema-json)`, embedded from `schemas/`.
/// Names are agent-facing and stable; keep this list sorted for the `schema`
/// listing and the not-found hint.
pub(crate) const SCHEMAS: &[(&str, &str)] = &[
    (
        "action-result",
        include_str!("../../schemas/action-result.json"),
    ),
    ("attachment", include_str!("../../schemas/attachment.json")),
    (
        "attachment-download-batch-result",
        include_str!("../../schemas/attachment-download-batch-result.json"),
    ),
    (
        "attachment-update-input",
        include_str!("../../schemas/attachment-update-input.json"),
    ),
    (
        "attachment-upload-batch-result",
        include_str!("../../schemas/attachment-upload-batch-result.json"),
    ),
    (
        "auth-result",
        include_str!("../../schemas/auth-result.json"),
    ),
    (
        "batch-bug-dry-run-result",
        include_str!("../../schemas/batch-bug-dry-run-result.json"),
    ),
    (
        "batch-create-result",
        include_str!("../../schemas/batch-create-result.json"),
    ),
    (
        "batch-result",
        include_str!("../../schemas/batch-result.json"),
    ),
    ("bug", include_str!("../../schemas/bug.json")),
    (
        "bug-adjacency",
        include_str!("../../schemas/bug-adjacency.json"),
    ),
    (
        "bug-blockers",
        include_str!("../../schemas/bug-blockers.json"),
    ),
    (
        "bug-create-input",
        include_str!("../../schemas/bug-create-input.json"),
    ),
    ("bug-link", include_str!("../../schemas/bug-link.json")),
    (
        "bug-tag-result",
        include_str!("../../schemas/bug-tag-result.json"),
    ),
    (
        "bug-undo-result",
        include_str!("../../schemas/bug-undo-result.json"),
    ),
    (
        "bug-update-input",
        include_str!("../../schemas/bug-update-input.json"),
    ),
    (
        "bug-update-receipt-header",
        include_str!("../../schemas/bug-update-receipt-header.json"),
    ),
    (
        "bug-update-record",
        include_str!("../../schemas/bug-update-record.json"),
    ),
    (
        "bug-web-url",
        include_str!("../../schemas/bug-web-url.json"),
    ),
    (
        "classification",
        include_str!("../../schemas/classification.json"),
    ),
    (
        "collision-evidence",
        include_str!("../../schemas/collision-evidence.json"),
    ),
    (
        "command-schemas",
        include_str!("../../schemas/command-schemas.json"),
    ),
    ("comment", include_str!("../../schemas/comment.json")),
    ("component", include_str!("../../schemas/component.json")),
    (
        "component-create-input",
        include_str!("../../schemas/component-create-input.json"),
    ),
    (
        "component-update-dry-run-result",
        include_str!("../../schemas/component-update-dry-run-result.json"),
    ),
    (
        "component-update-input",
        include_str!("../../schemas/component-update-input.json"),
    ),
    (
        "component-update-result",
        include_str!("../../schemas/component-update-result.json"),
    ),
    (
        "compound-create-result",
        include_str!("../../schemas/compound-create-result.json"),
    ),
    (
        "compound-update-result",
        include_str!("../../schemas/compound-update-result.json"),
    ),
    ("config", include_str!("../../schemas/config.json")),
    (
        "config-import-result",
        include_str!("../../schemas/config-import-result.json"),
    ),
    (
        "config-result",
        include_str!("../../schemas/config-result.json"),
    ),
    (
        "count-result",
        include_str!("../../schemas/count-result.json"),
    ),
    (
        "download-result",
        include_str!("../../schemas/download-result.json"),
    ),
    (
        "dry-run-result",
        include_str!("../../schemas/dry-run-result.json"),
    ),
    (
        "duplicate-candidate",
        include_str!("../../schemas/duplicate-candidate.json"),
    ),
    ("envelope", include_str!("../../schemas/envelope.json")),
    ("error", include_str!("../../schemas/error.json")),
    (
        "external-bug-result",
        include_str!("../../schemas/external-bug-result.json"),
    ),
    (
        "field-alias",
        include_str!("../../schemas/field-alias.json"),
    ),
    ("field-name", include_str!("../../schemas/field-name.json")),
    (
        "field-value",
        include_str!("../../schemas/field-value.json"),
    ),
    (
        "flag-request",
        include_str!("../../schemas/flag-request.json"),
    ),
    ("group", include_str!("../../schemas/group.json")),
    (
        "group-create-input",
        include_str!("../../schemas/group-create-input.json"),
    ),
    (
        "group-update-input",
        include_str!("../../schemas/group-update-input.json"),
    ),
    ("history", include_str!("../../schemas/history.json")),
    (
        "membership-result",
        include_str!("../../schemas/membership-result.json"),
    ),
    (
        "multi-bug-view",
        include_str!("../../schemas/multi-bug-view.json"),
    ),
    ("product", include_str!("../../schemas/product.json")),
    (
        "product-create-input",
        include_str!("../../schemas/product-create-input.json"),
    ),
    (
        "product-update-input",
        include_str!("../../schemas/product-update-input.json"),
    ),
    (
        "progress-event",
        include_str!("../../schemas/progress-event.json"),
    ),
    ("query", include_str!("../../schemas/query.json")),
    (
        "query-comparison",
        include_str!("../../schemas/query-comparison.json"),
    ),
    ("query-list", include_str!("../../schemas/query-list.json")),
    (
        "query-snapshot",
        include_str!("../../schemas/query-snapshot.json"),
    ),
    (
        "saved-result",
        include_str!("../../schemas/saved-result.json"),
    ),
    (
        "search-result",
        include_str!("../../schemas/search-result.json"),
    ),
    (
        "server-capabilities",
        include_str!("../../schemas/server-capabilities.json"),
    ),
    (
        "server-info",
        include_str!("../../schemas/server-info.json"),
    ),
    (
        "skills-install-preview",
        include_str!("../../schemas/skills-install-preview.json"),
    ),
    (
        "skills-install-result",
        include_str!("../../schemas/skills-install-result.json"),
    ),
    (
        "skills-list",
        include_str!("../../schemas/skills-list.json"),
    ),
    ("tag-result", include_str!("../../schemas/tag-result.json")),
    ("template", include_str!("../../schemas/template.json")),
    (
        "template-list",
        include_str!("../../schemas/template-list.json"),
    ),
    (
        "upload-result",
        include_str!("../../schemas/upload-result.json"),
    ),
    ("user", include_str!("../../schemas/user.json")),
    (
        "user-create-input",
        include_str!("../../schemas/user-create-input.json"),
    ),
    (
        "user-update-input",
        include_str!("../../schemas/user-update-input.json"),
    ),
    ("whoami", include_str!("../../schemas/whoami.json")),
];

/// Look up a schema by name.
fn find(name: &str) -> Option<&'static str> {
    SCHEMAS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, body)| *body)
}

/// Print a published JSON Schema, or the list of available schema names when
/// `name` is `None`.
#[expect(
    clippy::unused_async,
    reason = "command handlers share the async dispatch signature"
)]
pub async fn execute(name: Option<&str>, ctx: &CommandContext, w: &mut Writers<'_>) -> Result<()> {
    let format = ctx.format();
    let Some(name) = name else {
        write_list(format, w);
        return Ok(());
    };
    write_one(name, w)
}

/// Print the schemas that apply to `command`, or to every command when it is
/// `None`.
pub(crate) fn write_mapping(
    command: Option<&str>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let Some(command) = command else {
        mapping::write_all(ctx.format(), w);
        return Ok(());
    };
    mapping::write_for(command, ctx.format(), w)
}

/// Write a single named schema verbatim. A schema is itself a JSON document, so
/// it is emitted as-is regardless of `--format` (no table/NDJSON projection).
fn write_one(name: &str, w: &mut Writers<'_>) -> Result<()> {
    let Some(body) = find(name) else {
        return Err(BzrError::input(format!(
            "unknown schema '{name}'; available: {}",
            available_names().join(", ")
        )));
    };
    // Embedded files already end with a newline; write verbatim.
    let _ = write!(w.out, "{body}");
    Ok(())
}

/// List available schema names: one per line for table, a JSON array for
/// `--json`, one JSON string per line for `--output ndjson`.
fn write_list(format: OutputFormat, w: &mut Writers<'_>) {
    let names = available_names();
    let table = names.join("\n");
    write_result(&names, &table, format, w.out);
}

/// The published schema names, in registry order.
fn available_names() -> Vec<&'static str> {
    SCHEMAS.iter().map(|(name, _)| *name).collect()
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;

use std::io::Write;

use serde::Serialize;

use super::formatting::write_json_family;
use crate::types::output::OutputFormat;

// ── Result output ───────────────────────────────────────────────────

/// Print a mutation result: the typed payload under `--json`/`--output ndjson`, or the
/// composed `human_message` verbatim in table mode. The table arm is a "print composed
/// string" seam: it does not escape `human_message`, because its inputs are built by
/// callers outside `src/output/` and `src/commands/schema.rs` relies on embedded newlines.
/// A caller that composes server-controlled data into `human_message` must escape its own
/// interpolations with `escape_terminal_controls` (ADR 0070). The callers that do:
/// `comment tag` and `comment search-tags` (server-echoed tag text) and
/// `attachment download` (the server-derived destination name).
pub fn write_result<W: Write + ?Sized>(
    value: &(impl Serialize + ?Sized),
    human_message: &str,
    format: OutputFormat,
    out: &mut W,
) {
    match format {
        OutputFormat::Json | OutputFormat::Ndjson => write_json_family(value, format, out),
        OutputFormat::Table => {
            let _ = writeln!(out, "{human_message}");
        }
    }
}

/// Write a "saved <resource>" confirmation. JSON emits
/// `{"name": ..., "action": <verb lowercased>}`; the table form prints
/// `human_message`. Shared by the saved-query and saved-template writers,
/// whose only difference is the human-readable summary line.
pub fn write_saved<W: Write + ?Sized>(
    name: &str,
    verb: &str,
    human_message: &str,
    format: OutputFormat,
    out: &mut W,
) {
    write_result(
        &serde_json::json!({"name": name, "action": verb.to_lowercase()}),
        human_message,
        format,
        out,
    );
}

/// Count-only result for `--count`: serializes as `{"count": N}` under JSON;
/// the table form prints just the integer.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct CountResult {
    pub count: usize,
}

impl CountResult {
    #[must_use]
    pub fn new(count: usize) -> Self {
        Self { count }
    }
}

/// Write a count-only result: `{"count": N}` under JSON, a bare integer for
/// the table form. Shared by the `--count` paths of `bug list`/`search`/`my`.
pub fn write_count<W: Write + ?Sized>(count: usize, format: OutputFormat, out: &mut W) {
    write_result(&CountResult::new(count), &count.to_string(), format, out);
}

// ── Action result types ─────────────────────────────────────────────

/// Resource type for mutation result payloads.
#[derive(Debug, Serialize)]
pub enum ResourceKind {
    #[serde(rename = "bug")]
    Bug,
    #[serde(rename = "attachment")]
    Attachment,
    #[serde(rename = "comment")]
    Comment,
    #[serde(rename = "user")]
    User,
    #[serde(rename = "group")]
    Group,
    #[serde(rename = "product")]
    Product,
    #[serde(rename = "component")]
    Component,
    #[serde(rename = "server")]
    Server,
    #[serde(rename = "external_bug")]
    ExternalBug,
}

/// Action type for mutation result payloads.
#[derive(Debug, Serialize)]
pub enum ActionKind {
    #[serde(rename = "created")]
    Created,
    #[serde(rename = "updated")]
    Updated,
    #[serde(rename = "added")]
    Added,
    #[serde(rename = "removed")]
    Removed,
    #[serde(rename = "renamed")]
    Renamed,
    #[serde(rename = "downloaded")]
    Downloaded,
    #[serde(rename = "dry-run")]
    DryRun,
}

/// Typed result payload for JSON output of mutation operations.
///
/// Covers standard CRUD results with an `id` and optional `name`.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct ActionResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub resource: ResourceKind,
    pub action: ActionKind,
}

impl ActionResult {
    pub fn created(id: u64, resource: ResourceKind) -> Self {
        Self {
            id: Some(id),
            name: None,
            resource,
            action: ActionKind::Created,
        }
    }

    pub fn created_named(id: u64, name: impl Into<String>, resource: ResourceKind) -> Self {
        Self {
            id: Some(id),
            name: Some(name.into()),
            resource,
            action: ActionKind::Created,
        }
    }

    pub fn updated(id: u64, resource: ResourceKind) -> Self {
        Self {
            id: Some(id),
            name: None,
            resource,
            action: ActionKind::Updated,
        }
    }

    pub fn updated_named(id: Option<u64>, name: impl Into<String>, resource: ResourceKind) -> Self {
        Self {
            id,
            name: Some(name.into()),
            resource,
            action: ActionKind::Updated,
        }
    }
}

/// Typed result payload for a `--dry-run` mutation preview.
///
/// Serializes the normal mutation marker (`resource`, `action: "dry-run"`)
/// plus affected existing resource `ids` when available and the `changes`
/// payload that *would* be sent to the write API. `changes` is generic over the
/// request type so create and update payloads can share one result shape
/// without an intermediate `serde_json::Value`.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct DryRunResult<'a, P: Serialize> {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub ids: &'a [u64],
    pub changes: &'a P,
}

impl<'a, P: Serialize> DryRunResult<'a, P> {
    /// Build a dry-run preview for `resource`, listing numeric resource `ids`
    /// when available (empty for name-keyed or create-shaped operations) and
    /// the would-be request `changes`.
    pub fn new(resource: ResourceKind, ids: &'a [u64], changes: &'a P) -> Self {
        Self {
            resource,
            action: ActionKind::DryRun,
            ids,
            changes,
        }
    }
}

#[cfg(test)]
#[path = "result_types_tests.rs"]
mod tests;

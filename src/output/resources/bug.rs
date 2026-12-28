use std::collections::HashSet;
use std::io::Write;

use colored::Colorize;
use serde::Serialize;
use serde_json::Value;

use crate::output::formatting::{
    disable_color_for_tests, escape_terminal_controls, projected_value, render_flags_inline,
    shorten_email, truncate, write_divider, write_field, write_formatted_projected,
    write_json_family, write_json_with_metadata, write_status_field, write_table_records,
    SUMMARY_TRUNCATE_WIDTH,
};
use crate::output::pagination::ResultMetadata;
use crate::output::resources::batch_error::BatchErrorDetails;
use crate::output::result_types::{ActionKind, ResourceKind};
use crate::types::bug::{
    apply_exclude, canonical_excludes, canonical_field_list, default_selected_fields,
    field_selected, partition_include, selected_custom_detail_fields, Bug, BugAdjacencyError,
    BugAdjacencyRequest, BugAdjacencyResult, BugField, BugLink, ColumnSpec, HistoryEntry,
    HistoryRecord, SelectedBugField,
};
use crate::types::output::OutputFormat;
use crate::validation::fields::FieldProjection;

/// Requested bug-tag delta; these lists are not the resulting tag set.
#[derive(Debug, Serialize)]
pub(crate) struct BugTagResult<'a> {
    bug_id: u64,
    added: &'a [String],
    removed: &'a [String],
    resource: ResourceKind,
    action: ActionKind,
}

impl<'a> BugTagResult<'a> {
    pub(crate) fn new(bug_id: u64, added: &'a [String], removed: &'a [String]) -> Self {
        Self {
            bug_id,
            added,
            removed,
            resource: ResourceKind::Bug,
            action: ActionKind::Updated,
        }
    }
}

/// Identity of an external link affected by one mutation.
#[derive(Debug, Serialize)]
pub(crate) struct ExternalBugResult<'a> {
    bug_id: u64,
    tracker_id: u64,
    external_id: &'a str,
    resource: ResourceKind,
    action: ActionKind,
}

impl<'a> ExternalBugResult<'a> {
    pub(crate) fn new(
        bug_id: u64,
        tracker_id: u64,
        external_id: &'a str,
        action: ActionKind,
    ) -> Self {
        Self {
            bug_id,
            tracker_id,
            external_id,
            resource: ResourceKind::ExternalBug,
            action,
        }
    }
}

/// A web-view target retaining the original string ID or alias.
#[derive(Debug, Serialize)]
pub(crate) struct BugWebUrl {
    pub(crate) id: String,
    pub(crate) url: String,
}

pub(crate) fn write_bug_web_urls(urls: &[BugWebUrl], format: OutputFormat, out: &mut dyn Write) {
    write_json_family(urls, format, out);
}

/// Bugzilla's sentinel for "no target milestone set". Suppressed in detail
/// output so a bug without a milestone does not print a noise row.
const UNSET_MILESTONE: &str = "---";

fn join_ids(ids: &[u64]) -> String {
    ids.iter()
        .map(std::string::ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn join_strings(values: Option<&[String]>) -> String {
    values.map(|values| values.join(", ")).unwrap_or_default()
}

/// Resolve `spec` into the ordered list of columns to render. Unknown
/// include tokens are reported as a warning on `err`. If every requested
/// token is unknown, falls back to the default column set so output stays
/// useful. Infallible by design: callers reject fully-degenerate selections
/// before the network request.
fn resolve_columns<'a, E: Write + ?Sized>(
    spec: ColumnSpec<'a>,
    err: &mut E,
) -> Vec<SelectedBugField<'a>> {
    let mut columns = match spec.include {
        None => default_selected_fields(),
        Some(list) => {
            let partition = partition_include(list);
            if !partition.unknown.is_empty() {
                let _ = writeln!(
                    err,
                    "warning: ignoring unknown field(s): {}",
                    partition.unknown.join(", ")
                );
            }
            if partition.ordered.is_empty() {
                default_selected_fields()
            } else {
                partition.ordered
            }
        }
    };
    apply_exclude(&mut columns, spec.exclude);
    columns
}

/// Project a serialized bug object to honor `spec` (gh-style trimming):
/// a non-blank `include` retains exactly the named canonical keys; `exclude`
/// drops the named canonical keys; neither (or a blank include) leaves the
/// object untouched. Aliases resolve to canonical keys via the same primitives
/// table mode uses. Unknown tokens are inert — they name no key in the object,
/// so they neither add nor remove anything; command preflight owns unknown
/// field warnings.
pub fn bug_to_json(bug: &Bug, spec: ColumnSpec<'_>) -> serde_json::Value {
    let mut value = serde_json::to_value(bug).expect("Bug serializes to JSON");
    if let serde_json::Value::Object(map) = &mut value {
        if let Some(include) = canonical_field_list(spec.include) {
            let keep: HashSet<&str> = include.split(',').collect();
            map.retain(|k, _| keep.contains(k.as_str()));
        }
        for canonical in canonical_excludes(spec.exclude) {
            map.remove(canonical);
        }
    }
    value
}

/// [`bug_to_json`] over a slice, for the array output paths.
pub fn bugs_to_json(bugs: &[Bug], spec: ColumnSpec<'_>) -> Vec<serde_json::Value> {
    bugs.iter().map(|bug| bug_to_json(bug, spec)).collect()
}

fn render_custom_value(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(value @ (Value::Array(_) | Value::Object(_))) => value.to_string(),
        Some(Value::Null) | None => String::new(),
    }
}

fn render_selected_field(field: SelectedBugField<'_>, bug: &Bug) -> String {
    match field {
        SelectedBugField::BuiltIn(field) => render_builtin_field(field, bug),
        SelectedBugField::Custom(name) => render_custom_value(bug.custom_fields.get(name)),
    }
}

fn render_builtin_field(field: BugField, bug: &Bug) -> String {
    match field {
        BugField::Id => bug.id.to_string(),
        BugField::Status => bug.status.clone().unwrap_or_default(),
        BugField::Priority => bug.priority.clone().unwrap_or_default(),
        BugField::AssignedTo => shorten_email(bug.assigned_to.as_deref().unwrap_or("")),
        BugField::QaContact => shorten_email(bug.qa_contact.as_deref().unwrap_or("")),
        BugField::Summary => truncate(bug.summary.as_deref().unwrap_or(""), SUMMARY_TRUNCATE_WIDTH),
        BugField::Severity => bug.severity.clone().unwrap_or_default(),
        BugField::Product => bug.product.clone().unwrap_or_default(),
        BugField::Component => join_strings(bug.component.as_deref()),
        BugField::Resolution => bug.resolution.clone().unwrap_or_default(),
        BugField::Version => join_strings(bug.version.as_deref()),
        BugField::Creator => bug.creator.clone().unwrap_or_default(),
        BugField::CreationTime => bug.creation_time.clone().unwrap_or_default(),
        BugField::LastChangeTime => bug.last_change_time.clone().unwrap_or_default(),
        BugField::Url => bug.url.clone().unwrap_or_default(),
        BugField::Whiteboard => bug.whiteboard.clone().unwrap_or_default(),
        BugField::OpSys => bug.op_sys.clone().unwrap_or_default(),
        BugField::Platform => bug.platform.clone().unwrap_or_default(),
        BugField::Deadline => bug.deadline.clone().unwrap_or_default(),
        BugField::Keywords => bug.keywords.join(", "),
        BugField::Alias => bug.alias.join(", "),
        BugField::SeeAlso => bug.see_also.join(", "),
        BugField::Blocks => join_ids(&bug.blocks),
        BugField::DependsOn => join_ids(&bug.depends_on),
        BugField::Cc => bug.cc.join(", "),
        BugField::DupeOf => bug.dupe_of.map(|id| id.to_string()).unwrap_or_default(),
        BugField::TargetMilestone => bug.target_milestone.clone().unwrap_or_default(),
        BugField::Groups => bug.groups.join(", "),
        BugField::EstimatedTime => bug
            .estimated_time
            .map_or_else(String::new, |v| v.to_string()),
        BugField::RemainingTime => bug
            .remaining_time
            .map_or_else(String::new, |v| v.to_string()),
        BugField::Flags => render_flags_inline(&bug.flags),
        BugField::Tags => bug.tags.join(", "),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "separate output streams are an established resource-writer boundary"
)]
pub fn write_bugs<W: Write + ?Sized, E: Write + ?Sized>(
    bugs: &[Bug],
    metadata: &ResultMetadata,
    spec: ColumnSpec<'_>,
    format: OutputFormat,
    width: Option<usize>,
    out: &mut W,
    err: &mut E,
) {
    disable_color_for_tests();
    match format {
        OutputFormat::Json => {
            write_json_with_metadata(&bugs_to_json(bugs, spec), Some(metadata), out);
        }
        OutputFormat::Ndjson => write_json_family(&bugs_to_json(bugs, spec), format, out),
        OutputFormat::Table => {
            if bugs.is_empty() {
                let _ = writeln!(out, "No bugs found.");
                return;
            }
            let columns = resolve_columns(spec, err);
            let headers: Vec<String> = columns.iter().map(|field| (*field).header()).collect();
            let header_refs: Vec<&str> = headers.iter().map(String::as_str).collect();
            write_table_records(
                &header_refs,
                bugs.iter().map(|bug| {
                    columns
                        .iter()
                        .map(|field| render_selected_field(*field, bug))
                        .collect()
                }),
                width,
                out,
            );
        }
    }
}

pub fn write_bug_detail<W: Write + ?Sized>(
    bug: &Bug,
    spec: ColumnSpec<'_>,
    format: OutputFormat,
    out: &mut W,
) {
    disable_color_for_tests();
    match format {
        OutputFormat::Json | OutputFormat::Ndjson => {
            write_json_family(&bug_to_json(bug, spec), format, out);
        }
        OutputFormat::Table => write_bug_detail_table(bug, spec, out),
    }
}

struct DetailRow {
    label: &'static str,
    value: String,
}

#[derive(Clone, Copy)]
enum DetailValue {
    Status,
    OptionalText(fn(&Bug) -> Option<&str>),
    OptionalId(fn(&Bug) -> Option<u64>),
    OptionalHours(fn(&Bug) -> Option<f64>),
    StringList(fn(&Bug) -> &[String]),
    OptionalStringList(fn(&Bug) -> Option<&[String]>),
    IdList(fn(&Bug) -> &[u64]),
    TargetMilestone,
    Flags,
}

#[derive(Clone, Copy)]
struct BuiltinDetailField {
    field: BugField,
    label: &'static str,
    value: DetailValue,
}

const BUILTIN_DETAIL_FIELDS: &[BuiltinDetailField] = &[
    BuiltinDetailField {
        field: BugField::Alias,
        label: "Alias",
        value: DetailValue::StringList(|bug| &bug.alias),
    },
    BuiltinDetailField {
        field: BugField::SeeAlso,
        label: "See Also",
        value: DetailValue::StringList(|bug| &bug.see_also),
    },
    BuiltinDetailField {
        field: BugField::Status,
        label: "Status",
        value: DetailValue::Status,
    },
    BuiltinDetailField {
        field: BugField::Resolution,
        label: "Resolution",
        value: DetailValue::OptionalText(|bug| bug.resolution.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::DupeOf,
        label: "Duplicate of",
        value: DetailValue::OptionalId(|bug| bug.dupe_of),
    },
    BuiltinDetailField {
        field: BugField::Product,
        label: "Product",
        value: DetailValue::OptionalText(|bug| bug.product.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::Component,
        label: "Component",
        value: DetailValue::OptionalStringList(|bug| bug.component.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::TargetMilestone,
        label: "Target Milestone",
        value: DetailValue::TargetMilestone,
    },
    BuiltinDetailField {
        field: BugField::AssignedTo,
        label: "Assignee",
        value: DetailValue::OptionalText(|bug| bug.assigned_to.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::QaContact,
        label: "QA Contact",
        value: DetailValue::OptionalText(|bug| bug.qa_contact.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::Priority,
        label: "Priority",
        value: DetailValue::OptionalText(|bug| bug.priority.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::Severity,
        label: "Severity",
        value: DetailValue::OptionalText(|bug| bug.severity.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::Creator,
        label: "Creator",
        value: DetailValue::OptionalText(|bug| bug.creator.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::CreationTime,
        label: "Created",
        value: DetailValue::OptionalText(|bug| bug.creation_time.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::LastChangeTime,
        label: "Updated",
        value: DetailValue::OptionalText(|bug| bug.last_change_time.as_deref()),
    },
    BuiltinDetailField {
        field: BugField::Keywords,
        label: "Keywords",
        value: DetailValue::StringList(|bug| &bug.keywords),
    },
    BuiltinDetailField {
        field: BugField::Blocks,
        label: "Blocks",
        value: DetailValue::IdList(|bug| &bug.blocks),
    },
    BuiltinDetailField {
        field: BugField::DependsOn,
        label: "Depends on",
        value: DetailValue::IdList(|bug| &bug.depends_on),
    },
    BuiltinDetailField {
        field: BugField::Groups,
        label: "Groups",
        value: DetailValue::StringList(|bug| &bug.groups),
    },
    BuiltinDetailField {
        field: BugField::EstimatedTime,
        label: "Estimated time",
        value: DetailValue::OptionalHours(|bug| bug.estimated_time),
    },
    BuiltinDetailField {
        field: BugField::RemainingTime,
        label: "Remaining time",
        value: DetailValue::OptionalHours(|bug| bug.remaining_time),
    },
    BuiltinDetailField {
        field: BugField::Flags,
        label: "Flags",
        value: DetailValue::Flags,
    },
];

fn render_builtin_detail_field(field: BuiltinDetailField, bug: &Bug) -> Option<DetailRow> {
    let value = match field.value {
        // Raw: `write_bug_detail_table` routes this one row through
        // `write_status_field`, which escapes before it colours.
        DetailValue::Status => bug.status.as_deref().unwrap_or("-").to_string(),
        DetailValue::OptionalText(accessor) => accessor(bug).unwrap_or("-").to_string(),
        DetailValue::OptionalId(accessor) => accessor(bug)?.to_string(),
        DetailValue::OptionalHours(accessor) => accessor(bug)?.to_string(),
        DetailValue::StringList(accessor) => {
            let values = accessor(bug);
            if values.is_empty() {
                return None;
            }
            values.join(", ")
        }
        DetailValue::OptionalStringList(accessor) => {
            let values = accessor(bug)?;
            if values.is_empty() {
                return None;
            }
            values.join(", ")
        }
        DetailValue::IdList(accessor) => {
            let values = accessor(bug);
            if values.is_empty() {
                return None;
            }
            join_ids(values)
        }
        DetailValue::TargetMilestone => {
            let milestone = bug.target_milestone.as_deref().unwrap_or_default();
            if milestone.is_empty() || milestone == UNSET_MILESTONE {
                return None;
            }
            milestone.to_string()
        }
        DetailValue::Flags => {
            if bug.flags.is_empty() {
                return None;
            }
            render_flags_inline(&bug.flags)
        }
    };
    Some(DetailRow {
        label: field.label,
        value,
    })
}

fn write_bug_detail_table(bug: &Bug, spec: ColumnSpec<'_>, out: &mut (impl Write + ?Sized)) {
    if field_selected(spec, "summary") {
        let _ = writeln!(
            out,
            "{} #{}\n{}\n",
            "Bug".bold(),
            bug.id.to_string().bold(),
            escape_terminal_controls(bug.summary.as_deref().unwrap_or("unknown")).bold()
        );
    } else {
        let _ = writeln!(out, "{} #{}\n", "Bug".bold(), bug.id.to_string().bold());
    }
    for detail in BUILTIN_DETAIL_FIELDS {
        if !field_selected(spec, detail.field.canonical()) {
            continue;
        }
        if let Some(row) = render_builtin_detail_field(*detail, bug) {
            if detail.field == BugField::Status {
                write_status_field(out, row.label, &row.value);
            } else {
                write_field(out, row.label, &row.value);
            }
        }
    }
    for name in selected_custom_detail_fields(spec) {
        write_field(out, name, &render_custom_value(bug.custom_fields.get(name)));
    }
}

/// Render bug history as the human-readable table: one colorized block per
/// history entry with its nested field changes. JSON/ndjson output goes through
/// [`write_history_json`] instead, which emits flattened per-field records.
pub fn write_history_table<W: Write + ?Sized>(history: &[HistoryEntry], out: &mut W) {
    disable_color_for_tests();
    for entry in history {
        let _ = writeln!(
            out,
            "{} by {} ({})",
            "Change".bold(),
            escape_terminal_controls(&entry.who).cyan(),
            escape_terminal_controls(&entry.when),
        );
        for change in &entry.changes {
            let attachment_suffix = change
                .attachment_id
                .map(|id| format!(" [attachment #{id}]"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "  {}{attachment_suffix}:",
                escape_terminal_controls(&change.field_name).bold()
            );
            if let Some(removed) = change.removed.as_deref().filter(|value| !value.is_empty()) {
                let _ = writeln!(out, "    - {}", escape_terminal_controls(removed).red());
            }
            if let Some(added) = change.added.as_deref().filter(|value| !value.is_empty()) {
                let _ = writeln!(out, "    + {}", escape_terminal_controls(added).green());
            }
        }
        write_divider(out);
    }
}

/// Render bug history as flattened change records (one per changed field) for the
/// JSON family. An empty slice emits an empty array (`--json`) or nothing
/// (`--output ndjson`), per the shared `write_json_family` contract — agents
/// always receive valid JSON. See ADR 0008 and `schemas/history.json`.
pub fn write_history_json<W: Write + ?Sized>(
    records: &[HistoryRecord],
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_json_family(&projected_value(records, projection), format, out);
}

/// One history record attributed to its bug, for multi-ID output. Single-ID
/// output keeps the bare public [`HistoryRecord`] (ADR 0255).
#[derive(Debug, Serialize)]
pub(crate) struct BugHistoryRecord {
    pub(crate) bug_id: u64,
    #[serde(flatten)]
    pub(crate) record: HistoryRecord,
}

/// Multi-ID form of [`write_history_json`]: one flat array or stream.
pub(crate) fn write_bug_history_json<W: Write + ?Sized>(
    records: &[BugHistoryRecord],
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_json_family(&projected_value(records, projection), format, out);
}

/// Render relationship records (`bug links`). JSON/ndjson serialize the slice;
/// table mode prints a fixed six-column grid. JSON includes metadata even for
/// an empty slice, and `projection` trims the records only, never the metadata;
/// empty tables/NDJSON have no rows. The command supplies the empty-table
/// message so it can name the root id.
pub fn write_bug_links<W: Write + ?Sized>(
    links: &[BugLink],
    metadata: &ResultMetadata,
    (format, projection): (OutputFormat, &FieldProjection),
    width: Option<usize>,
    out: &mut W,
) {
    if format == OutputFormat::Json {
        write_json_with_metadata(&projected_value(links, projection), Some(metadata), out);
        return;
    }
    write_formatted_projected(links, format, projection, out, |links, out| {
        if links.is_empty() {
            return;
        }
        write_table_records(
            &["ID", "RELATION", "DIR", "DEPTH", "STATUS", "SUMMARY"],
            links.iter().map(|link| {
                vec![
                    link.id.to_string(),
                    link.relation.as_str().to_string(),
                    link.direction.as_str().to_string(),
                    link.depth.to_string(),
                    link.status.clone().unwrap_or_default(),
                    link.summary
                        .as_deref()
                        .map(|s| truncate(s, SUMMARY_TRUNCATE_WIDTH))
                        .unwrap_or_default(),
                ]
            }),
            width,
            out,
        );
    });
}

/// Render a bounded adjacency result as a structured payload or two fixed table sections.
pub fn write_bug_adjacency<W: Write + ?Sized>(
    result: &mut BugAdjacencyResult,
    format: OutputFormat,
    width: Option<usize>,
    out: &mut W,
) {
    disable_color_for_tests();
    for bug in &mut result.bugs {
        bug.canonicalize_relations();
    }
    match format {
        OutputFormat::Json | OutputFormat::Ndjson => write_json_family(result, format, out),
        OutputFormat::Table => write_bug_adjacency_table(result, width, out),
    }
}

fn write_bug_adjacency_table(
    result: &BugAdjacencyResult,
    width: Option<usize>,
    out: &mut (impl Write + ?Sized),
) {
    let _ = writeln!(out, "Requests");
    write_table_records(
        &["REQUESTED", "RESULT"],
        result.requests.iter().map(|request| {
            let (requested, outcome) = match request {
                BugAdjacencyRequest::Success { requested, bug_id } => {
                    (requested, bug_id.to_string())
                }
                BugAdjacencyRequest::Failure { requested, error } => {
                    (requested, format_adjacency_error(*error))
                }
            };
            vec![requested.clone(), outcome]
        }),
        width,
        out,
    );

    let _ = writeln!(out, "\nCanonical bugs");
    write_table_records(
        &[
            "ID",
            "SUMMARY",
            "STATUS",
            "RESOLUTION",
            "PRODUCT",
            "VERSION",
            "ASSIGNEE",
            "LAST CHANGE TIME",
            "TARGET MILESTONE",
            "BLOCKS",
            "DEPENDS ON",
        ],
        result.bugs.iter().map(|bug| {
            vec![
                bug.id.to_string(),
                bug.summary.clone().unwrap_or_default(),
                bug.status.clone().unwrap_or_default(),
                bug.resolution.clone().unwrap_or_default(),
                bug.product.clone().unwrap_or_default(),
                join_strings(bug.version.as_deref()),
                bug.assigned_to.clone().unwrap_or_default(),
                bug.last_change_time.clone().unwrap_or_default(),
                bug.target_milestone.clone().unwrap_or_default(),
                join_ids(&bug.blocks),
                join_ids(&bug.depends_on),
            ]
        }),
        width,
        out,
    );
}

fn format_adjacency_error(error: BugAdjacencyError) -> String {
    let label = match error {
        BugAdjacencyError::NotFoundAlias | BugAdjacencyError::NotFoundId => "NOT FOUND",
        BugAdjacencyError::Inaccessible => "INACCESSIBLE",
    };
    format!("{label} ({})", error.api_code())
}

/// One row in a multi-ID `bzr bug view` output stream.
///
/// Used by [`write_multi_bug_view`] to interleave successful detail
/// blocks with `UNAVAILABLE` placeholder blocks for inaccessible bugs.
#[non_exhaustive]
#[derive(Debug)]
pub enum MultiBugRow {
    Ok(Box<Bug>),
    Failed { id: String, error: String },
}

/// Render a multi-ID `bzr bug view` result.
///
/// JSON mode is **not** handled here — the caller builds the
/// `{"bugs": [...], "failed": [...]}` wrapper itself (projecting each bug via
/// [`bug_to_json`]). This function only covers table mode: argument-order
/// detail blocks for `Ok`, visually distinct `UNAVAILABLE` placeholder blocks
/// for `Failed`, with a `─`-divider line between every pair of blocks (no
/// trailing divider).
pub fn write_multi_bug_view<W: Write + ?Sized>(
    rows: &[MultiBugRow],
    spec: ColumnSpec<'_>,
    out: &mut W,
) {
    disable_color_for_tests();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            write_divider(out);
        }
        match row {
            MultiBugRow::Ok(bug) => write_bug_detail_table(bug, spec, out),
            MultiBugRow::Failed { id, error } => write_unavailable_block(id, error, out),
        }
    }
}

fn write_unavailable_block(id: &str, error: &str, out: &mut (impl Write + ?Sized)) {
    let _ = writeln!(
        out,
        "{} #{} — {}",
        "Bug".bold(),
        escape_terminal_controls(id).bold(),
        "UNAVAILABLE".red().bold()
    );
    let _ = writeln!(out, "  Error: {}", escape_terminal_controls(error));
}

/// Extend the existing action or compound payload only for a bug update.
#[derive(Debug, Serialize)]
pub(crate) struct SingleUpdate<T> {
    #[serde(flatten)]
    pub result: T,
    pub updates: [crate::types::bug::UpdateRecord; 1],
}

/// Typed result payload for batch update operations.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct BatchResult {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub succeeded: Vec<u64>,
    pub failed: Vec<BatchFailure>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub updates: Vec<crate::types::bug::UpdateRecord>,
}

/// A single failure in a batch operation.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct BatchFailure {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<serde_json::Value>,
    pub id: u64,
    pub error: String,
    /// A failed tag step does not establish the write outcome. Check the
    /// matching update before recovering. Repeating a comment may duplicate it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(flatten)]
    pub details: Option<BatchErrorDetails>,
}

impl BatchFailure {
    pub fn with_error_details(mut self, error: &crate::error::BzrError) -> Self {
        if let crate::error::BzrError::MidAirCollision { evidence, .. } = error {
            self.evidence = Some(serde_json::json!(evidence));
        }
        self.details = Some(BatchErrorDetails::from(error));
        self
    }

    pub fn new(id: u64, error: impl Into<String>) -> Self {
        Self {
            evidence: None,
            id,
            error: error.into(),
            details: None,
            step: None,
        }
    }

    pub fn comment_tags(id: u64, error: impl Into<String>) -> Self {
        Self {
            evidence: None,
            id,
            error: error.into(),
            details: None,
            step: Some("comment_tags".to_string()),
        }
    }
}

impl BatchResult {
    pub fn new(succeeded: Vec<u64>, failed: Vec<BatchFailure>) -> Self {
        Self {
            resource: ResourceKind::Bug,
            action: ActionKind::Updated,
            succeeded,
            failed,
            updates: Vec::new(),
        }
    }
}

/// Result of an array (batch) `bug create --from-json`: the IDs of the bugs
/// that were created plus a per-item failure list. Reuses the partial-failure
/// model of batch `bug update`/`bug view`, but the shape differs because a
/// failed *create* has no bug ID — failures carry the **input index** instead,
/// and successes are **new** IDs the server assigned.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct BatchCreateResult {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub created: Vec<u64>,
    pub failed: Vec<CreateFailure>,
}

/// A single failure in a batch create, identified by its 0-based position in
/// the input array.
///
/// A plain **create** failure (the bug was never filed) serializes as
/// `{index, error}` plus optional typed identity. A **sub-step** failure
/// (the bug was filed but its comment POST, an attachment POST, or tagging its
/// initial comment failed) additionally carries `bug_id` (the filed bug, which
/// also appears in [`BatchCreateResult::created`]), `step`
/// (`"comment"`/`"attachment"`/`"comment_tags"`), and
/// `file` (the attachment filename, when applicable). The optional fields use
/// `skip_serializing_if` so existing create-failure consumers are unaffected.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct CreateFailure {
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bug_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub error: String,
    #[serde(flatten)]
    pub details: Option<BatchErrorDetails>,
}

impl CreateFailure {
    pub fn with_error_details(mut self, error: &crate::error::BzrError) -> Self {
        self.details = Some(BatchErrorDetails::from(error));
        self
    }

    /// A create failure: the bug was never filed.
    pub fn create(index: usize, error: impl Into<String>) -> Self {
        Self {
            index,
            bug_id: None,
            step: None,
            file: None,
            error: error.into(),
            details: None,
        }
    }

    /// A sub-step failure: the bug (`bug_id`) was filed but `step`
    /// (`"comment"`/`"attachment"`/`"comment_tags"`) failed; `file` names the
    /// attachment when applicable.
    pub fn sub_step(
        index: usize,
        bug_id: u64,
        step: impl Into<String>,
        file: Option<String>,
        error: impl Into<String>,
    ) -> Self {
        Self {
            index,
            bug_id: Some(bug_id),
            step: Some(step.into()),
            file,
            error: error.into(),
            details: None,
        }
    }
}

impl BatchCreateResult {
    #[must_use]
    pub fn new(created: Vec<u64>, failed: Vec<CreateFailure>) -> Self {
        Self {
            resource: ResourceKind::Bug,
            action: ActionKind::Created,
            created,
            failed,
        }
    }
}

/// One failed sub-step of a compound `bug create` (the comment or an
/// attachment). `file` is present only for attachment failures.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct SubStepFailure {
    pub step: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub error: String,
    #[serde(skip)]
    pub details: Option<BatchErrorDetails>,
}

impl SubStepFailure {
    pub fn with_error_details(mut self, error: &crate::error::BzrError) -> Self {
        self.details = Some(BatchErrorDetails::from(error));
        self
    }

    pub fn comment(error: impl Into<String>) -> Self {
        Self {
            step: "comment".to_string(),
            file: None,
            error: error.into(),
            details: None,
        }
    }

    pub fn attachment(file: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            step: "attachment".to_string(),
            file: Some(file.into()),
            error: error.into(),
            details: None,
        }
    }

    pub fn comment_tags(error: impl Into<String>) -> Self {
        Self {
            step: "comment_tags".to_string(),
            file: None,
            error: error.into(),
            details: None,
        }
    }
}

/// Result of a single compound `bug create` or `bug clone` that filed the bug
/// but had at least one sub-step fail. The created bug `id` is always present
/// (it is the recovery handle); `failed`
/// lists each sub-step failure. Full-success creates emit the plain
/// [`crate::output::result_types::ActionResult`] instead, so this type only appears on partial failure.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct CompoundCreateResult {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub id: u64,
    pub failed: Vec<SubStepFailure>,
}

impl CompoundCreateResult {
    #[must_use]
    pub fn new(id: u64, failed: Vec<SubStepFailure>) -> Self {
        Self {
            resource: ResourceKind::Bug,
            action: ActionKind::Created,
            id,
            failed,
        }
    }
}

/// Tagging failed after one update. The enclosing record carries its outcome.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct CompoundUpdateResult {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub id: u64,
    pub failed: Vec<SubStepFailure>,
}

impl CompoundUpdateResult {
    pub fn new(id: u64, failed: Vec<SubStepFailure>) -> Self {
        Self {
            resource: ResourceKind::Bug,
            action: ActionKind::Updated,
            id,
            failed,
        }
    }
}

/// Typed result payload for multi-ID `bzr bug view` JSON output.
///
/// Successful multi-ID output includes both arrays, even when `failed` is
/// empty. JSON places them at `.data.bugs` and `.data.failed`. NDJSON uses
/// `.bugs` and `.failed` on the output record. In strict mode, a lookup error
/// returns before the command writes this payload.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct MultiBugViewResult {
    pub bugs: Vec<Bug>,
    pub failed: Vec<BugViewFailure>,
}

/// Per-row failure entry for [`MultiBugViewResult`].
///
/// `id` is `String`, not `u64`, because the caller may have passed an
/// alias (`bzr bug view 12345 my-alias 999`); preserving the original
/// argument lets users correlate failures with the IDs they typed.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct BugViewFailure {
    pub id: String,
    pub error: String,
    #[serde(flatten)]
    pub details: Option<BatchErrorDetails>,
}

pub(crate) fn write_candidates(
    rows: &[crate::types::bug::DuplicateCandidate],
    format: OutputFormat,
    width: Option<usize>,
    out: &mut dyn Write,
) {
    use crate::output::formatting::{write_formatted, write_records_or_empty, TableSpec};

    write_formatted(rows, format, out, |items, out| {
        write_records_or_empty(
            items,
            TableSpec {
                headers: &["Candidate ID", "Status", "Resolution", "Summary"],
                empty_msg: "No candidates returned.",
            },
            |row| {
                vec![
                    row.id.to_string(),
                    row.status.clone(),
                    row.resolution.clone(),
                    row.summary.clone(),
                ]
            },
            width,
            out,
        );
    });
}

#[cfg(test)]
#[path = "bug_tests.rs"]
mod tests;

pub(crate) fn write_requests(
    rows: &[crate::types::flag::FlagRequest],
    format: OutputFormat,
    width: Option<usize>,
    out: &mut dyn Write,
) {
    use crate::output::formatting::{write_formatted, write_records_or_empty, TableSpec};

    write_formatted(rows, format, out, |items, out| {
        write_records_or_empty(
            items,
            TableSpec {
                headers: &[
                    "Changed (UTC)",
                    "Direction",
                    "Flag",
                    "Other party",
                    "Bug",
                    "Attachment",
                ],
                empty_msg: "No visible pending flag requests.",
            },
            |row| {
                vec![
                    row.modification_date.clone(),
                    row.direction.to_owned(),
                    format!("{}?", row.flag),
                    row.other_party.clone().unwrap_or_else(|| "—".into()),
                    row.bug_id.to_string(),
                    row.attachment_id
                        .map_or_else(|| "—".into(), |id| id.to_string()),
                ]
            },
            width,
            out,
        );
    });
}

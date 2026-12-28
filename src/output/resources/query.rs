use std::collections::HashMap;
use std::io::Write;

use crate::types::output::OutputFormat;
use crate::types::query::{
    Comparison, CurrentState, DepartureHistory, DepartureOutcome, QueryKind, SavedQuery,
};
use crate::validation::fields::FieldProjection;

use crate::output::formatting::{
    escape_terminal_controls, write_entries_projected, write_field, write_formatted,
    write_formatted_projected, write_list_field, write_optional_field,
};

pub(crate) fn write_comparison(result: &Comparison, format: OutputFormat, out: &mut dyn Write) {
    write_formatted(result, format, out, |result, out| {
        if result.entered.is_empty() && result.left.is_empty() && result.changed.is_empty() {
            let _ = writeln!(out, "No changes.");
        }
        for id in &result.entered {
            let _ = writeln!(out, "Entered {id}");
        }
        if let Some(details) = &result.details {
            for row in &details.departures {
                let _ = writeln!(out, "Left {}", row.id);
                write_departure(out, &row.outcome);
            }
            if details.departure_limit_reached {
                let _ = writeln!(out, "Departure lookup limit reached (20 bugs).");
            }
        } else {
            for id in &result.left {
                let _ = writeln!(out, "Left {id}");
            }
        }
        for change in &result.changed {
            let _ = writeln!(
                out,
                "Changed {}  {} -> {}",
                change.id, change.before, change.after
            );
        }
    });
}

fn write_departure(out: &mut dyn Write, outcome: &DepartureOutcome) {
    let message = match outcome {
        DepartureOutcome::Visible { current, history } => {
            write_current(out, current);
            write_history(out, history);
            return;
        }
        DepartureOutcome::Inaccessible => "Bugzilla denied access to this bug.".to_owned(),
        DepartureOutcome::NotFound => "Bug not found.".to_owned(),
        DepartureOutcome::Undetermined { error } => {
            format!("Visibility undetermined (credential check failed, {error}).")
        }
        DepartureOutcome::Failed { operation, error } => {
            format!("Lookup failed ({operation}, {error}).")
        }
        DepartureOutcome::Limited => "Skipped (departure limit).".to_owned(),
    };
    let _ = writeln!(out, "  {message}");
}

fn write_current(out: &mut dyn Write, current: &CurrentState) {
    let version = current.version.as_ref().map(|v| v.join(", "));
    for (label, value) in [
        ("Status", &current.status),
        ("Resolution", &current.resolution),
        ("Product", &current.product),
        ("Version", &version),
        ("Target milestone", &current.target_milestone),
    ] {
        let value = value.as_deref().unwrap_or("unset or unavailable");
        let _ = writeln!(out, "  {label}: {}", escape_terminal_controls(value));
    }
}

fn write_history(out: &mut dyn Write, history: &DepartureHistory) {
    let DepartureHistory::Recorded(entries) = history else {
        let _ = writeln!(out, "  History unsupported in XML-RPC mode.");
        return;
    };
    if entries.is_empty() {
        let _ = writeln!(out, "  No recorded changes since the saved timestamp.");
    }
    for entry in entries {
        let _ = writeln!(
            out,
            "  {}  {}",
            entry.when,
            escape_terminal_controls(&entry.who)
        );
        for change in &entry.changes {
            let attachment = change
                .attachment_id
                .map_or_else(String::new, |id| format!(" (attachment {id})"));
            let _ = writeln!(
                out,
                "    {}{attachment}\n      Removed: {}\n      Added: {}",
                escape_terminal_controls(&change.field_name),
                escape_terminal_controls(change.removed.as_deref().unwrap_or("unavailable")),
                escape_terminal_controls(change.added.as_deref().unwrap_or("unavailable"))
            );
        }
    }
}

fn kind_label(kind: QueryKind) -> &'static str {
    match kind {
        QueryKind::List => "list",
        QueryKind::Search => "search",
        QueryKind::Url => "url",
    }
}

fn query_saved_message(name: &str, verb: &str) -> String {
    format!("{verb} query '{name}'")
}

fn query_summary_line(name: &str, query: &SavedQuery) -> String {
    let mut parts = vec![format!("kind={}", kind_label(query.kind()))];
    if !query.product.is_empty() {
        parts.push(format!("product={}", query.product.join(",")));
    }
    if !query.status.is_empty() {
        parts.push(format!("status={}", query.status.join(",")));
    }
    if let Some(qs) = &query.quicksearch {
        parts.push(format!("search=\"{qs}\""));
    }
    if let Some(ct) = &query.creation_time {
        parts.push(format!("created>={ct}"));
    }
    if let Some(lct) = &query.last_change_time {
        parts.push(format!("changed>={lct}"));
    }
    if let Some(limit) = query.limit {
        parts.push(format!("limit={limit}"));
    }
    if !query.raw_params.is_empty() {
        parts.push(format!("{} raw params", query.raw_params.len()));
    }
    format!("{name} ({})", parts.join(", "))
}

pub fn write_query_saved<W: Write + ?Sized>(
    name: &str,
    verb: &str,
    format: OutputFormat,
    out: &mut W,
) {
    crate::output::result_types::write_saved(
        &crate::output::result_types::SavedResult::new(
            name,
            verb,
            crate::output::result_types::ResourceKind::Query,
        ),
        &query_saved_message(name, verb),
        format,
        out,
    );
}

pub fn write_query_list<W: Write + ?Sized, S: ::std::hash::BuildHasher>(
    queries: &HashMap<String, SavedQuery, S>,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_entries_projected(queries, format, projection, out, |queries, out| {
        if queries.is_empty() {
            let _ = writeln!(out, "No saved queries configured.");
            return;
        }
        let mut names: Vec<&str> = queries.keys().map(String::as_str).collect();
        names.sort_unstable();
        for name in names {
            // One line by construction; see `write_template_list`.
            let _ = writeln!(
                out,
                "{}",
                escape_terminal_controls(&query_summary_line(name, &queries[name]))
            );
        }
    });
}

pub fn write_query_detail<W: Write + ?Sized>(
    name: &str,
    query: &SavedQuery,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    #[derive(serde::Serialize)]
    struct QueryView<'a> {
        name: &'a str,
        #[serde(flatten)]
        query: &'a SavedQuery,
    }

    let view = QueryView { name, query };
    write_formatted_projected(&view, format, projection, out, |view, out| {
        write_field(out, "Name", view.name);
        write_field(out, "Kind", kind_label(view.query.kind()));
        write_optional_field(out, "Source URL", view.query.source_url.as_deref());
        write_optional_field(out, "Server", view.query.server.as_deref());
        write_list_field(out, "Product", &view.query.product);
        write_list_field(out, "Component", &view.query.component);
        write_list_field(out, "Status", &view.query.status);
        write_list_field(out, "Assignee", &view.query.assignee);
        write_list_field(out, "Creator", &view.query.creator);
        write_list_field(out, "Priority", &view.query.priority);
        write_list_field(out, "Severity", &view.query.severity);
        write_optional_field(out, "Search", view.query.quicksearch.as_deref());
        if let Some(limit) = view.query.limit {
            write_field(out, "Limit", &limit.to_string());
        }
        write_optional_field(out, "Fields", view.query.fields.as_deref());
        write_optional_field(out, "Exclude", view.query.exclude_fields.as_deref());
        write_optional_field(out, "Created since", view.query.creation_time.as_deref());
        write_optional_field(out, "Changed since", view.query.last_change_time.as_deref());
        write_list_field(out, "Whiteboard", &view.query.whiteboard);
        write_list_field(out, "Target Milestone", &view.query.target_milestone);
        write_list_field(out, "Version", &view.query.version);
        write_list_field(out, "OS", &view.query.op_sys);
        write_list_field(out, "Platform", &view.query.platform);
        write_list_field(out, "Resolution", &view.query.resolution);
        write_list_field(out, "QA Contact", &view.query.qa_contact);
        write_list_field(out, "URL", &view.query.url);
        if !view.query.raw_params.is_empty() {
            write_field(out, "Raw params", &view.query.raw_params.len().to_string());
        }
    });
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;

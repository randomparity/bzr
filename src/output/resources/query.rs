use std::collections::HashMap;
use std::io::Write;

use crate::types::output::OutputFormat;
use crate::types::query::{Comparison, QueryKind, SavedQuery};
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
        for id in &result.left {
            let _ = writeln!(out, "Left {id}");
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

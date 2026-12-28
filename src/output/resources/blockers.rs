use serde::Serialize;

use crate::output::formatting::{write_json_family, write_table_records};
use crate::output::writers::Writers;
use crate::types::OutputFormat;

#[derive(Serialize)]
pub(crate) struct Report {
    pub root: u64,
    pub complete: bool,
    pub blockers: Vec<Blocker>,
    pub issues: Vec<Issue>,
}

#[derive(Serialize)]
pub(crate) struct Blocker {
    pub id: u64,
    pub path: Vec<u64>,
    pub summary: Option<String>,
    pub status: Option<String>,
    pub has_open_blockers: Option<bool>,
}

#[derive(Serialize)]
pub(crate) struct Issue {
    pub kind: &'static str,
    pub path: Vec<u64>,
    pub detail: String,
}

fn format_path(path: &[u64]) -> String {
    path.iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(" -> ")
}

pub(crate) fn write_blockers(report: &Report, format: OutputFormat, w: &mut Writers<'_>) {
    if format.is_json_family() {
        write_json_family(report, format, w.out);
        return;
    }
    let state = if report.complete {
        "complete"
    } else {
        "incomplete"
    };
    let _ = writeln!(w.out, "Open blockers of #{} ({state})", report.root);
    if report.complete && report.blockers.is_empty() {
        let _ = writeln!(w.out, "No open blockers.");
    }
    if !report.blockers.is_empty() {
        write_table_records(
            &["PATH", "STATUS", "OPEN CHILDREN", "SUMMARY"],
            report.blockers.iter().map(|bug| {
                let children = match bug.has_open_blockers {
                    Some(true) => "yes",
                    Some(false) => "no",
                    None => "unknown",
                };
                vec![
                    format_path(&bug.path),
                    bug.status.clone().unwrap_or_default(),
                    children.to_owned(),
                    bug.summary.clone().unwrap_or_default(),
                ]
            }),
            w.table_width(),
            w.out,
        );
    }
    if !report.issues.is_empty() {
        write_table_records(
            &["PATH", "ISSUE", "DETAIL"],
            report.issues.iter().map(|issue| {
                vec![
                    format_path(&issue.path),
                    issue.kind.to_owned(),
                    issue.detail.clone(),
                ]
            }),
            w.table_width(),
            w.out,
        );
    }
}

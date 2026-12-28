use serde::Serialize;
use std::collections::BTreeMap;

use crate::output::{
    escape_terminal_controls, resources::bug::BatchFailure, result_types::write_result,
    writers::Writers,
};
use crate::types::OutputFormat;

#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    Unattempted,
    Noop,
    Refused,
    Preview,
    Confirmed,
    Unknown,
    Failed,
}

impl Status {
    fn label(&self) -> &'static str {
        match self {
            Self::Unattempted => "not attempted",
            Self::Noop => "no reversible fields",
            Self::Refused => "preflight refused",
            Self::Preview => "would restore",
            Self::Confirmed => "update confirmed",
            Self::Unknown => "write outcome unknown, inspect history before any further action",
            Self::Failed => "update failed",
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Row {
    pub id: u64,
    pub status: Status,
    pub fields: Vec<String>,
    pub skipped: BTreeMap<String, &'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<BatchFailure>,
}

#[derive(Serialize)]
struct Report<'a> {
    dry_run: bool,
    notice: &'static str,
    rows: &'a [Row],
}

pub(crate) fn write(rows: &[Row], dry_run: bool, format: OutputFormat, w: &mut Writers<'_>) {
    let notice =
        "History and comments remain. Sent mail cannot be recalled. Updates may send new mail.";
    let report = Report {
        dry_run,
        notice,
        rows,
    };
    if format != OutputFormat::Table {
        return write_result(&report, "", format, w.out);
    }
    if dry_run {
        let _ = writeln!(w.out, "Dry run with online preflight. No writes.");
    }
    for row in rows {
        let _ = writeln!(
            w.out,
            "#{} {} {}",
            row.id,
            row.status.label(),
            row.fields.join(", ")
        );
        for (name, reason) in &row.skipped {
            let _ = writeln!(
                w.out,
                "  Skip {} ({reason})",
                escape_terminal_controls(name)
            );
        }
        if let Some(error) = &row.failure {
            let _ = writeln!(
                w.err,
                "#{} {}",
                row.id,
                escape_terminal_controls(&error.error)
            );
        }
    }
    let _ = writeln!(w.out, "{notice}");
}

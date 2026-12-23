//! Structured opt-in progress and automatic NDJSON result notices on stderr.
//! Events are discriminated by `event`; ordinary progress is silent without
//! its selected mode, while truncated NDJSON results emit their notice automatically.

use std::io::Write;

use serde::Serialize;

use crate::output::pagination::ResultMetadata;
use crate::types::ProgressFormat;

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum ProgressEvent<'a> {
    Truncated {
        #[serde(flatten)]
        metadata: &'a ResultMetadata,
    },
    Page {
        n: u32,
        fetched: usize,
    },
    Batch {
        n: usize,
        total: usize,
        ok: usize,
        failed: usize,
    },
    Done {
        fetched: usize,
    },
    Error {
        error_type: &'a str,
        exit_code: i32,
    },
}

fn emit(format: Option<ProgressFormat>, err: &mut dyn Write, event: &ProgressEvent<'_>) {
    // Only `ndjson` exists; the `Some` check is the enable gate. When another
    // format is added, branch on the variant here.
    if format.is_none() {
        return;
    }
    if let Ok(line) = serde_json::to_string(event) {
        let _ = writeln!(err, "{line}");
    }
}

pub(crate) fn page_event(
    format: Option<ProgressFormat>,
    err: &mut dyn Write,
    n: u32,
    fetched: usize,
) {
    emit(format, err, &ProgressEvent::Page { n, fetched });
}

/// Cumulative counters for a `batch` progress event: the 1-based index of the
/// item just attempted, the batch size, and the running ok/failed tallies.
pub(crate) struct BatchProgress {
    pub n: usize,
    pub total: usize,
    pub ok: usize,
    pub failed: usize,
}

pub(crate) fn batch_event(format: Option<ProgressFormat>, err: &mut dyn Write, p: &BatchProgress) {
    emit(
        format,
        err,
        &ProgressEvent::Batch {
            n: p.n,
            total: p.total,
            ok: p.ok,
            failed: p.failed,
        },
    );
}

pub(crate) fn done_event(format: Option<ProgressFormat>, err: &mut dyn Write, fetched: usize) {
    emit(format, err, &ProgressEvent::Done { fetched });
}

pub fn error_event(
    format: Option<ProgressFormat>,
    err: &mut dyn Write,
    error_type: &str,
    exit_code: i32,
) {
    emit(
        format,
        err,
        &ProgressEvent::Error {
            error_type,
            exit_code,
        },
    );
}

/// Automatic result notice; unlike opt-in progress this describes omitted rows.
pub(crate) fn truncated_event(metadata: &ResultMetadata, err: &mut dyn Write) {
    emit(
        Some(ProgressFormat::Ndjson),
        err,
        &ProgressEvent::Truncated { metadata },
    );
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;

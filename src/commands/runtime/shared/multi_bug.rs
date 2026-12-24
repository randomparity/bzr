//! Per-bug rules shared by read commands that take several bug IDs (ADR 0049).

use std::io::Write;

use crate::error::{BzrError, Result};
use crate::output::escape_terminal_controls;
use crate::output::resources::comment::write_comment_bug_header;
use crate::output::writers::Writers;
use crate::types::output::OutputFormat;
use crate::validation::fields::FieldProjection;

/// Reject `--permissive` for a single ID, where there is nothing to continue to.
// No cap on the ID count: `bug view` loops its list unbounded, and capping here
// would make sibling read verbs disagree on maximum arity.
pub(crate) fn validate_permissive(bug_ids: &[u64], permissive: bool) -> Result<()> {
    if permissive && bug_ids.len() == 1 {
        return Err(BzrError::input_field(
            "--permissive only meaningful with multiple bug ids".into(),
            "permissive",
            None,
        ));
    }
    Ok(())
}

/// Tracks the bugs a sequential multi-ID read skipped under `--permissive`.
pub(crate) struct PermissiveReads {
    permissive: bool,
    skipped: usize,
}

impl PermissiveReads {
    pub(crate) fn new(permissive: bool) -> Self {
        Self {
            permissive,
            skipped: 0,
        }
    }

    /// Unwrap one bug's read. `Ok(None)` means the bug was skipped and reported
    /// on `err`; an error that is not specific to the bug is always returned.
    pub(crate) fn accept<T>(
        &mut self,
        bug_id: u64,
        read: Result<T>,
        err: &mut dyn Write,
    ) -> Result<Option<T>> {
        match read {
            Ok(value) => Ok(Some(value)),
            Err(e) if self.permissive && e.is_permissive_bug_view_error() => {
                self.skipped += 1;
                let _ = writeln!(
                    err,
                    "bug {bug_id}: {}",
                    escape_terminal_controls(&e.to_string())
                );
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Report the skipped count after the loop.
    pub(crate) fn report(&self, total: usize, err: &mut dyn Write) {
        if self.skipped > 0 {
            // One line a wrapper can grep, so "every bug failed" is distinguishable
            // from "nothing to show" -- the payload cannot carry that, and under
            // ndjson an all-failed run writes nothing to stdout at all.
            let _ = writeln!(err, "{} of {total} bugs could not be read", self.skipped);
        }
    }
}

/// Keep `bug_id` through a multi-ID projection.
///
/// The flat array is attributable only through each record's `bug_id`, and the
/// projection would otherwise strip it -- `--fields id,creator` is the documented
/// token-saving form. Retain it, and say so once.
pub(crate) fn retain_bug_id(
    projection: &mut FieldProjection,
    bug_ids: &[u64],
    noun: &str,
    err: &mut dyn Write,
) {
    if bug_ids.len() > 1 && projection.would_drop("bug_id") {
        projection.retain_key("bug_id");
        let _ = writeln!(
            err,
            "keeping bug_id; it is what attributes each {noun} to its bug"
        );
    }
}

/// Read each bug's records in argument order and write them.
///
/// Table output is written per bug so each group carries a header; JSON and
/// NDJSON accumulate so the payload stays one valid array and an abort leaves
/// stdout empty. `write` must handle an empty slice.
pub(crate) async fn list_per_bug<T>(
    (bug_ids, permissive): (&[u64], bool),
    format: OutputFormat,
    w: &mut Writers<'_>,
    fetch: impl AsyncFn(u64) -> Result<Vec<T>>,
    write: impl Fn(&[T], &mut dyn Write),
) -> Result<()> {
    let table = matches!(format, OutputFormat::Table);
    let mut collected: Vec<T> = Vec::new();
    let mut wrote_any = false;
    let mut reads = PermissiveReads::new(permissive);
    for &bug_id in bug_ids {
        let read = fetch(bug_id).await;
        let Some(records) = reads.accept(bug_id, read, w.err)? else {
            continue;
        };
        if !table {
            collected.extend(records);
            continue;
        }
        if bug_ids.len() > 1 {
            // Keyed on what has been written, not the loop index, so a bug
            // skipped at index 0 leaves no stray leading blank line.
            if wrote_any {
                let _ = writeln!(w.out);
            }
            write_comment_bug_header(bug_id, w.out);
        }
        write(&records, w.out);
        wrote_any = true;
    }
    // A table with nothing written means every bug was skipped: one empty-slice
    // call keeps the "No ..." line a single ID has always had.
    if !table || !wrote_any {
        write(&collected, w.out);
    }
    reads.report(bug_ids.len(), w.err);
    Ok(())
}

#[cfg(test)]
#[path = "multi_bug_tests.rs"]
mod tests;

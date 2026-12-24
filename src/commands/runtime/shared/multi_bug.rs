//! Per-bug failure rules shared by read commands that take several bug IDs
//! (ADR 0049).

use std::io::Write;

use crate::error::{BzrError, Result};
use crate::output::escape_terminal_controls;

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

#[cfg(test)]
#[path = "multi_bug_tests.rs"]
mod tests;

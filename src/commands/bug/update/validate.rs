//! Target and field-combination validation for `bug update`.

use std::collections::HashSet;

use crate::cli::UpdateArgs;
use crate::commands::runtime::shared::body_file_uses_stdin;
use crate::error::{BzrError, Result};

use super::BugUpdateDraft;

/// Reject invalid field combinations before building the API payload.
pub(super) fn validate_draft(draft: &BugUpdateDraft, ids: &[u64]) -> Result<()> {
    if draft.dupe_of.is_some() && (draft.status.is_some() || draft.resolution.is_some()) {
        return Err(BzrError::input(
            "--dupe-of cannot be combined with --status or --resolution".into(),
        ));
    }
    if draft.alias.is_some() && ids.len() > 1 {
        return Err(BzrError::input_field(
            "--alias can only be used when updating one bug".into(),
            "--alias",
            None,
        ));
    }
    Ok(())
}

pub(in crate::commands::bug) fn validate_unique_ids(
    ids: impl IntoIterator<Item = u64>,
) -> Result<()> {
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(BzrError::input_field(
                format!("bug #{id} is listed more than once. List each bug once."),
                "ids",
                Some(id.to_string()),
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_args(args: &UpdateArgs) -> Result<()> {
    let dash = |value: Option<&str>| value == Some("-");
    crate::commands::runtime::input::extra_fields::reject_stdin_conflict(
        args.field_json.as_deref(),
        &[
            ("--from-json -", dash(args.from_json.as_deref())),
            ("--comment -", dash(args.comment.as_deref())),
            (
                "--comment-file -",
                body_file_uses_stdin(args.comment_file.as_deref()),
            ),
        ],
    )?;
    validate_draft(&BugUpdateDraft::from_cli(args), &args.ids)?;
    validate_unique_ids(args.ids.iter().copied())
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;

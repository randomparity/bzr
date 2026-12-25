use std::io::Write;

use colored::Colorize;
use serde::Serialize;

use crate::output::formatting::{
    disable_color_for_tests, escape_terminal_controls, render_flags_inline, write_field,
    write_formatted_projected, write_optional_field,
};
use crate::output::resources::batch_error::BatchErrorDetails;
use crate::output::result_types::{ActionKind, ResourceKind};
use crate::types::attachment::Attachment;
use crate::types::output::OutputFormat;
use crate::validation::fields::FieldProjection;

/// Write the colored `Attachment #<id> - <summary> [FLAGS]` header line.
fn write_attachment_header<W: Write + ?Sized>(a: &Attachment, out: &mut W) {
    let patch = if a.is_patch.unwrap_or(false) {
        " [PATCH]"
    } else {
        ""
    };
    let obsolete = if a.is_obsolete.unwrap_or(false) {
        " [OBSOLETE]"
    } else {
        ""
    };
    let private = if a.is_private.unwrap_or(false) {
        " [PRIVATE]"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "{} #{} - {}{}{}{}",
        "Attachment".bold(),
        a.id,
        escape_terminal_controls(a.summary.as_deref().unwrap_or("unknown")).bold(),
        patch.cyan(),
        obsolete.red(),
        private.red(),
    );
}

/// Write the `File: <name> (<type>, <n> bytes)` field.
fn write_attachment_file<W: Write + ?Sized>(a: &Attachment, out: &mut W) {
    let size = a
        .size
        .map_or_else(|| "unknown".to_string(), |value| value.to_string());
    write_field(
        out,
        "File",
        &format!(
            "{} ({}, {size} bytes)",
            a.file_name.as_deref().unwrap_or("unknown"),
            a.content_type.as_deref().unwrap_or("unknown"),
        ),
    );
}

pub fn write_attachments<W: Write + ?Sized>(
    attachments: &[Attachment],
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_formatted_projected(attachments, format, projection, out, |attachments, out| {
        if attachments.is_empty() {
            let _ = writeln!(out, "No attachments.");
            return;
        }
        for a in attachments {
            write_attachment_header(a, out);
            write_attachment_file(a, out);
            write_optional_field(out, "Creator", a.creator.as_deref());
            write_optional_field(out, "Created", a.creation_time.as_deref());
            let _ = writeln!(out);
        }
    });
}

/// Render a single attachment's metadata (no bytes). Table output is a
/// detail block; JSON is the `Attachment` object with `data` omitted.
pub fn write_attachment<W: Write + ?Sized>(
    a: &Attachment,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_formatted_projected(a, format, projection, out, |a, out| {
        write_attachment_header(a, out);
        let bug = a
            .bug_id
            .map_or_else(|| "-".to_string(), |value| value.to_string());
        write_field(out, "Bug", &bug);
        write_attachment_file(a, out);
        write_optional_field(out, "Creator", a.creator.as_deref());
        write_optional_field(out, "Created", a.creation_time.as_deref());
        write_optional_field(out, "Modified", a.last_change_time.as_deref());
        if !a.flags.is_empty() {
            write_field(out, "Flags", &render_flags_inline(&a.flags));
        }
    });
}

/// Top-level payload for `bzr attachment download` in bulk mode.
///
/// A single-ID download to a file uses [`DownloadResult`].
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct AttachmentBatchResult {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub out_dir: String,
    pub bug_results: Vec<BugDownloadResult>,
    pub attachment_results: Vec<AttachmentDownloadResult>,
    pub summary: BatchSummary,
}

/// Result of `--bug <ID>` for a single bug. Carries every file the
/// bulk path successfully wrote to disk for this bug. If any
/// attachment failed, `error` holds the first error message
/// encountered; subsequent failures within the same bug are not
/// retained — the renderer surfaces only one error per bug.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct BugDownloadResult {
    pub bug_id: u64,
    pub status: TargetStatus,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<DownloadedFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Result of a positional attachment-ID argument in bulk mode. The
/// `bug_id` field is populated from the API response when reachable,
/// even on per-attachment failure (so the user can correlate the
/// failure to the bug it belongs to).
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct AttachmentDownloadResult {
    pub attachment_id: u64,
    pub status: TargetStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bug_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One on-disk artifact produced by the bulk path.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct DownloadedFile {
    pub attachment_id: u64,
    pub path: String,
    pub bytes: usize,
}

/// Aggregate counters for the batch run.
///
/// `succeeded` counts attachments successfully written to disk
/// (across both `--bug` and positional-ID targets). `failed` counts
/// failed *targets* — each `--bug <ID>` whose result is `Error` plus
/// each positional attachment-ID whose result is `Error`. A bug whose
/// listing succeeds but where some internal writes fail contributes
/// each successful write to `succeeded` and one to `failed` for the
/// bug itself.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct BatchSummary {
    pub succeeded: usize,
    pub failed: usize,
    pub total_bytes: usize,
}

impl BatchSummary {
    /// Compute the summary post-hoc from the populated result lists.
    pub fn from_results(
        bug_results: &[BugDownloadResult],
        attachment_results: &[AttachmentDownloadResult],
    ) -> Self {
        let succeeded = bug_results.iter().map(|b| b.files.len()).sum::<usize>()
            + attachment_results
                .iter()
                .filter(|a| a.status == TargetStatus::Ok)
                .count();
        let failed = bug_results
            .iter()
            .filter(|b| b.status == TargetStatus::Error)
            .count()
            + attachment_results
                .iter()
                .filter(|a| a.status == TargetStatus::Error)
                .count();
        let total_bytes = bug_results
            .iter()
            .flat_map(|b| &b.files)
            .map(|f| f.bytes)
            .sum::<usize>()
            + attachment_results
                .iter()
                .filter_map(|a| a.bytes)
                .sum::<usize>();
        Self {
            succeeded,
            failed,
            total_bytes,
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[non_exhaustive]
#[serde(rename_all = "lowercase")]
pub enum TargetStatus {
    Ok,
    Error,
}

/// Render an [`AttachmentBatchResult`] in the requested format.
///
/// Successful entries print to `out`; bug-level failures and
/// per-attachment failures print to `err` (one line each), so
/// `2>/dev/null` quiets warnings without losing the success listing.
/// JSON mode emits a single object on `out` — no `err` writes.
pub fn write_attachment_batch<O, E>(
    result: &AttachmentBatchResult,
    format: OutputFormat,
    out: &mut O,
    err: &mut E,
) where
    O: Write + ?Sized,
    E: Write + ?Sized,
{
    match format {
        OutputFormat::Json | OutputFormat::Ndjson => {
            crate::output::formatting::write_json_family(result, format, out);
        }
        OutputFormat::Table => write_attachment_batch_table(result, out, err),
    }
}

/// Render the table-mode body of an [`AttachmentBatchResult`] to the given
/// writers. Successes go to `out`, target-level failures go to `err`.
/// Extracted from `write_attachment_batch` so tests can inject buffers
/// for both streams; production calls receive `Writers::out` and `Writers::err`.
pub(super) fn write_attachment_batch_table<O: Write + ?Sized, E: Write + ?Sized>(
    r: &AttachmentBatchResult,
    out: &mut O,
    err: &mut E,
) {
    disable_color_for_tests();
    for bug in &r.bug_results {
        match bug.status {
            TargetStatus::Ok => {
                let _ = writeln!(
                    out,
                    "{} {}: {} files saved",
                    "Bug".bold(),
                    format!("#{}", bug.bug_id).bold(),
                    bug.files.len(),
                );
                for file in &bug.files {
                    let _ = writeln!(
                        out,
                        "  → {} ({} bytes)",
                        escape_terminal_controls(&file.path),
                        file.bytes
                    );
                }
            }
            TargetStatus::Error => {
                let _ = writeln!(
                    err,
                    "Bug #{}: {}",
                    bug.bug_id,
                    escape_terminal_controls(bug.error.as_deref().unwrap_or("error")),
                );
                for file in &bug.files {
                    let _ = writeln!(
                        out,
                        "  → {} ({} bytes) [partial]",
                        escape_terminal_controls(&file.path),
                        file.bytes
                    );
                }
            }
        }
    }
    for att in &r.attachment_results {
        match att.status {
            TargetStatus::Ok => {
                let _ = writeln!(
                    out,
                    "{} #{}: {} ({} bytes)",
                    "Attachment".bold(),
                    att.attachment_id,
                    escape_terminal_controls(att.path.as_deref().unwrap_or("?")),
                    att.bytes.unwrap_or(0),
                );
            }
            TargetStatus::Error => {
                let _ = writeln!(
                    err,
                    "Attachment #{}: {}",
                    att.attachment_id,
                    escape_terminal_controls(att.error.as_deref().unwrap_or("error")),
                );
            }
        }
    }
    let _ = writeln!(
        out,
        "{} {} succeeded, {} failed, {} total bytes",
        "Summary:".bold(),
        r.summary.succeeded,
        r.summary.failed,
        r.summary.total_bytes,
    );
}

/// Typed result payload for attachment download operations.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct DownloadResult {
    pub id: u64,
    pub file: String,
    pub size: usize,
    pub resource: ResourceKind,
    pub action: ActionKind,
}

impl DownloadResult {
    pub fn new(id: u64, file: impl Into<String>, size: usize) -> Self {
        Self {
            id,
            file: file.into(),
            size,
            resource: ResourceKind::Attachment,
            action: ActionKind::Downloaded,
        }
    }
}

/// Typed result payload for attachment upload operations.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct UploadResult {
    pub id: u64,
    pub bug_id: u64,
    pub size: usize,
    pub resource: ResourceKind,
    pub action: ActionKind,
}

impl UploadResult {
    pub fn new(id: u64, bug_id: u64, size: usize) -> Self {
        Self {
            id,
            bug_id,
            size,
            resource: ResourceKind::Attachment,
            action: ActionKind::Created,
        }
    }
}

/// One bug that received the uploaded file, paired with the attachment
/// the server created on it.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct UploadTarget {
    pub bug_id: u64,
    pub attachment_id: u64,
}

/// One bug that did not fully receive the upload. `step` is
/// `Some("comment_private")` when the attachment itself was created — the
/// bug then also appears in [`BatchUploadResult::uploaded`] — and only the
/// follow-up `--comment-private` flip failed. A caller must not retry a
/// `comment_private`-stepped failure with the same `--comment` text:
/// `Bug.add_attachment` posts a new comment on every call. `step` is
/// `Some("not_attempted")` when this bug was never tried because an earlier
/// `comment_private` failure stopped the fan-out (see
/// [`UploadFailure::not_attempted`]). `step` is absent when the upload
/// attempt itself failed for this bug — which is not proof the attachment
/// was not created; a timeout after the POST was accepted, or a 2xx body
/// with no id, both surface as a bare failure, so list the bug's
/// attachments before retrying.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct UploadFailure {
    pub bug_id: u64,
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(flatten)]
    pub details: Option<BatchErrorDetails>,
}

impl UploadFailure {
    pub fn with_error_details(mut self, error: &crate::error::BzrError) -> Self {
        self.details = Some(BatchErrorDetails::from(error));
        self
    }

    pub fn new(bug_id: u64, error: impl Into<String>) -> Self {
        Self {
            bug_id,
            error: error.into(),
            details: None,
            step: None,
        }
    }

    pub fn comment_private(bug_id: u64, error: impl Into<String>) -> Self {
        Self {
            bug_id,
            error: error.into(),
            details: None,
            step: Some("comment_private".into()),
        }
    }

    /// A bug the fan-out never reached because `blocking_bug_id`'s
    /// `--comment-private` flip failed first. Continuing past that failure
    /// would post the same private comment text publicly on every remaining
    /// bug, so `upload_batch` stops instead of repeating it.
    pub fn not_attempted(bug_id: u64, blocking_bug_id: u64) -> Self {
        Self {
            bug_id,
            error: format!(
                "not attempted: upload stopped because the comment-privacy flip failed for \
                 bug #{blocking_bug_id}, to avoid posting the same private comment publicly \
                 on additional bugs"
            ),
            step: Some("not_attempted".into()),
            details: None,
        }
    }
}

/// Result of one `attachment upload` fanned out over two or more bugs.
/// A single-bug upload emits [`UploadResult`] instead, so this body
/// appears only for a multi-bug invocation.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct BatchUploadResult {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub size: usize,
    pub uploaded: Vec<UploadTarget>,
    pub failed: Vec<UploadFailure>,
}

impl BatchUploadResult {
    #[must_use]
    pub fn new(size: usize, uploaded: Vec<UploadTarget>, failed: Vec<UploadFailure>) -> Self {
        Self {
            resource: ResourceKind::Attachment,
            action: ActionKind::Created,
            size,
            uploaded,
            failed,
        }
    }
}

#[cfg(test)]
#[path = "attachment_tests.rs"]
mod tests;

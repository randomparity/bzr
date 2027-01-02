use std::path::Path;

use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::ensure_batch_complete;
use crate::error::{io_with_context, Result};
use crate::output::escape_terminal_controls;
use crate::output::resources::attachment::DownloadResult;
use crate::output::resources::attachment::{
    write_attachment_batch, AttachmentBatchResult, AttachmentDownloadResult, BatchSummary,
    BugDownloadResult, DownloadedFile, TargetStatus,
};
use crate::output::result_types::write_result;
use crate::output::writers::Writers;
use crate::types::attachment::Attachment;
use crate::types::output::OutputFormat;

pub(super) struct DownloadArgs<'a> {
    pub(super) ids: &'a [u64],
    pub(super) bug_ids: &'a [u64],
    pub(super) out: Option<&'a str>,
    pub(super) out_dir: &'a str,
    pub(super) ignore_obsolete: bool,
}

pub(super) async fn handle(
    args: DownloadArgs<'_>,
    ctx: &CommandContext,
    format: OutputFormat,
    w: &mut Writers<'_>,
) -> Result<()> {
    if args.bug_ids.is_empty() && args.ids.len() == 1 {
        let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
        download_single(&client, args.ids[0], args.out, format, w).await
    } else {
        ensure_batch_out_dir(args.out_dir)?;
        let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
        let targets = BatchTargets {
            ids: args.ids,
            bug_ids: args.bug_ids,
            out_dir: args.out_dir,
            ignore_obsolete: args.ignore_obsolete,
        };
        download_batch(&client, targets, format, w).await
    }
}

fn ensure_batch_out_dir(out_dir: &str) -> Result<()> {
    std::fs::create_dir_all(out_dir).map_err(|e| {
        io_with_context(
            format!(
                "failed to create attachment download directory '{}'",
                Path::new(out_dir).display()
            ),
            &e,
        )
    })
}

/// Reduce a server-supplied attachment file name to its final path
/// component, rejecting names that carry no usable basename (`""`,
/// `"."`, `".."`, `"foo/.."`). Bugzilla returns `file_name` verbatim from
/// whoever uploaded the attachment, so it must never be trusted as a
/// write path — `../../etc/foo` or `/etc/foo` would otherwise escape the
/// target directory.
pub(super) fn safe_basename(name: &str) -> Result<String> {
    match Path::new(name).file_name().and_then(|n| n.to_str()) {
        Some(base) if base != "." && base != ".." && !base.is_empty() => Ok(base.to_string()),
        _ => Err(crate::error::BzrError::input(format!(
            "attachment file name {name:?} has no usable file component",
        ))),
    }
}

/// Resolve the destination for a single-attachment download. An explicit
/// `--out` is the user's own choice and is honored verbatim; otherwise the
/// untrusted server file name is reduced to a safe basename in the current
/// directory.
pub(super) fn single_download_dest(
    out: Option<&str>,
    server_filename: &str,
) -> Result<std::path::PathBuf> {
    match out {
        Some(path) => Ok(std::path::PathBuf::from(path)),
        None => Ok(std::path::PathBuf::from(safe_basename(server_filename)?)),
    }
}

/// Single-attachment download: copies validated bytes to stdout when
/// `--out -` is supplied, otherwise to `out` or the attachment's stored
/// `file_name` in the current directory. Paired with `download_batch`
/// for bulk shapes; both paths are first-class.
async fn download_single(
    client: &BugzillaClient,
    id: u64,
    out: Option<&str>,
    format: OutputFormat,
    w: &mut Writers<'_>,
) -> Result<()> {
    let (filename, mut data) = client.download_attachment(id).await?;
    let bytes = usize::try_from(data.limit()).map_err(|_| {
        crate::error::BzrError::DataIntegrity(
            "attachment byte count exceeds platform capacity".into(),
        )
    })?;
    if out == Some("-") {
        std::io::copy(&mut data, w.out).map_err(|e| {
            io_with_context(format!("failed to write attachment #{id} to stdout"), &e)
        })?;
        return Ok(());
    }
    let dest = single_download_dest(out, &filename)?;
    copy_download(&mut data, &dest).map_err(|e| {
        io_with_context(
            format!("failed to write attachment #{id} to '{}'", dest.display()),
            &e,
        )
    })?;
    let dest = dest.to_string_lossy().into_owned();
    // Without `--out` the destination is the server's own `file_name` reduced to a
    // basename; `safe_basename` rejects traversal but not control characters, so the
    // name is server-controlled text in a `write_result` table line and is escaped for
    // display only (ADR 0070). `DownloadResult` keeps the real path: it is the
    // published `--json` schema and names the file that was actually written.
    write_result(
        &DownloadResult::new(id, dest.as_str(), bytes),
        &format!(
            "Downloaded attachment #{id} to {} ({} bytes)",
            escape_terminal_controls(&dest),
            bytes,
        ),
        format,
        w.out,
    );
    Ok(())
}

/// Download one attachment's bytes and write them to
/// `<out_dir>/<bug_id>/<att_id>.<file_name>`. Surfaces any failure
/// back to the caller as `BzrError`; the caller decides whether to
/// abort or record-and-continue.
pub(super) async fn write_one_attachment(
    client: &BugzillaClient,
    att: &Attachment,
    out_dir: &str,
) -> Result<DownloadedFile> {
    let bug_id = download_bug_id(att)?;
    let file_name = att.file_name.as_deref().ok_or_else(|| {
        crate::error::BzrError::DataIntegrity(format!(
            "attachment #{} has no file_name; cannot choose download file name",
            att.id,
        ))
    })?;
    let (_, mut data) = client.download_attachment(att.id).await?;
    let bytes = usize::try_from(data.limit()).map_err(|_| {
        crate::error::BzrError::DataIntegrity(
            "attachment byte count exceeds platform capacity".into(),
        )
    })?;

    let bug_subdir = Path::new(out_dir).join(bug_id.to_string());
    std::fs::create_dir_all(&bug_subdir).map_err(|e| {
        io_with_context(
            format!(
                "failed to create attachment download directory '{}'",
                bug_subdir.display()
            ),
            &e,
        )
    })?;
    let dest = bug_subdir.join(format!("{}.{}", att.id, safe_basename(file_name)?));
    let dest_str = dest.to_string_lossy().into_owned();
    copy_download(&mut data, &dest).map_err(|e| {
        io_with_context(
            format!(
                "failed to write attachment #{} to '{}'",
                att.id,
                dest.display()
            ),
            &e,
        )
    })?;

    tracing::info!(
        att_id = att.id,
        bug_id,
        path = %dest_str,
        bytes = bytes,
        "downloaded attachment",
    );

    Ok(DownloadedFile {
        attachment_id: att.id,
        path: dest_str,
        bytes,
    })
}

/// Targets for the multi-source `Download` batch path. `ids` are
/// individual attachment IDs; `bug_ids` resolve to every attachment on
/// the named bugs. Both lists may be non-empty (the two streams merge
/// into one `AttachmentBatchResult`). `out_dir` is the shared
/// destination directory.
#[derive(Clone, Copy)]
struct BatchTargets<'a> {
    ids: &'a [u64],
    bug_ids: &'a [u64],
    out_dir: &'a str,
    ignore_obsolete: bool,
}

/// Bulk attachment download: walks every `--bug <ID>` then every
/// positional attachment ID, recording successes and per-target
/// failures. On any failure, returns `BatchPartialFailure` (exit 11).
///
/// Pre-flight: creates `out_dir` itself once. If that fails (e.g. an
/// unwritable parent), returns `Io` (exit 6) without entering the
/// loop — better than burying the same error in N per-attachment rows.
async fn download_batch(
    client: &BugzillaClient,
    targets: BatchTargets<'_>,
    format: OutputFormat,
    w: &mut Writers<'_>,
) -> Result<()> {
    let mut bug_results: Vec<BugDownloadResult> = Vec::new();
    let mut attachment_results: Vec<AttachmentDownloadResult> = Vec::new();

    for &bug_id in targets.bug_ids {
        bug_results.push(
            download_bug_target(client, bug_id, targets.out_dir, targets.ignore_obsolete).await,
        );
    }

    for &att_id in targets.ids {
        attachment_results.push(download_attachment_target(client, att_id, targets.out_dir).await);
    }

    let summary = BatchSummary::from_results(&bug_results, &attachment_results);
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: targets.out_dir.to_string(),
        bug_results,
        attachment_results,
        summary,
    };

    write_attachment_batch(&result, format, w.out, w.err);
    ensure_batch_complete(result.summary.succeeded, result.summary.failed)
}

fn download_bug_id(att: &Attachment) -> Result<u64> {
    att.bug_id.ok_or_else(|| {
        crate::error::BzrError::DataIntegrity(format!(
            "attachment #{} has no bug_id; cannot choose download directory",
            att.id,
        ))
    })
}

async fn attachments_for_download(client: &BugzillaClient, bug_id: u64) -> Result<Vec<Attachment>> {
    let attachments = client.list_attachments(bug_id).await?;
    for att in &attachments {
        download_bug_id(att)?;
    }
    Ok(attachments)
}

/// Download every attachment for one `--bug <ID>` target. Returns a
/// `BugDownloadResult` describing the per-bug outcome — even on a
/// listing-API failure (in which case `files` is empty and `error` is
/// populated).
async fn download_bug_target(
    client: &BugzillaClient,
    bug_id: u64,
    out_dir: &str,
    ignore_obsolete: bool,
) -> BugDownloadResult {
    let atts = match attachments_for_download(client, bug_id).await {
        Ok(atts) => atts,
        Err(e) => {
            return BugDownloadResult {
                bug_id,
                status: TargetStatus::Error,
                files: vec![],
                error: Some(e.to_string()),
            };
        }
    };

    let mut files = Vec::new();
    let mut first_error: Option<String> = None;
    for att in atts
        .iter()
        .filter(|att| !skip_obsolete(att, ignore_obsolete))
    {
        match write_one_attachment(client, att, out_dir).await {
            Ok(file) => {
                files.push(file);
            }
            Err(e) => {
                if first_error.is_none() {
                    first_error = Some(e.to_string());
                }
            }
        }
    }
    let status = if first_error.is_some() {
        TargetStatus::Error
    } else {
        TargetStatus::Ok
    };
    BugDownloadResult {
        bug_id,
        status,
        files,
        error: first_error,
    }
}

/// True when `--ignore-obsolete` is set and the server marked this
/// attachment obsolete. An absent `is_obsolete` is treated as
/// not-obsolete, matching how the attachment table renders it.
fn skip_obsolete(att: &Attachment, ignore_obsolete: bool) -> bool {
    let skipped = ignore_obsolete && att.is_obsolete.unwrap_or(false);
    if skipped {
        tracing::debug!(att_id = att.id, "skipping obsolete attachment");
    }
    skipped
}

/// Download one positional attachment-ID target. The returned record
/// retains `bug_id` whenever the metadata fetch succeeds, so users can
/// correlate post-fetch (e.g. write) failures back to a bug.
async fn download_attachment_target(
    client: &BugzillaClient,
    att_id: u64,
    out_dir: &str,
) -> AttachmentDownloadResult {
    let att = match client.get_attachment_metadata(att_id).await {
        Ok(att) => att,
        Err(e) => {
            return AttachmentDownloadResult {
                attachment_id: att_id,
                status: TargetStatus::Error,
                bug_id: None,
                path: None,
                bytes: None,
                error: Some(e.to_string()),
            };
        }
    };
    let bug_id = att.bug_id;
    match write_one_attachment(client, &att, out_dir).await {
        Ok(file) => AttachmentDownloadResult {
            attachment_id: att_id,
            status: TargetStatus::Ok,
            bug_id,
            path: Some(file.path),
            bytes: Some(file.bytes),
            error: None,
        },
        Err(e) => AttachmentDownloadResult {
            attachment_id: att_id,
            status: TargetStatus::Error,
            bug_id,
            path: None,
            bytes: None,
            error: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;

fn copy_download(data: &mut impl std::io::Read, dest: &Path) -> std::io::Result<u64> {
    let mut file = std::fs::File::create(dest)?;
    std::io::copy(data, &mut file)
}

//! Execution of `bug update`: single and batch writes, the
//! `--expect-unchanged-since` optimistic-concurrency guard, batch confirmation,
//! and the `apply_checked` orchestration entry points shared with the
//! convenience verbs and `--from-json`.

use crate::client::BugzillaClient;
use crate::commands::runtime::interaction::confirm::confirm_batch;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::ensure_batch_complete;
use crate::error::{BzrError, Result};
use crate::output::escape_terminal_controls;
use crate::output::progress::{batch_event, done_event, BatchProgress};
use crate::output::resources::bug::{
    BatchFailure, BatchResult, CompoundUpdateResult, SingleUpdate, SubStepFailure,
};
use crate::output::result_types::{write_result, ActionResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::bug::{UpdateBugParams, UpdateRecord};
use crate::types::comment::{Comment, UpdateCommentTagsParams};
use crate::types::output::OutputFormat;
use crate::types::ProgressFormat;

use super::output::{comment_suffix, write_batch_result, write_update_dry_run};
use super::ReceiptFile;

/// The lowest Bugzilla `(major, minor)` verified to honor `Bug.update`'s
/// `minor_update` parameter. Verified against the actual server source
/// (issue #672): present and wired into `send_changes()` on Bugzilla
/// 5.3.3+; absent (no occurrence anywhere in core or `extensions/`) on
/// 5.0.6 and 5.2. Not a vendor extension -- a core feature with a version
/// floor -- so bzr sends the field unconditionally and only warns below the
/// floor, rather than detecting-and-erroring the way a vendor extension
/// would (ADR-0052 does not apply to a version floor: a server upgrade can
/// cross it, which is never true of a fork-only extension).
const MINOR_UPDATE_FLOOR: (u32, u32) = (5, 3);

/// Warn -- but do not fail -- when `--minor-update` was requested and the
/// server's cached version is known and below [`MINOR_UPDATE_FLOOR`]. A
/// silent no-op here means the bugmail the user asked to suppress is sent
/// anyway, so this is deliberately more visible than an ordinary
/// best-effort gap. Says nothing when the version cannot be determined
/// (unnamed/inline server, no config entry, cache miss, or a store read
/// failure) rather than guessing; it never triggers a network probe just to
/// warn.
pub(crate) fn warn_if_minor_update_unsupported(
    ctx: &CommandContext,
    requested: bool,
    w: &mut Writers<'_>,
) {
    // Inline (`--server-url`) connections have no persisted version cache of
    // their own; resolving a named/default server's cached version here
    // would check the wrong server entirely.
    if !requested || ctx.inline_server().is_some() {
        return;
    }
    let Ok(selected_server) = ctx.selected_server() else {
        return;
    };
    let Ok(config) = crate::config::Config::load_at(ctx.config_path_override()) else {
        return;
    };
    let Ok((name, server)) = config.resolve_server(selected_server) else {
        return;
    };
    let Some((_, version)) = server
        .discovery_for(&server.url)
        .and_then(crate::config::Discovery::version)
    else {
        return;
    };
    let (major, minor) = crate::client::parse_major_minor(version);
    let below_floor = matches!((major, minor), (Some(m), Some(n)) if (m, n) < MINOR_UPDATE_FLOOR);
    if below_floor {
        let (floor_major, floor_minor) = MINOR_UPDATE_FLOOR;
        let name = crate::output::escape_terminal_controls(name);
        let version = crate::output::escape_terminal_controls(version);
        let _ = writeln!(
            w.err,
            "warning: --minor-update requested but server '{name}' reports Bugzilla {version}, \
             which has no verified minor_update support (floor: Bugzilla {floor_major}.{floor_minor}); \
             the bugmail notification will be sent anyway."
        );
    }
}

/// Select the comment the update just posted. Bugzilla does not reliably
/// round-trip a comment's body byte-for-byte (observed: trailing whitespace
/// stripped), so matching by text is unreliable — the newly-posted comment
/// is always the one with the highest `count`, or the last entry returned
/// when `count` is absent (comments are returned in chronological order).
fn find_latest_comment_id(comments: &[Comment]) -> Option<u64> {
    comments.iter().max_by_key(|c| c.count).map(|c| c.id)
}

/// Bugzilla's `Bug.update` `comment_tags` parameter is not reliably honored
/// across supported server versions (issue #672: confirmed silently ignored
/// on a live Bugzilla 5.0.6), unlike `Bug.create`'s hard rejection of the
/// same parameter. Tag the just-posted comment directly via the
/// confirmed-working `bug/comment/{id}/tags` endpoint instead of relying on
/// it. Callers gate this on `params.comment_tags` being non-empty, which
/// `resolve_comment_tags` (in `payload.rs`) guarantees only holds when
/// `params.comment` is also `Some` — i.e. a comment was just posted for this
/// call to find.
async fn apply_comment_tags(
    client: &BugzillaClient,
    bug_id: u64,
    params: &UpdateBugParams,
) -> Result<()> {
    let comments = client.get_comments_since(bug_id, None).await?;
    let comment_id = find_latest_comment_id(&comments).ok_or_else(|| BzrError::NotFound {
        resource: "comment",
        id: bug_id.to_string(),
    })?;
    let tag_params = UpdateCommentTagsParams {
        add: params.comment_tags.clone(),
        remove: vec![],
    };
    client.update_comment_tags(comment_id, &tag_params).await?;
    Ok(())
}

/// Warn that a bug's field changes and comment already landed before a
/// tag-only sub-step failed, so a caller does not retry with the same
/// `--comment` text — `Bug.update` posts a new comment on every call, so a
/// retry would duplicate it.
fn warn_comment_tags_failed(w: &mut Writers<'_>, id: u64, e: &BzrError) {
    let _ = writeln!(
        w.err,
        "warning: updated bug #{id} and posted its comment, but failed to tag it: {}. \
         Do not retry with the same --comment text (Bug.update would post a duplicate \
         comment); use `bzr comment tag` on the existing comment instead.",
        escape_terminal_controls(&e.to_string())
    );
}

struct AppliedUpdate {
    record: UpdateRecord,
    tag_error: Option<BzrError>,
}

async fn update_one(
    client: &BugzillaClient,
    id: u64,
    params: &UpdateBugParams,
    receipts: &mut ReceiptFile,
    w: &mut Writers<'_>,
) -> Result<AppliedUpdate> {
    let result = client.update_bug_with_receipt(id, params).await;
    match &result {
        Ok(record) => receipts.record(id, record, w),
        Err(error) => receipts.record(id, &UpdateRecord::unconfirmed(id, error), w),
    }
    let record = result?;
    let tag_error = if params.comment_tags.is_empty() {
        None
    } else {
        apply_comment_tags(client, id, params).await.err()
    };
    if let Some(error) = &tag_error {
        if record.is_confirmed() {
            warn_comment_tags_failed(w, id, error);
        } else {
            let _ = writeln!(
                w.err,
                "warning: update of bug #{id} is unconfirmed and comment tagging failed: {}. \
                 Do not retry the update. First check the bug history and identify the intended \
                 comment before using `bzr comment tag`.",
                escape_terminal_controls(&error.to_string())
            );
        }
    }
    Ok(AppliedUpdate { record, tag_error })
}

pub(in crate::commands::bug) struct UpdateOutput {
    pub format: OutputFormat,
    pub receipts: ReceiptFile,
}

async fn update_single(
    client: &BugzillaClient,
    id: u64,
    params: &UpdateBugParams,
    output: UpdateOutput,
    w: &mut Writers<'_>,
) -> Result<()> {
    let UpdateOutput {
        format,
        mut receipts,
    } = output;
    let applied = update_one(client, id, params, &mut receipts, w).await?;
    let message = format!(
        "Updated bug #{id}{}",
        comment_suffix(params.comment.is_some())
    );
    let updates = [applied.record];
    if let Some(error) = applied.tag_error {
        let failed = vec![SubStepFailure::comment_tags(error.to_string())];
        let result = CompoundUpdateResult::new(id, failed);
        write_result(&SingleUpdate { result, updates }, &message, format, w.out);
        return ensure_batch_complete(1, 1);
    }
    let result = ActionResult::updated(id, ResourceKind::Bug);
    write_result(&SingleUpdate { result, updates }, &message, format, w.out);
    receipts.finish()
}

pub(crate) async fn update_batch<'a>(
    client: &BugzillaClient,
    requests: impl ExactSizeIterator<Item = (u64, &'a UpdateBugParams)>,
    output: UpdateOutput,
    progress: Option<ProgressFormat>,
    w: &mut Writers<'_>,
) -> Result<()> {
    let UpdateOutput {
        format,
        mut receipts,
    } = output;
    let total = requests.len();
    let mut batch = BatchResult::new(Vec::new(), Vec::new());
    let mut with_comment = false;
    for (id, params) in requests {
        with_comment |= params.comment.is_some();
        let record = match update_one(client, id, params, &mut receipts, w).await {
            Ok(AppliedUpdate { record, tag_error }) => {
                if let Some(error) = tag_error {
                    batch.failed.push(
                        BatchFailure::comment_tags(id, error.to_string())
                            .with_error_details(&error),
                    );
                } else {
                    batch.succeeded.push(id);
                }
                record
            }
            Err(error) => {
                batch
                    .failed
                    .push(BatchFailure::new(id, error.to_string()).with_error_details(&error));
                UpdateRecord::unconfirmed(id, &error)
            }
        };
        if format != OutputFormat::Table {
            batch.updates.push(record);
        }
        batch_event(
            progress,
            w.err,
            &BatchProgress {
                n: batch.succeeded.len() + batch.failed.len(),
                total,
                ok: batch.succeeded.len(),
                failed: batch.failed.len(),
            },
        );
        if receipts.failed() {
            break;
        }
    }
    write_batch_result(&batch, format, with_comment, w);
    ensure_batch_complete(batch.succeeded.len(), batch.failed.len())?;
    receipts.finish()?;
    done_event(progress, w.err, total);
    Ok(())
}

async fn apply_connected(
    client: &BugzillaClient,
    request: ApplyRequest<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    let ApplyRequest {
        ids,
        params,
        receipt_file,
        ..
    } = request;
    if !confirm_batch(ids.len(), ctx.assume_yes(), ctx.no_input(), w)? {
        let _ = writeln!(w.err, "Aborted; no changes made.");
        return Ok(());
    }
    let receipts = ReceiptFile::open(receipt_file, client.base_url(), ids.iter().copied())?;
    let output = UpdateOutput { format, receipts };
    if ids.len() == 1 {
        update_single(client, ids[0], &params, output, w).await
    } else {
        update_batch(
            client,
            ids.into_iter().map(|id| (id, &params)),
            output,
            None,
            w,
        )
        .await
    }
}

pub(crate) struct ApplyRequest<'a> {
    pub ids: Vec<u64>,
    pub params: UpdateBugParams,
    pub receipt_file: Option<&'a std::path::Path>,
    pub expect_unchanged_since: Option<&'a str>,
}

/// Apply an update after running the optional optimistic-concurrency guard.
///
/// The guard is skipped under `--dry-run`, which performs no write and whose
/// preview still uses the same payload validation path.
pub(crate) async fn apply_checked(
    request: ApplyRequest<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    warn_if_minor_update_unsupported(ctx, request.params.minor_update, w);
    if ctx.dry_run() {
        write_update_dry_run(&request.ids, &request.params, ctx.format(), w);
        return Ok(());
    }
    crate::commands::runtime::interaction::confirm::require_batch_acknowledgement(
        request.ids.len(),
        ctx.assume_yes(),
        ctx.no_input(),
    )?;
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    apply_checked_connected(&client, request, ctx, w).await
}

/// Apply an update with an already configured client after running the optional
/// optimistic-concurrency guard.
pub(crate) async fn apply_checked_connected(
    client: &BugzillaClient,
    request: ApplyRequest<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    if ctx.dry_run() {
        write_update_dry_run(&request.ids, &request.params, format, w);
        return Ok(());
    }
    crate::commands::runtime::shared::validate_bug_fields(
        client,
        ctx,
        &crate::commands::runtime::input::extra_fields::key_union(std::iter::once(
            &request.params.extra_fields,
        )),
    )
    .await?;
    if let Some(expected) = request.expect_unchanged_since {
        ensure_unchanged_since(client, &request.ids, expected).await?;
    }
    apply_connected(client, request, ctx, w).await
}

/// Optimistic-concurrency guard for `--expect-unchanged-since`: refuse the
/// update if any target bug's current `last_change_time` differs from
/// `expected`. The check is client-side — Bugzilla's REST `Bug.update` has no
/// atomic compare-and-set — so a narrow window remains between this re-read and
/// the write. All IDs are checked before any write, so a batch is
/// all-or-nothing on collision.
pub(crate) async fn ensure_unchanged_since(
    client: &BugzillaClient,
    ids: &[u64],
    expected: &str,
) -> Result<()> {
    let expected_key = crate::validation::timestamp_compare_key(expected).ok_or_else(|| {
        crate::error::BzrError::input_field(
            format!(
                "--expect-unchanged-since: '{expected}' is not a recognized UTC timestamp; \
             pass the last_change_time value from a preceding `bug view`"
            ),
            "--expect-unchanged-since",
            None,
        )
    })?;
    for &id in ids {
        let bug = client
            .get_bug(&id.to_string(), Some("id,last_change_time"), None)
            .await?;
        let actual = bug.last_change_time.ok_or_else(|| {
            crate::error::BzrError::DataIntegrity(format!(
                "bug {id} returned no last_change_time; cannot verify --expect-unchanged-since"
            ))
        })?;
        let actual_key = crate::validation::timestamp_compare_key(&actual).ok_or_else(|| {
            crate::error::BzrError::DataIntegrity(format!(
                "bug {id} returned an unrecognized last_change_time '{actual}'"
            ))
        })?;
        if actual_key != expected_key {
            return Err(crate::error::BzrError::MidAirCollision {
                evidence: super::collision::collect(client, id, expected).await,
                id,
                expected: expected.to_string(),
                actual,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "execute_tests.rs"]
mod tests;

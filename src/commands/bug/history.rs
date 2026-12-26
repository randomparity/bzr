use std::collections::HashMap;

use crate::cli::HistoryArgs;
use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::shared::{
    connect_and_configure, retain_bug_id, validate_permissive, PermissiveReads,
};
use crate::error::{BzrError, Result};
use crate::output::escape_terminal_controls;
use crate::output::resources::bug::{
    write_bug_history_json, write_history_json, write_history_table, BugHistoryRecord,
};
use crate::output::resources::comment::write_comment_bug_header;
use crate::output::writers::Writers;
use crate::types::bug::HISTORY_FIELDS;
use crate::types::{history_field_key, Comment, HistoryEntry, HistoryRecord};
use crate::validation::{parse_optional_date, timestamp_compare_key};

/// Reject unusable arguments before connecting.
fn validate(args: &HistoryArgs) -> Result<()> {
    validate_permissive(&args.ids, args.permissive)?;
    if args.field.iter().any(|field| field.trim().is_empty()) {
        return Err(BzrError::input_field(
            "--field requires a field name".into(),
            "field",
            None,
        ));
    }
    Ok(())
}

pub(super) async fn handle(
    args: &HistoryArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    validate(args)?;
    let format = ctx.format();
    let mut projection = crate::validation::fields::projection_for(
        format,
        args.projection.fields.as_deref(),
        args.projection.exclude_fields.as_deref(),
        HISTORY_FIELDS,
        w.err,
    )?;
    retain_bug_id(&mut projection, &args.ids, "change", w.err);
    let client = connect_and_configure(ctx).await?;
    let since = parse_optional_date(args.since.as_deref(), "--since")?;
    let filter: Vec<String> = args.field.iter().map(|f| history_field_key(f)).collect();
    let multi = args.ids.len() > 1;

    // Tables are written per bug; the JSON family accumulates so the payload
    // stays one valid array and an abort leaves stdout empty.
    let mut collected: Vec<BugHistoryRecord> = Vec::new();
    let mut wrote_any = false;
    let mut reads = PermissiveReads::new(args.permissive);
    for &bug_id in &args.ids {
        let read = client.get_bug_history_since(bug_id, since.as_deref()).await;
        let Some(mut history) = reads.accept(bug_id, read, w.err)? else {
            continue;
        };
        retain_fields(&mut history, &filter);
        if format.is_json_family() {
            let records = history_records(&client, bug_id, multi, &history, w).await;
            collected.extend(
                records
                    .into_iter()
                    .map(|record| BugHistoryRecord { bug_id, record }),
            );
            continue;
        }
        if multi {
            if wrote_any {
                let _ = writeln!(w.out);
            }
            write_comment_bug_header(bug_id, w.out);
        }
        if history.is_empty() {
            let _ = writeln!(w.out, "No history for bug #{bug_id}.");
        } else {
            write_history_table(&history, w.out);
        }
        wrote_any = true;
    }
    if format.is_json_family() {
        if multi {
            write_bug_history_json(&collected, format, &projection, w.out);
        } else {
            let records: Vec<HistoryRecord> = collected.into_iter().map(|r| r.record).collect();
            write_history_json(&records, format, &projection, w.out);
        }
    }
    reads.report(args.ids.len(), w.err);
    Ok(())
}

/// Keep the changes whose field matches any `--field` key, and the entries that
/// still have one. No keys means no filter.
fn retain_fields(history: &mut Vec<HistoryEntry>, filter: &[String]) {
    if filter.is_empty() {
        return;
    }
    for entry in history.iter_mut() {
        entry
            .changes
            .retain(|change| filter.contains(&history_field_key(&change.field_name)));
    }
    history.retain(|entry| !entry.changes.is_empty());
}

/// Flatten one bug's history, correlating `comment_id` from the full comment set
/// (unfiltered by `--since`, which scopes only the history records). Best-effort:
/// a comment-fetch failure degrades to `comment_id: null` with a warning rather
/// than failing the command — see ADR 0008. Skips the fetch when there is no
/// history to correlate against.
async fn history_records(
    client: &BugzillaClient,
    bug_id: u64,
    multi: bool,
    history: &[HistoryEntry],
    w: &mut Writers<'_>,
) -> Vec<HistoryRecord> {
    if history.is_empty() {
        return Vec::new();
    }
    let comments = fetch_comments_for_correlation(client, bug_id, multi, w).await;
    flatten_history(history, &comments)
}

/// Fetch the bug's comments for `comment_id` correlation, degrading to an empty
/// set (with a stderr warning) on failure. The change delta is the contract;
/// comment correlation is best-effort enrichment.
async fn fetch_comments_for_correlation(
    client: &BugzillaClient,
    id: u64,
    multi: bool,
    w: &mut Writers<'_>,
) -> Vec<Comment> {
    match client.get_comments_since(id, None).await {
        Ok(comments) => comments,
        Err(e) => {
            if multi {
                let _ = write!(w.err, "bug {id}: ");
            }
            let _ = writeln!(
                w.err,
                "warning: could not fetch comments for comment_id correlation \
                 (comment_id will be null): {}",
                escape_terminal_controls(&e.to_string())
            );
            Vec::new()
        }
    }
}

/// Flatten grouped history entries into one record per changed field, sharing
/// each entry's `when`/`who`/`comment_id`. `comment_id` is the only comment with
/// `creator == who` and the same canonical timestamp key, or null when none or
/// several match. Bugzilla records no link between a field change and the comment
/// posted with it, so even a single match is likely, not certain (ADR 0274).
fn flatten_history(entries: &[HistoryEntry], comments: &[Comment]) -> Vec<HistoryRecord> {
    let mut index: HashMap<(String, String), Option<u64>> = HashMap::new();
    for comment in comments {
        let (Some(creator), Some(when)) =
            (comment.creator.as_deref(), comment.creation_time.as_deref())
        else {
            continue;
        };
        let Some(key) = timestamp_compare_key(when) else {
            continue;
        };
        index
            .entry((creator.to_string(), key))
            .and_modify(|id| *id = None)
            .or_insert(Some(comment.id));
    }

    let mut records = Vec::new();
    for entry in entries {
        let comment_id = timestamp_compare_key(&entry.when)
            .and_then(|key| index.get(&(entry.who.clone(), key)).copied().flatten());
        for change in &entry.changes {
            records.push(HistoryRecord {
                when: entry.when.clone(),
                who: entry.who.clone(),
                field: change.field_name.clone(),
                old_value: change.removed.clone(),
                new_value: change.added.clone(),
                comment_id,
            });
        }
    }
    records
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;

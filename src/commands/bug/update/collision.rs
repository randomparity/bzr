//! Explain a refused update. Read failures cannot override the guard decision.

use std::collections::HashSet;

use tracing::instrument::WithSubscriber;

use crate::bugzilla_auth::redact_api_key;
use crate::client::BugzillaClient;
use crate::error::collision::{CollisionEvidence, Evidence, FieldEdit, NewComment};
use crate::error::{BzrError, Result};
use crate::types::bug::HistoryEntry;
use crate::types::comment::Comment;
use crate::validation::parse_iso8601_or_date;

pub(super) async fn collect(
    client: &BugzillaClient,
    id: u64,
    expected: &str,
) -> Box<CollisionEvidence> {
    let Some(since) = utc(expected) else {
        return Box::new(CollisionEvidence::unavailable("invalid guard timestamp"));
    };
    // Verbose transport logs can include full comment excerpts, including on HTTP
    // failures or a Hybrid fallback. Scope diagnostics to metadata for these reads.
    let (history, comments) = async {
        let history = client.collision_history(id, &since).await;
        let comments = client.collision_comments(id, &since).await;
        (history, comments)
    }
    .with_subscriber(tracing::Dispatch::none())
    .await;
    tracing::debug!(
        id,
        history_ok = history.is_ok(),
        comments_ok = comments.is_ok(),
        history_error_status = history.as_ref().err().and_then(BzrError::http_status),
        comments_error_status = comments.as_ref().err().and_then(BzrError::http_status),
        "collision evidence reads"
    );
    Box::new(CollisionEvidence {
        fields: evidence(history.and_then(|rows| field_edits(rows, &since))),
        comments: evidence(comments.and_then(|rows| new_comments(rows, id, &since))),
    })
}

fn utc(value: &str) -> Option<String> {
    let iso = if value.len() == 17 && value.is_ascii() && value.as_bytes()[8] == b'T' {
        format!("{}-{}-{}", &value[..4], &value[4..6], &value[6..])
    } else {
        value.to_owned()
    };
    let mut time = parse_iso8601_or_date(&iso, "timestamp").ok()?;
    if time.len() == 19 {
        time.push('Z');
    }
    crate::types::query::Observation::valid_time(&time).then_some(time)
}

fn evidence<T>(result: Result<Vec<T>>) -> Evidence<T> {
    match result {
        Ok(entries) if entries.is_empty() => Evidence::Empty,
        Ok(entries) => Evidence::Available { entries },
        Err(error) => {
            // A local decoder's message can contain a preview of private comment text.
            let reason = match error.underlying() {
                BzrError::Deserialize(_) | BzrError::XmlRpc(_) => {
                    "malformed server response".into()
                }
                BzrError::HttpStatus { status, body } if body.contains(['{', '[', '<']) => {
                    format!("HTTP {status} (response body omitted)")
                }
                _ => error.to_string(),
            };
            Evidence::Unavailable { reason }
        }
    }
}

fn activity(who: &str, when: &str) -> Result<String> {
    if who.trim().is_empty() || when.len() == 10 {
        return Err(BzrError::DataIntegrity("missing author or time".into()));
    }
    utc(when).ok_or_else(|| BzrError::DataIntegrity("invalid activity time".into()))
}

fn reserve(remaining: &mut u64, bytes: usize) -> Result<()> {
    *remaining = remaining.checked_sub(bytes as u64).ok_or_else(|| {
        BzrError::DataIntegrity("expanded evidence exceeds the response size limit".into())
    })?;
    Ok(())
}

fn field_edits(rows: Vec<HistoryEntry>, since: &str) -> Result<Vec<FieldEdit>> {
    let mut remaining = crate::http::MAX_RESPONSE_BODY_BYTES;
    let mut entries = Vec::new();
    for row in rows {
        let when = activity(&row.who, &row.when)?;
        if row.changes.is_empty() || row.changes.iter().any(|c| c.field_name.trim().is_empty()) {
            return Err(BzrError::DataIntegrity("incomplete field history".into()));
        }
        if when.as_str() <= since {
            continue;
        }
        // A single actor can be repeated across many fields. Charge the projected
        // row before allocating the first copy, independently of the wire bound.
        let who = redact_api_key(&row.who);
        let fixed = size_of::<FieldEdit>() + who.len() + when.len();
        reserve(&mut remaining, fixed.saturating_mul(row.changes.len()))?;
        for change in row.changes {
            let field = redact_api_key(&change.field_name);
            let removed = change.removed.as_deref().map(redact_api_key);
            let added = change.added.as_deref().map(redact_api_key);
            reserve(
                &mut remaining,
                field.len()
                    + removed.as_ref().map_or(0, String::len)
                    + added.as_ref().map_or(0, String::len),
            )?;
            entries.push(FieldEdit {
                who: who.clone(),
                when: when.clone(),
                field,
                removed,
                added,
            });
        }
    }
    Ok(entries)
}

fn new_comments(rows: Vec<Comment>, id: u64, since: &str) -> Result<Vec<NewComment>> {
    let mut remaining = crate::http::MAX_RESPONSE_BODY_BYTES;
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        if row.bug_id.is_some_and(|parent| parent != id) || row.id == 0 || !seen.insert(row.id) {
            return Err(BzrError::DataIntegrity(format!(
                "invalid comment identity for bug {id}"
            )));
        }
        let who = row.creator.as_deref().unwrap_or_default();
        let when = activity(who, row.creation_time.as_deref().unwrap_or_default())?;
        if when.as_str() > since {
            let who = redact_api_key(who);
            reserve(
                &mut remaining,
                size_of::<NewComment>() + who.len() + when.len(),
            )?;
            entries.push(NewComment {
                who,
                when,
                id: row.id,
            });
        }
    }
    Ok(entries)
}

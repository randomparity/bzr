//! Explain a refused update. Read failures cannot override the guard decision.

use std::collections::HashSet;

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
    let history = client.collision_history(id, &since).await;
    let comments = client.get_comments_since(id, Some(&since)).await;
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
    (time.len() == 20).then_some(time)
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

fn field_edits(rows: Vec<HistoryEntry>, since: &str) -> Result<Vec<FieldEdit>> {
    let mut entries = Vec::new();
    for row in rows {
        let when = activity(&row.who, &row.when)?;
        if row.changes.is_empty() || row.changes.iter().any(|c| c.field_name.trim().is_empty()) {
            return Err(BzrError::DataIntegrity("incomplete field history".into()));
        }
        if when.as_str() <= since {
            continue;
        }
        for change in row.changes {
            entries.push(FieldEdit {
                who: redact_api_key(&row.who),
                when: when.clone(),
                field: redact_api_key(&change.field_name),
                removed: change.removed.as_deref().map(redact_api_key),
                added: change.added.as_deref().map(redact_api_key),
            });
        }
    }
    Ok(entries)
}

fn new_comments(rows: Vec<Comment>, id: u64, since: &str) -> Result<Vec<NewComment>> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        if row.bug_id != Some(id) || row.id == 0 || !seen.insert(row.id) {
            return Err(BzrError::DataIntegrity(format!(
                "invalid comment identity for bug {id}"
            )));
        }
        let who = row.creator.as_deref().unwrap_or_default();
        let when = activity(who, row.creation_time.as_deref().unwrap_or_default())?;
        if when.as_str() > since {
            entries.push(NewComment {
                who: redact_api_key(who),
                when,
                id: row.id,
            });
        }
    }
    Ok(entries)
}

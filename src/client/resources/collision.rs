//! Strict reads for collision evidence. The command owns cutoff filtering and presentation.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;
use tracing::instrument::WithSubscriber;

use crate::client::BugzillaClient;
use crate::error::{BzrError, Result};
use crate::types::bug::HistoryEntry;
use crate::types::comment::Comment;
use crate::types::query::Observation;
use crate::types::transport::ApiMode;

impl BugzillaClient {
    pub(crate) async fn collision_history(
        &self,
        id: u64,
        since: &str,
    ) -> Result<Vec<HistoryEntry>> {
        if self.api_mode == ApiMode::XmlRpc {
            return Err(BzrError::DataIntegrity(
                "field history requires REST".into(),
            ));
        }
        let value = self
            .collision_json(&format!("bug/{id}/history"), since)
            .with_subscriber(tracing::Dispatch::none())
            .await
            .map_err(private_error)?;
        let [bug] = rows(&value, "bugs")? else {
            return Err(invalid());
        };
        if id == 0 || bug.get("id").and_then(Value::as_u64) != Some(id) {
            return Err(invalid());
        }
        let mut history = Vec::new();
        for event in rows(bug, "history")? {
            rows(event, "changes")?;
            let mut event = HistoryEntry::deserialize(event).map_err(|_| invalid())?;
            validate_event(&mut event)?;
            history.push(event);
        }
        Ok(history)
    }

    pub(crate) async fn collision_comments(&self, id: u64, since: &str) -> Result<Vec<Comment>> {
        if id == 0 {
            return Err(invalid());
        }
        // Transport diagnostics, including Hybrid fallback, can contain private previews.
        let mut comments = self
            .dispatch_xmlrpc_first(
                "collision comments",
                || async {
                    let value = self
                        .collision_json(&format!("bug/{id}/comment"), since)
                        .await?;
                    rest_comments(&value, id)
                },
                || self.xmlrpc_client().collision_comments(id, since),
            )
            .with_subscriber(tracing::Dispatch::none())
            .await
            .map_err(private_error)?;
        let mut seen = HashSet::new();
        for comment in &mut comments {
            if comment.id == 0 || !seen.insert(comment.id) {
                return Err(invalid());
            }
            let who = comment.creator.as_deref().ok_or_else(invalid)?;
            let when = comment.creation_time.as_mut().ok_or_else(invalid)?;
            validate_activity(who, when)?;
            comment.text = None;
        }
        Ok(comments)
    }
}

fn private_error(mut error: BzrError) -> BzrError {
    match error.underlying_mut() {
        BzrError::HttpStatus { body, .. } => body.clear(),
        BzrError::Deserialize(message) => *message = "invalid collision evidence".into(),
        _ => {}
    }
    error
}

fn invalid() -> BzrError {
    BzrError::Deserialize("invalid collision evidence".into())
}

// Derived structs also accept positional arrays. Require named fields at every level.
fn rows<'a>(record: &'a Value, member: &str) -> Result<&'a [Value]> {
    record
        .get(member)
        .and_then(Value::as_array)
        .filter(|rows| rows.iter().all(Value::is_object))
        .map(Vec::as_slice)
        .ok_or_else(invalid)
}

fn validate_event(event: &mut HistoryEntry) -> Result<()> {
    validate_activity(&event.who, &mut event.when)?;
    if event.changes.is_empty()
        || event
            .changes
            .iter()
            .any(|change| change.field_name.trim().is_empty())
    {
        return Err(invalid());
    }
    Ok(())
}

fn validate_activity(who: &str, when: &mut String) -> Result<()> {
    if when.len() == 19 {
        when.push('Z');
    }
    if who.trim().is_empty() || !Observation::valid_time(when) {
        return Err(invalid());
    }
    Ok(())
}

fn rest_comments(value: &Value, id: u64) -> Result<Vec<Comment>> {
    let entry = match value.get("bugs") {
        None => value,
        Some(Value::Object(bugs)) if bugs.is_empty() => value,
        Some(Value::Object(bugs)) => {
            // A keyed reply can also have Bugzilla's auxiliary map, but not a second thread.
            if value
                .get("comments")
                .is_some_and(|other| !other.is_object())
            {
                return Err(invalid());
            }
            bugs.get(&id.to_string()).ok_or_else(invalid)?
        }
        Some(_) => return Err(invalid()),
    };
    let mut comments = Vec::new();
    for row in rows(entry, "comments")? {
        // Option<u64> would conflate a supplied null with an omitted parent.
        if row
            .get("bug_id")
            .is_some_and(|parent| parent.as_u64() != Some(id))
        {
            return Err(invalid());
        }
        comments.push(Comment::deserialize(row).map_err(|_| invalid())?);
    }
    Ok(comments)
}

#[cfg(test)]
#[path = "collision_tests.rs"]
mod tests;

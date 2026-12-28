//! Only measured setters can enter an inverse. Receipt keys are never forwarded.
use super::input::{Delta, Receipt};
use crate::client::BugzillaClient;
use crate::error::{BzrError, Result};
use crate::output::resources::undo::Row;
use crate::types::bug::{StringListUpdate, UpdateBugParams};
use serde_json::Value;

const UNPROVEN: &str = "reverse conditions not established";
const UNSAFE: &str = "no verified independent inverse";

fn conflict(field: &str) -> BzrError {
    BzrError::DataIntegrity(format!(
        "Cannot verify {field} against the receipt. Inspect the current bug and its history."
    ))
}

fn matches_added(current: &Value, key: &str, delta: &Delta) -> Result<()> {
    let value = current.get(key);
    let actual = match value.and_then(Value::as_array).map(Vec::as_slice) {
        Some([item]) if key == "version" => item.as_str(),
        _ => value.and_then(Value::as_str),
    };
    if actual != Some(&delta.added) || delta.added == delta.removed {
        return Err(conflict(key));
    }
    Ok(())
}

fn scalar(params: &mut UpdateBugParams, current: &Value, key: &str, delta: &Delta) -> Result<()> {
    matches_added(current, key, delta)?;
    if !matches!(key, "whiteboard" | "url") && (delta.added.is_empty() || delta.removed.is_empty())
    {
        return Err(conflict(key));
    }
    let value = Some(delta.removed.clone());
    match key {
        "summary" => params.summary = value,
        "whiteboard" => params.whiteboard = value,
        "url" => params.url = value,
        "priority" => params.priority = value,
        "severity" => params.severity = value,
        "platform" => params.platform = value,
        "op_sys" => extra(params, "op_sys", delta),
        _ => return Err(conflict(key)),
    }
    Ok(())
}

fn extra(params: &mut UpdateBugParams, key: &'static str, delta: &Delta) {
    params
        .extra_fields
        .insert(key.into(), Value::String(delta.removed.clone()));
}

fn active(owner: &Value, list: &str, name: &str) -> bool {
    let Some(items) = owner.get(list).and_then(Value::as_array) else {
        return false;
    };
    let mut matches = items
        .iter()
        .filter(|item| item.get("name").and_then(Value::as_str) == Some(name));
    !name.is_empty()
        && matches
            .next()
            .is_some_and(|item| item.get("is_active") == Some(&Value::Bool(true)))
        && matches.next().is_none()
}

async fn choices(
    client: &BugzillaClient,
    receipt: &Receipt,
    current: &Value,
) -> Result<Option<Value>> {
    let changes = &receipt.changes;
    if changes.contains_key("product")
        || !(changes.contains_key("version") || changes.contains_key("target_milestone"))
    {
        return Ok(None);
    }
    let Some(name) = current
        .get("product")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    client.undo_product(name).await
}

async fn assignment(
    client: &BugzillaClient,
    receipt: &Receipt,
    current: &Value,
    key: &str,
    delta: &Delta,
) -> Result<bool> {
    if receipt.changes.contains_key("product") || receipt.changes.contains_key("component") {
        return Ok(false);
    }
    if delta.removed.is_empty() {
        if key != "qa_contact" || receipt.changes.len() != 1 || delta.added.is_empty() {
            return Ok(false);
        }
    } else if !client.undo_login(&delta.removed).await? {
        return Ok(false);
    }
    matches_added(current, key, delta)?;
    Ok(true)
}

fn github_issue(link: &str) -> bool {
    let Some(path) = link.strip_prefix("https://github.com/") else {
        return false;
    };
    let mut parts = path.split('/');
    let segment = |part: &str| {
        !matches!(part, "" | "." | "..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    parts.next().is_some_and(segment)
        && parts.next().is_some_and(segment)
        && parts.next() == Some("issues")
        && parts.next().is_some_and(|n| {
            !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())
        })
        && parts.next().is_none()
}

async fn member(
    client: &BugzillaClient,
    current: &Value,
    key: &str,
    delta: &Delta,
    params: &mut UpdateBugParams,
) -> Result<bool> {
    let (value, remove) = match (delta.added.is_empty(), delta.removed.is_empty()) {
        (true, false) => (&delta.removed, false),
        (false, true) => (&delta.added, true),
        _ => return Ok(false),
    };
    if value.contains(',') || value.trim() != value {
        return Ok(false);
    }
    let legal = match key {
        "cc" => client.undo_login(value).await?,
        "keywords" if remove => true,
        "keywords" => client
            .undo_keywords()
            .await?
            .is_some_and(|field| active(&field, "values", value)),
        "see_also" => github_issue(value),
        _ => false,
    };
    if !legal {
        return Ok(false);
    }
    let list = current
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| conflict(key))?;
    if !list.iter().all(Value::is_string)
        || list
            .iter()
            .filter(|item| item.as_str() == Some(value))
            .count()
            != usize::from(remove)
    {
        return Err(conflict(key));
    }
    let mut change = StringListUpdate::default();
    if remove {
        change.remove.push(value.clone());
    } else {
        change.add.push(value.clone());
    }
    match key {
        "keywords" => params.keywords = change,
        "cc" => params.cc = change,
        _ => params.see_also = change,
    }
    Ok(true)
}

fn choice(
    product: Option<&Value>,
    current: &Value,
    key: &str,
    delta: &Delta,
    params: &mut UpdateBugParams,
) -> Result<bool> {
    let list = if key == "version" {
        "versions"
    } else {
        "milestones"
    };
    if !product.is_some_and(|p| active(p, list, &delta.removed)) {
        return Ok(false);
    }
    matches_added(current, key, delta)?;
    if key == "version" {
        extra(params, "version", delta);
    } else {
        params.target_milestone = Some(delta.removed.clone());
    }
    Ok(true)
}

pub(super) async fn inverse(
    client: &BugzillaClient,
    receipt: &Receipt,
    current: &Value,
    row: &mut Row,
) -> Result<UpdateBugParams> {
    let mut params = UpdateBugParams::default();
    let product = choices(client, receipt, current).await?;
    for (name, delta) in &receipt.changes {
        let key = name.as_str();
        let applied = match key {
            "version" | "target_milestone" => {
                choice(product.as_ref(), current, key, delta, &mut params)?
            }
            "assigned_to" | "qa_contact" => {
                if !assignment(client, receipt, current, key, delta).await? {
                    row.skipped.insert(name.clone(), UNPROVEN);
                    continue;
                }
                if key == "assigned_to" {
                    params.assigned_to = Some(delta.removed.clone());
                } else {
                    extra(&mut params, "qa_contact", delta);
                }
                true
            }
            "keywords" | "cc" | "see_also" if receipt.changes.len() == 1 => {
                member(client, current, key, delta, &mut params).await?
            }
            "summary" | "whiteboard" | "url" | "priority" | "severity" | "platform" | "op_sys" => {
                scalar(&mut params, current, key, delta)?;
                true
            }
            _ => {
                row.skipped.insert(name.clone(), UNSAFE);
                continue;
            }
        };
        if applied {
            row.fields.push(name.clone());
        } else {
            row.skipped.insert(name.clone(), UNPROVEN);
        }
    }
    Ok(params)
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;

//! Guard every bug, including no-ops, before attempting the first inverse.
mod input;
mod policy;

use std::path::Path;

use crate::client::BugzillaClient;
use crate::commands::runtime::{invocation::CommandContext, shared};
use crate::error::{BzrError, Result};
use crate::output::resources::{
    bug::BatchFailure,
    undo::{self, Row, Status},
};
use crate::output::writers::Writers;
use crate::types::bug::{UpdateBugParams, UpdateRecord};
use crate::types::query::Observation;

use super::update;
use input::Record;

pub(super) async fn handle(path: &Path, ctx: &CommandContext, w: &mut Writers<'_>) -> Result<()> {
    let file = input::read(path)?;
    if !ctx.dry_run()
        && !update::confirm_batch(file.records.len(), ctx.assume_yes(), ctx.no_input(), w)?
    {
        return Ok(());
    }
    let client = shared::connect_and_configure_with_target(ctx, |target, _| {
        if !crate::server_url::same_endpoint(target, &file.server) {
            return Err(BzrError::input(
                "Undo receipt belongs to a different server. Check the selected target.".into(),
            ));
        }
        Ok(())
    })
    .await?
    .for_undo()?;

    let mut rows = Vec::with_capacity(file.records.len());
    let mut plans = Vec::new();
    for record in file.records {
        let mut row = Row {
            id: record.id,
            status: Status::Unattempted,
            fields: Vec::new(),
            skipped: std::collections::BTreeMap::new(),
            failure: None,
        };
        match preflight(&client, ctx, &record, &mut row).await {
            Ok(_) if row.fields.is_empty() => row.status = Status::Noop,
            Ok(params) => plans.push((rows.len(), params)),
            Err(error) => {
                row.status = Status::Refused;
                row.failure = Some(failure(row.id, &error));
                row.fields.clear();
                for name in record.receipt.changes.into_keys() {
                    row.skipped.entry(name).or_insert("preflight failed");
                }
            }
        }
        rows.push(row);
    }
    if rows.iter().all(|row| row.failure.is_none()) {
        for (index, params) in plans {
            if ctx.dry_run() {
                rows[index].status = Status::Preview;
            } else if !apply(&client, &mut rows[index], &params).await {
                break;
            }
        }
    }
    undo::write(&rows, ctx.dry_run(), ctx.format(), w);
    let succeeded = rows
        .iter()
        .filter(|row| row.status == Status::Confirmed)
        .count();
    let failed = rows.iter().filter(|row| row.failure.is_some()).count();
    update::ensure_batch_complete(succeeded, failed)
}

async fn preflight(
    client: &BugzillaClient,
    ctx: &CommandContext,
    record: &Record,
    row: &mut Row,
) -> Result<UpdateBugParams> {
    let id = record.id;
    let current = client.undo_bug(id).await?;
    let actual = current
        .get("last_change_time")
        .and_then(serde_json::Value::as_str)
        .filter(|s| Observation::valid_time(s))
        .ok_or_else(|| {
            BzrError::DataIntegrity(format!("Cannot verify last_change_time for bug #{id}"))
        })?;
    let expected = &record.receipt.last_change_time;
    if actual != expected {
        return Err(BzrError::MidAirCollision {
            id,
            expected: expected.clone(),
            actual: actual.into(),
            evidence: update::collect_collision(client, id, expected).await,
        });
    }
    let params = policy::inverse(client, &record.receipt, &current, row).await?;
    shared::validate_bug_fields(client, ctx, &params.extra_fields.keys().cloned().collect())
        .await?;
    Ok(params)
}

fn failure(id: u64, error: &BzrError) -> BatchFailure {
    BatchFailure::new(id, error.to_string()).with_error_details(error)
}

async fn apply(client: &BugzillaClient, row: &mut Row, params: &UpdateBugParams) -> bool {
    let id = row.id;
    match client.update_bug_with_receipt(id, params).await {
        Ok(record) if record.is_confirmed() => {
            row.status = Status::Confirmed;
            return true;
        }
        Ok(_) => {
            row.status = Status::Unknown;
            row.failure = Some(BatchFailure::new(
                id,
                "Unconfirmed update. Inspect history before further action.",
            ));
        }
        Err(error) => {
            row.status = if UpdateRecord::unconfirmed(id, &error).is_failed() {
                Status::Failed
            } else {
                Status::Unknown
            };
            row.failure = Some(failure(id, &error));
        }
    }
    false
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

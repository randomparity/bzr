use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tempfile::NamedTempFile;

use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::search::paging::snapshot_pages;
use crate::commands::runtime::shared::connect_and_configure;
use crate::error::{io_with_context, BzrError, Result};
use crate::output::result_types::write_count;
use crate::output::writers::Writers;
use crate::types::query::{Observation, SavedQuery};

const PAGE_SIZE: u32 = 100;
const FILE_LIMIT: usize = 128 * 1024 * 1024;

#[derive(Serialize)]
struct Snapshot {
    version: u8,
    complete: bool,
    server: String,
    name: String,
    query: serde_json::Value,
    captured_at: u64,
    count: usize,
    bugs: Vec<Observation>,
}

pub(super) async fn capture(
    name: &str,
    file: &Path,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let (saved, client) = connect(name, ctx).await?;
    let bugs = scan(&client, &saved).await?;
    let captured_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| BzrError::input("Check the system clock before taking a snapshot".into()))?
        .as_secs();
    let snapshot = Snapshot {
        version: 1,
        complete: true,
        server: client.base_url().into(),
        name: name.into(),
        query: definition(&saved)?,
        captured_at,
        count: bugs.len(),
        bugs,
    };
    publish(file, &snapshot)?;
    write_count(snapshot.count, ctx.format(), w.out);
    Ok(())
}

fn credential(key: &str) -> bool {
    use crate::bugzilla_auth::{AUTH_QUERY_PARAM, PASSWORD_PARAM, TOKEN_QUERY_PARAM};
    [
        AUTH_QUERY_PARAM,
        TOKEN_QUERY_PARAM,
        PASSWORD_PARAM,
        "api_key",
        "token",
        "Bugzilla_login",
        "Bugzilla_password",
        "Bugzilla_logincookie",
    ]
    .iter()
    .any(|name| key.eq_ignore_ascii_case(name))
}

fn unsafe_source(source: &str) -> bool {
    let Ok(url) = url::Url::parse(source) else {
        return true;
    };
    !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query_pairs().any(|(k, _)| credential(&k))
}

async fn connect(name: &str, ctx: &CommandContext) -> Result<(SavedQuery, BugzillaClient)> {
    let (saved, selected) = super::resolve(name, ctx)?;
    if saved.raw_params.iter().any(|(key, _)| credential(key))
        || saved.source_url.as_deref().is_some_and(unsafe_source)
    {
        return Err(BzrError::input(
            "Remove credentials and fragments from the saved query before using a snapshot".into(),
        ));
    }
    let client = connect_and_configure(&selected).await?;
    let base = client.base_url();
    if base.contains(['?', '#']) || crate::server_url::for_display(base) != base {
        return Err(BzrError::input(
            "Use a server URL without credentials, query or fragment for snapshots".into(),
        ));
    }
    Ok((saved, client))
}

fn definition(saved: &SavedQuery) -> Result<serde_json::Value> {
    serde_json::to_value(saved)
        .map_err(|_| BzrError::DataIntegrity("Cannot encode the saved query".into()))
}

fn valid_time(time: &str) -> bool {
    time.len() == 20
        && time.ends_with('Z')
        && crate::validation::parse_iso8601_or_date(time, "last_change_time").is_ok()
}

async fn scan(client: &BugzillaClient, saved: &SavedQuery) -> Result<Vec<Observation>> {
    let mut params = saved.to_search_params();
    params.raw_params.retain(|(key, _)| {
        !matches!(
            key.as_str(),
            "order" | "limit" | "offset" | "include_fields" | "fields" | "exclude_fields"
        )
    });
    params.limit = Some(PAGE_SIZE);
    params.offset = Some(0);
    params.order = Some("bug_id".into());
    params.include_fields = Some("id,last_change_time".into());
    params.exclude_fields = None;
    let mut bugs = Vec::new();
    let mut previous = 0;
    snapshot_pages(client, &params, |batch| {
        if batch.len() > PAGE_SIZE as usize {
            return Err(BzrError::DataIntegrity(
                "Server ignored the snapshot page limit".into(),
            ));
        }
        for bug in batch {
            if bug.id <= previous {
                return Err(BzrError::DataIntegrity(format!(
                    "Cannot complete query at bug {}. Check for concurrent edits or a server \
                     that ignores paging or order.",
                    bug.id
                )));
            }
            previous = bug.id;
            let last_change_time =
                bug.last_change_time
                    .filter(|s| valid_time(s))
                    .ok_or_else(|| {
                        BzrError::DataIntegrity(format!(
                            "Missing or invalid last_change_time for bug {}",
                            bug.id
                        ))
                    })?;
            bugs.push(Observation {
                id: bug.id,
                last_change_time,
            });
        }
        Ok(())
    })
    .await?;
    Ok(bugs)
}

fn publish(file: &Path, snapshot: &Snapshot) -> Result<()> {
    let parent = file.parent().unwrap_or_else(|| Path::new("."));
    let data = serde_json::to_vec(snapshot)
        .map_err(|_| BzrError::DataIntegrity("Cannot encode snapshot".into()))?;
    if data.len() > FILE_LIMIT {
        return Err(too_large());
    }
    let mut staged = NamedTempFile::new_in(parent)
        .map_err(|e| io_with_context("Cannot stage snapshot. Choose a writable directory", &e))?;
    staged
        .write_all(&data)
        .and_then(|()| staged.as_file().sync_all())
        .map_err(|e| io_with_context("Cannot write snapshot. Check available space", &e))?;
    staged.persist_noclobber(file).map_err(|e| {
        io_with_context(
            "Cannot publish snapshot. Choose a new file in a writable directory",
            &e.error,
        )
    })?;
    Ok(())
}

fn too_large() -> BzrError {
    BzrError::input("Snapshot exceeds 128 MiB. Narrow the saved query.".into())
}

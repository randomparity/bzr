use std::io::{Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use tempfile::NamedTempFile;

use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::search::paging::snapshot_pages;
use crate::commands::runtime::shared::connect_and_configure_with_target;
use crate::error::{io_with_context, BzrError, Result};
use crate::output::resources::query::write_comparison;
use crate::output::result_types::write_count;
use crate::output::writers::Writers;
use crate::types::deserialization::JsonObject;
use crate::types::query::{Change, Comparison, Observation, SavedQuery};

const PAGE_SIZE: u32 = 100;
const FILE_LIMIT: usize = 128 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u8,
    complete: bool,
    server: String,
    name: String,
    #[serde(deserialize_with = "read_definition")]
    query: serde_json::Value,
    captured_at: u64,
    count: usize,
    #[serde(deserialize_with = "read_rows")]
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
    if crate::server_url::refuse_login(source, "Query URL", None).is_err() {
        return true;
    }
    let Ok(url) = url::Url::parse(source) else {
        return true;
    };
    url.fragment().is_some() || url.query_pairs().any(|(k, _)| credential(&k))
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
    let client = connect_and_configure_with_target(&selected, |base, _| {
        crate::server_url::refuse_login(base, "Server URL", None)?;
        if base.contains(['?', '#']) {
            return Err(BzrError::input(
                "Use a server URL without a query or fragment for snapshots".into(),
            ));
        }
        Ok(())
    })
    .await?;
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

pub(super) async fn compare(
    name: &str,
    file: &Path,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let snapshot = read_snapshot(file)?;
    let (saved, client) = connect(name, ctx).await?;
    if snapshot.name != name
        || snapshot.server != client.base_url()
        || snapshot.query != definition(&saved)?
    {
        return Err(BzrError::input(
            "Snapshot does not match the server, name or saved definition. \
             Choose the original query and server."
                .into(),
        ));
    }
    let current = scan(&client, &saved).await?;
    let result = differences(snapshot.bugs, current);
    write_comparison(&result, ctx.format(), w.out);
    Ok(())
}

fn read_snapshot(file: &Path) -> Result<Snapshot> {
    let io_error = |error| {
        io_with_context(
            "Cannot read snapshot. Check the path and permissions",
            &error,
        )
    };
    let metadata = file.metadata().map_err(io_error)?;
    if !metadata.is_file() {
        return Err(BzrError::input("Choose a regular snapshot file".into()));
    }
    if metadata.len() > FILE_LIMIT as u64 {
        return Err(too_large());
    }
    let mut data = Vec::new();
    std::fs::File::open(file)
        .map_err(io_error)?
        .take(FILE_LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(io_error)?;
    if data.len() > FILE_LIMIT {
        return Err(too_large());
    }
    let invalid = || {
        BzrError::input(
            "Invalid or incomplete snapshot. Choose an intact version 1 file from query snapshot."
                .into(),
        )
    };
    let JsonObject(snapshot): JsonObject<Snapshot> =
        serde_json::from_slice(&data).map_err(|_| invalid())?;
    if snapshot.version != 1 || !snapshot.complete || snapshot.count != snapshot.bugs.len() {
        return Err(invalid());
    }
    let mut previous = 0;
    for bug in &snapshot.bugs {
        if bug.id <= previous || !valid_time(&bug.last_change_time) {
            return Err(invalid());
        }
        previous = bug.id;
    }
    Ok(snapshot)
}

fn read_rows<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<Observation>, D::Error> {
    Vec::<JsonObject<Observation>>::deserialize(d)
        .map(|rows| rows.into_iter().map(|r| r.0).collect())
}

// Saved definitions contain scalars or arrays. A plain Value reader would
// silently keep just the last occurrence of a repeated field.
fn read_definition<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<serde_json::Value, D::Error> {
    struct Definition;
    impl<'de> Visitor<'de> for Definition {
        type Value = serde_json::Value;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a saved query definition")
        }

        fn visit_map<M: MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut fields = serde_json::Map::new();
            while let Some((key, value)) = map.next_entry()? {
                if fields.insert(key, value).is_some() {
                    return Err(M::Error::custom("duplicate query field"));
                }
            }
            Ok(serde_json::Value::Object(fields))
        }
    }
    d.deserialize_map(Definition)
}

fn differences(previous: Vec<Observation>, current: Vec<Observation>) -> Comparison {
    let mut old = previous.into_iter().peekable();
    let mut result = Comparison::default();
    for bug in current {
        while let Some(row) = old.next_if(|row| row.id < bug.id) {
            result.left.push(row.id);
        }
        match old.next_if(|row| row.id == bug.id) {
            None => result.entered.push(bug.id),
            Some(row) if row.last_change_time != bug.last_change_time => {
                result.changed.push(Change {
                    id: bug.id,
                    before: row.last_change_time,
                    after: bug.last_change_time,
                });
            }
            Some(_) => {}
        }
    }
    result.left.extend(old.map(|row| row.id));
    result
}

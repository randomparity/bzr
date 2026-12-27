//! Shared result paging for the search-backed bug commands (`list`, `search`,
//! `my`) and `query run`.
//!
//! Bugzilla's `Bug.search` returns no total-match count, so truncation cannot
//! be read from the response. Two mechanisms cover the gap:
//!
//! - **`--offset <N>`** skips leading matches, so a window past the first
//!   `--limit` is retrievable.
//! - **`--paginate`** advances by the rows actually received until an empty
//!   page and returns every match — the full-retrieval path for "process all
//!   matching bugs", including when the server clamps the requested limit.
//!
//! Without `--paginate`, [`fetch_page`] over-fetches one extra row (`limit+1`):
//! if the server returns more than `limit`, at least one more match exists, so
//! `truncated` is set deterministically and the surplus row trimmed away.

use crate::client::BugzillaClient;
use crate::error::{BzrError, Result};
use crate::output::pagination::ResultMetadata;
use crate::output::writers::Writers;
use crate::types::bug::{Bug, SearchParams};
use crate::types::output::{OutputFormat, ProgressFormat};

/// Backstop on the `--paginate` loop: a server that ignored `offset` would
/// otherwise return a full page forever. Far above any real result set.
pub(crate) const MAX_PAGES: u32 = 10_000;

/// Resolve structured paging fields and remove duplicate raw copies.
pub(crate) fn resolve_page_window(params: &mut SearchParams, cli_offset: Option<u32>) {
    let raw_limit = params
        .raw_params
        .iter()
        .find(|(key, _)| key == "limit")
        .and_then(|(_, value)| value.parse::<u32>().ok());
    let url_offset = params
        .raw_params
        .iter()
        .find(|(key, _)| key == "offset")
        .and_then(|(_, value)| value.parse::<u32>().ok());
    params
        .raw_params
        .retain(|(key, _)| key != "limit" && key != "offset");
    params.limit = params.limit.or(raw_limit);
    params.offset = cli_offset.or(url_offset);
}

/// A page of results plus whether more matches exist beyond it.
pub(crate) struct Page {
    pub bugs: Vec<Bug>,
    pub truncated: bool,
}

fn overfetch_limit(limit: u32) -> Result<u32> {
    limit.checked_add(1).ok_or_else(|| {
        BzrError::input_field(
            "--limit is too large to detect additional search results".into(),
            "--limit",
            None,
        )
    })
}

fn checked_next_offset(offset: u32, page_size: u32) -> Result<u32> {
    offset.checked_add(page_size).ok_or_else(|| {
        BzrError::input(format!(
            "--offset {offset} plus page size {page_size} is too large to calculate the next page"
        ))
    })
}

fn validate_page_window(params: &SearchParams) -> Result<()> {
    if params.limit == Some(0) && params.offset.is_some_and(|offset| offset > 0) {
        return Err(BzrError::input(
            "--limit 0 cannot be combined with a nonzero --offset; --limit 0 means an unbounded search"
                .into(),
        ));
    }
    Ok(())
}

/// Fetch results honoring `--offset`/`--paginate`. With `paginate`, returns
/// every match or errors if the safety cap is reached before an empty page.
/// Otherwise returns one window, with `truncated` set when the server had more
/// rows than `limit`.
///
/// Emits a `page` progress event per request during a `--paginate` loop. The
/// terminal `done` event is **not** emitted here — it is the caller's
/// responsibility, fired only once the whole invocation has succeeded (a search
/// may still perform a fallible `--save-as` write after this returns). Emitting
/// `done` from inside the fetch would let a later failure produce `done` then
/// `error`, breaking the "done only on full success" guarantee consumers rely
/// on.
pub(crate) async fn fetch_page(
    client: &BugzillaClient,
    params: &SearchParams,
    paginate: bool,
    progress: Option<ProgressFormat>,
    w: &mut Writers<'_>,
) -> Result<Page> {
    validate_page_window(params)?;
    if paginate {
        let bugs = fetch_all_pages(client, params, progress, w).await?;
        return Ok(Page {
            bugs,
            truncated: false,
        });
    }
    let mut search = client.begin_bug_search(params);
    // Over-fetch one row past the limit to detect "more available" without a
    // server total. A zero/absent limit means "no window", so nothing to flag.
    let Some(limit) = params.limit.filter(|l| *l > 0) else {
        let bugs = search.execute(params).await?;
        return Ok(Page {
            bugs,
            truncated: false,
        });
    };
    let mut probe = params.clone();
    probe.limit = Some(overfetch_limit(limit)?);
    let _ = checked_next_offset(params.offset.unwrap_or(0), limit)?;
    let mut bugs = search.execute(&probe).await?;
    let truncated = bugs.len() as u64 > u64::from(limit);
    bugs.truncate(limit as usize);
    Ok(Page { bugs, truncated })
}

/// Advance by the rows actually received until an empty page and return the
/// accumulated matches. A zero/absent limit means the single unbounded request
/// already returns everything (bounded by the server max).
async fn fetch_all_pages(
    client: &BugzillaClient,
    params: &SearchParams,
    progress: Option<ProgressFormat>,
    w: &mut Writers<'_>,
) -> Result<Vec<Bug>> {
    fetch_all_pages_with_cap(client, params, MAX_PAGES, progress, w).await
}

async fn fetch_all_pages_with_cap(
    client: &BugzillaClient,
    params: &SearchParams,
    max_pages: u32,
    progress: Option<ProgressFormat>,
    w: &mut Writers<'_>,
) -> Result<Vec<Bug>> {
    if params.limit.is_none_or(|limit| limit == 0) {
        // No window: one unbounded request returns everything. There is no
        // multi-page sequence to report; the caller emits the terminal `done`.
        return client.search_bugs(params).await;
    }
    let mut all = Vec::new();
    walk_pages(client, params, max_pages, Read::Ordinary, |page, batch| {
        all.extend(batch);
        crate::output::progress::page_event(progress, w.err, page, all.len());
        Ok(())
    })
    .await?;
    Ok(all)
}

enum Read {
    Ordinary,
    Snapshot,
}

pub(crate) async fn snapshot_pages(
    client: &BugzillaClient,
    params: &SearchParams,
    mut collect: impl FnMut(Vec<Bug>) -> Result<()>,
) -> Result<()> {
    walk_pages(client, params, MAX_PAGES, Read::Snapshot, |_, batch| {
        collect(batch)
    })
    .await
}

async fn walk_pages(
    client: &BugzillaClient,
    params: &SearchParams,
    max_pages: u32,
    read: Read,
    mut collect: impl FnMut(u32, Vec<Bug>) -> Result<()>,
) -> Result<()> {
    let mut search = client.begin_bug_search(params);
    let mut p = params.clone();
    let mut offset = params.offset.unwrap_or(0);
    for page in 1..=max_pages {
        p.offset = Some(offset);
        let batch = match read {
            Read::Ordinary => search.execute(&p).await?,
            Read::Snapshot => search.complete_page(&p).await?,
        };
        let received = batch.len();
        collect(page, batch)?;
        if received == 0 {
            return Ok(());
        }
        let received = u32::try_from(received).map_err(|_| {
            BzrError::input("a search page is too large to calculate the next offset".into())
        })?;
        offset = checked_next_offset(offset, received)?;
    }
    let action = match read {
        Read::Ordinary => "--paginate",
        Read::Snapshot => "query scan",
    };
    Err(BzrError::input(format!(
        "{action} stopped at the {max_pages}-page safety cap before reaching an empty page; \
         the server may be ignoring offset, so results would be incomplete"
    )))
}

/// Report observed truncation without mixing notices into NDJSON records.
pub(crate) fn write_truncation_note(
    page: &Page,
    metadata: &ResultMetadata,
    format: OutputFormat,
    w: &mut Writers<'_>,
) {
    if !metadata.truncated() {
        return;
    }
    if format == OutputFormat::Ndjson {
        crate::output::progress::truncated_event(metadata, w.err);
        return;
    }
    let (next, retained_offset, paginate) = match metadata {
        ResultMetadata::Search(window) => (
            window.next_offset,
            window.offset > 0,
            "use --paginate from the start for all matches \
             (remove --offset and any saved or URL offset)",
        ),
        ResultMetadata::Categories { .. } | ResultMetadata::Links { .. } => {
            (None, false, "use --paginate for all")
        }
    };
    let continuation = next.map_or_else(
        || format!("{paginate}."),
        |next| format!("{paginate}, or --offset {next} for the next page."),
    );
    let prefix = if next.is_some() && !retained_offset {
        "Showing first"
    } else {
        "Showing"
    };
    let availability = if matches!(metadata, ResultMetadata::Categories { .. }) {
        "one or more categories have additional rows"
    } else {
        "more available"
    };
    let msg = format!(
        "{prefix} {} result(s); {availability} — {continuation}",
        page.bugs.len()
    );
    match format {
        OutputFormat::Table => {
            let _ = writeln!(w.out, "{msg}");
        }
        OutputFormat::Json => {
            let _ = writeln!(w.err, "{msg}");
        }
        OutputFormat::Ndjson => {}
    }
}

#[cfg(test)]
#[path = "paging_tests.rs"]
mod tests;

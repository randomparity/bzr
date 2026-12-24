//! Records and compares GitHub workflow durations; see `docs/dev/ci-timing.md`.

mod comparison;
mod github;
mod record;
mod report;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::PathBuf;

use anyhow::{Context as _, Result};

use crate::test_runtime::{comparison::Outcome, fresh_output};

#[derive(clap::Args)]
pub struct Args {
    /// Directory with `run-ID-ATTEMPT.json` and `jobs-ID-ATTEMPT.json` payloads.
    #[arg(long)]
    api: PathBuf,
    /// Earlier JSONL records; read only.
    #[arg(long)]
    history: Option<PathBuf>,
    /// Fresh JSONL output path for runs that history lacks.
    #[arg(long)]
    jsonl: PathBuf,
    /// Fresh Markdown output path.
    #[arg(long)]
    markdown: PathBuf,
}

pub fn execute(args: &Args) -> u8 {
    match record_new_runs(args) {
        Ok(Outcome::Clean) => 0,
        Ok(Outcome::Warning) => 1,
        Ok(Outcome::Error) => 2,
        Err(error) => {
            eprintln!("ci-timing: {error:#}");
            2
        }
    }
}

fn record_new_runs(args: &Args) -> Result<Outcome> {
    let history = match &args.history {
        Some(path) => {
            let text = std::fs::read_to_string(path).context("read CI history")?;
            record::read_history(&text)?
        }
        None => Vec::new(),
    };
    let known: BTreeSet<_> = history.iter().map(record::RunRecord::key).collect();
    let mut new = github::load(&args.api)?;
    new.retain(|run| !known.contains(&run.key()));
    new.sort_by_key(record::RunRecord::order);

    let reports = comparison::compare(&new, &history);
    let mut lines = Vec::new();
    for run in &new {
        serde_json::to_writer(&mut lines, run).context("encode CI record")?;
        lines.push(b'\n');
    }
    fresh_output(&args.jsonl)?
        .write_all(&lines)
        .context("write CI records")?;
    fresh_output(&args.markdown)?
        .write_all(report::markdown(&reports).as_bytes())
        .context("write CI report")?;
    Ok(comparison::outcome(&reports))
}

#[cfg(test)]
mod test_helpers;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

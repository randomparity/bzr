use std::path::Path;

use anyhow::{ensure, Context as _, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::record::{Commit, Conclusion, Job, RunRecord, Step, Workflow, SCHEMA_VERSION};

// GitHub adds fields over time, so these payload types ignore unknown ones.
#[derive(Deserialize)]
struct ApiRun {
    id: u64,
    run_attempt: u32,
    path: Workflow,
    event: String,
    #[serde(deserialize_with = "Option::deserialize")]
    head_branch: Option<String>,
    head_sha: Commit,
    status: String,
    conclusion: Conclusion,
    run_started_at: Timestamp,
}

#[derive(Deserialize)]
struct JobPage {
    total_count: usize,
    jobs: Vec<ApiJob>,
}

#[derive(Deserialize)]
struct ApiJob {
    name: String,
    labels: Vec<String>,
    #[serde(flatten)]
    interval: Interval,
    steps: Vec<ApiStep>,
}

#[derive(Deserialize)]
struct ApiStep {
    name: String,
    #[serde(flatten)]
    interval: Interval,
}

#[derive(Deserialize)]
struct Interval {
    #[serde(deserialize_with = "Option::deserialize")]
    conclusion: Option<Conclusion>,
    #[serde(deserialize_with = "Option::deserialize")]
    started_at: Option<Timestamp>,
    #[serde(deserialize_with = "Option::deserialize")]
    completed_at: Option<Timestamp>,
}

impl Interval {
    fn seconds(&self) -> Option<u32> {
        let elapsed = self
            .completed_at
            .as_ref()?
            .0
            .checked_sub(self.started_at.as_ref()?.0)?;
        u32::try_from(elapsed).ok()
    }
}

/// Seconds since 1970, read from GitHub's `YYYY-MM-DDTHH:MM:SSZ`.
#[derive(Deserialize)]
#[serde(try_from = "String")]
struct Timestamp(u64);

impl TryFrom<String> for Timestamp {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        epoch_seconds(&value)
            .map(Self)
            .ok_or_else(|| format!("timestamp {value:?} is not YYYY-MM-DDTHH:MM:SSZ"))
    }
}

fn epoch_seconds(text: &str) -> Option<u64> {
    let pattern = b"0000-00-00T00:00:00Z";
    let matches = text.len() == pattern.len()
        && text.bytes().zip(pattern).all(|(byte, expected)| {
            if *expected == b'0' {
                byte.is_ascii_digit()
            } else {
                byte == *expected
            }
        });
    if !matches {
        return None;
    }
    let part = |start: usize, end: usize| text[start..end].parse::<u64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let (hour, minute, second) = (part(11, 13)?, part(14, 16)?, part(17, 19)?);
    let valid = year >= 1970
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    if !valid {
        return None;
    }
    // Counting years from March puts the leap day last.
    let (y, m) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1 - 719_468;
    Some(((days * 24 + hour) * 60 + minute) * 60 + second)
}

/// Reads every `run-<key>.json` in `dir` together with its `jobs-<key>.json`.
pub fn load(dir: &Path) -> Result<Vec<RunRecord>> {
    let mut keys = Vec::new();
    for entry in std::fs::read_dir(dir).context("read the GitHub payload directory")? {
        let name = entry?.file_name();
        let key = name
            .to_str()
            .and_then(|name| name.strip_prefix("run-")?.strip_suffix(".json"));
        keys.extend(key.map(str::to_owned));
    }
    ensure!(
        !keys.is_empty(),
        "no GitHub run payloads; fetch the latest runs first"
    );
    keys.iter()
        .map(|key| {
            let run = read(&dir.join(format!("run-{key}.json")))?;
            let page = read(&dir.join(format!("jobs-{key}.json")))?;
            convert(run, page).with_context(|| format!("GitHub run {key}"))
        })
        .collect()
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let text = std::fs::read(path).with_context(|| format!("read GitHub payload {name}"))?;
    serde_json::from_slice(&text).with_context(|| format!("invalid GitHub payload {name}"))
}

fn convert(run: ApiRun, page: JobPage) -> Result<RunRecord> {
    let event = match run.path {
        Workflow::Ci => "push",
        Workflow::Functional => "schedule",
    };
    ensure!(
        run.status == "completed"
            && run.event == event
            && run.head_branch.as_deref() == Some("main"),
        "expected a completed {event} run on main"
    );
    ensure!(
        page.jobs.len() == page.total_count,
        "incomplete jobs page: {} of {}",
        page.jobs.len(),
        page.total_count
    );
    Ok(RunRecord {
        schema_version: SCHEMA_VERSION,
        workflow: run.path,
        run_id: run.id,
        attempt: run.run_attempt,
        commit: run.head_sha,
        started_at: run.run_started_at.0,
        conclusion: run.conclusion,
        jobs: page.jobs.into_iter().map(job).collect(),
    })
}

fn job(job: ApiJob) -> Job {
    Job {
        name: job.name,
        labels: job.labels,
        conclusion: job.interval.conclusion,
        seconds: job.interval.seconds(),
        steps: job
            .steps
            .into_iter()
            .map(|step| Step {
                seconds: step.interval.seconds(),
                name: step.name,
                conclusion: step.interval.conclusion,
            })
            .collect(),
    }
}

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;

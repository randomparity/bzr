use std::collections::BTreeSet;

use anyhow::{ensure, Context as _, Result};
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Workflow {
    #[serde(rename = ".github/workflows/ci.yml")]
    Ci,
    #[serde(rename = ".github/workflows/functional-tests.yml")]
    Functional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conclusion {
    Success,
    Failure,
    Neutral,
    Cancelled,
    Skipped,
    TimedOut,
    ActionRequired,
    Stale,
    StartupFailure,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Commit(String);

impl TryFrom<String> for Commit {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.trim().is_empty() {
            return Err("blank commit identifier");
        }
        Ok(Self(value))
    }
}

impl std::fmt::Display for Commit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// One completed attempt of a tracked GitHub workflow run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    pub schema_version: u32,
    pub workflow: Workflow,
    pub run_id: u64,
    pub attempt: u32,
    pub commit: Commit,
    /// Start of this attempt in seconds since 1970.
    pub started_at: u64,
    pub conclusion: Conclusion,
    pub jobs: Vec<Job>,
}

// `deserialize_with` makes a nullable field mandatory: serde otherwise reads a missing one as null.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub name: String,
    pub labels: Vec<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub conclusion: Option<Conclusion>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub seconds: Option<u32>,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub conclusion: Option<Conclusion>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub seconds: Option<u32>,
}

impl RunRecord {
    pub fn key(&self) -> (u64, u32) {
        (self.run_id, self.attempt)
    }

    /// Orders runs by start time; the key separates runs that started together.
    pub fn order(&self) -> (u64, (u64, u32)) {
        (self.started_at, self.key())
    }
}

pub fn read_history(text: &str) -> Result<Vec<RunRecord>> {
    let mut keys = BTreeSet::new();
    text.lines()
        .enumerate()
        .map(|(index, line)| {
            let run: RunRecord = serde_json::from_str(line)
                .with_context(|| format!("invalid CI history at line {}", index + 1))?;
            ensure!(
                run.schema_version == SCHEMA_VERSION,
                "unsupported CI history schema {} at line {}",
                run.schema_version,
                index + 1
            );
            ensure!(
                keys.insert(run.key()),
                "CI history repeats run {} attempt {} at line {}",
                run.run_id,
                run.attempt,
                index + 1
            );
            Ok(run)
        })
        .collect()
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;

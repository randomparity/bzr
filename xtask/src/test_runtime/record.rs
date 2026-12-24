use std::collections::BTreeSet;

use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub passed: u64,
    pub failed: u64,
    pub ignored: u64,
    pub measured: u64,
    pub filtered: u64,
}

impl Counts {
    pub fn total(&self) -> Result<u64> {
        self.passed
            .checked_add(self.ignored)
            .and_then(|total| total.checked_add(self.filtered))
            .ok_or_else(|| anyhow::anyhow!("test counts overflow; recollect the run"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub label: String,
    pub os: String,
    pub arch: String,
    pub rustc: String,
    pub cargo: String,
    pub threads: usize,
    pub runs: usize,
    pub policy: String,
    pub steering_sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub counts: Counts,
    pub seconds: Vec<f64>,
    pub median_seconds: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocTarget {
    pub id: String,
    pub counts: Counts,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub schema_version: u32,
    pub timestamp_ms: u64,
    pub commit: String,
    pub context: Context,
    #[serde(deserialize_with = "Option::deserialize")]
    pub build_seconds: Option<f64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub doctest_check_seconds: Option<f64>,
    pub targets: Vec<Target>,
    pub doctests: Vec<DocTarget>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub failure: Option<String>,
}

pub fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        sorted[middle - 1] / 2.0 + sorted[middle] / 2.0
    } else {
        sorted[middle]
    }
}

impl Run {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema_version == 1,
            "unsupported runtime schema; recollect with this tool"
        );
        ensure!(
            self.timestamp_ms > 0 && !self.commit.trim().is_empty(),
            "missing run identity"
        );
        ensure!(
            self.context.runs > 0 && self.context.threads > 0,
            "invalid measurement policy"
        );
        ensure!(
            !self.context.label.trim().is_empty(),
            "missing comparison context label"
        );
        ensure!(
            [
                &self.context.os,
                &self.context.arch,
                &self.context.rustc,
                &self.context.cargo,
                &self.context.policy,
                &self.context.steering_sha256,
            ]
            .iter()
            .all(|value| !value.trim().is_empty()),
            "missing comparison metadata; recollect the run"
        );
        for seconds in [self.build_seconds, self.doctest_check_seconds]
            .into_iter()
            .flatten()
        {
            ensure!(
                seconds.is_finite() && seconds >= 0.0,
                "invalid phase duration"
            );
        }
        if self.failure.is_none() {
            ensure!(
                self.build_seconds.is_some() && self.doctest_check_seconds.is_some(),
                "successful run lacks build/doctest coverage"
            );
            ensure!(
                !self.targets.is_empty(),
                "successful run has no executable targets"
            );
        }
        let mut ids = BTreeSet::new();
        for target in &self.targets {
            validate_identity(&target.id, false, &mut ids)?;
            validate_counts(&target.counts)?;
            ensure!(
                target.seconds.len() == self.context.runs,
                "wrong sample count"
            );
            ensure!(
                target.seconds.iter().all(|s| s.is_finite() && *s >= 0.0),
                "invalid sample duration"
            );
            let expected = median(&target.seconds);
            // Decimal parsing and the even-sample average can round independently.
            let tolerance = 4.0 * f64::EPSILON * expected.max(1.0);
            ensure!(
                target.median_seconds.is_finite()
                    && target.median_seconds >= 0.0
                    && (target.median_seconds - expected).abs() <= tolerance,
                "incorrect sample median"
            );
        }
        for target in &self.doctests {
            validate_identity(&target.id, true, &mut ids)?;
            validate_counts(&target.counts)?;
        }
        Ok(())
    }
}

fn validate_identity(id: &str, doctest: bool, ids: &mut BTreeSet<String>) -> Result<()> {
    let parts: Vec<_> = id.splitn(3, ':').collect();
    ensure!(
        parts.len() == 3 && !parts[0].is_empty() && !parts[2].is_empty(),
        "invalid target identity; recollect the run"
    );
    let valid_kind = if doctest {
        parts[1] == "doc"
    } else {
        parts[1]
            .split('+')
            .any(|kind| ["lib", "bin", "test"].contains(&kind))
    };
    ensure!(
        valid_kind && ids.insert(id.to_owned()),
        "duplicate or wrong-category target identity; recollect the run"
    );
    Ok(())
}

fn validate_counts(counts: &Counts) -> Result<()> {
    ensure!(
        counts.failed == 0,
        "successful target contains failed tests"
    );
    counts.total()?;
    Ok(())
}

pub fn validate_history(history: &[Run], before: u64) -> Result<()> {
    let mut previous = 0;
    for run in history {
        run.validate()?;
        ensure!(
            run.timestamp_ms > previous && run.timestamp_ms < before,
            "history must precede current in strictly increasing timestamp order"
        );
        previous = run.timestamp_ms;
    }
    Ok(())
}

pub fn read_jsonl(text: &str) -> Result<Vec<Run>> {
    let mut runs = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let shape: serde_json::Value = serde_json::from_str(line).map_err(|_| {
            anyhow::anyhow!(
                "invalid runtime JSONL at line {}; recollect input",
                index + 1
            )
        })?;
        ensure!(
            object_shapes(&shape),
            "runtime JSONL at line {} requires named objects; recollect input",
            index + 1
        );
        // Decode the original text so duplicate fields remain errors after shape inspection.
        let run: Run = serde_json::from_str(line).map_err(|_| {
            anyhow::anyhow!(
                "invalid runtime JSONL at line {}; recollect input",
                index + 1
            )
        })?;
        run.validate()?;
        if let Some(previous) = runs.last() {
            let previous: &Run = previous;
            ensure!(
                run.timestamp_ms > previous.timestamp_ms,
                "history timestamps must increase strictly"
            );
        }
        runs.push(run);
    }
    if runs.is_empty() {
        bail!("empty runtime JSONL; supply a complete run");
    }
    Ok(runs)
}

fn object_shapes(value: &serde_json::Value) -> bool {
    if !value.is_object() || !value["context"].is_object() {
        return false;
    }
    for field in ["targets", "doctests"] {
        let Some(targets) = value[field].as_array() else {
            return false;
        };
        if targets
            .iter()
            .any(|target| !target.is_object() || !target["counts"].is_object())
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "comparison_tests.rs"]
mod tests;
use std::collections::BTreeMap;

use anyhow::Result;

use super::record::{median, validate_history, Counts, Run, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Clean,
    Warning,
    Error,
}

pub struct Row {
    pub id: String,
    pub seconds: f64,
    pub baseline: Option<f64>,
    pub mad: Option<f64>,
    pub threshold: Option<f64>,
    pub counts: Counts,
}

pub struct Summary {
    pub outcome: Outcome,
    pub rows: Vec<Row>,
    pub messages: Vec<String>,
}

impl Summary {
    fn note(&mut self, level: Outcome, message: String) {
        self.outcome = self.outcome.max(level);
        self.messages.push(message);
    }
}

pub fn compare(current: &Run, history: &[Run]) -> Result<Summary> {
    current.validate()?;
    validate_history(history, current.timestamp_ms)?;
    let mut result = Summary {
        outcome: Outcome::Clean,
        rows: Vec::new(),
        messages: Vec::new(),
    };
    if let Some(failure) = &current.failure {
        for target in &current.targets {
            let (row, _) = analyze_target(target, &[], 0);
            result.rows.push(row);
        }
        result.note(
            Outcome::Error,
            format!("current measurement failed: {failure}"),
        );
        return Ok(result);
    }
    let compatible: Vec<_> = history
        .iter()
        .filter(|run| run.context == current.context && run.failure.is_none())
        .collect();
    let excluded = history.iter().filter(|run| run.failure.is_some()).count();
    if excluded > 0 {
        result
            .messages
            .push(format!("excluded {excluded} failed history runs"));
    }
    if let Some(previous) = compatible.last() {
        coverage(current, previous, &mut result)?;
    }
    replay_timings(current, compatible, &mut result)?;
    Ok(result)
}

fn replay_timings(current: &Run, compatible: Vec<&Run>, result: &mut Summary) -> Result<()> {
    let mut states = BTreeMap::new();
    let mut seen: Vec<&Run> = Vec::new();
    for run in compatible.into_iter().chain(std::iter::once(current)) {
        states.retain(|id, _| run.targets.iter().any(|target| &target.id == id));
        for target in &run.targets {
            let values = prior_values(target, &seen)?;
            let dropped = preceding_count_drop(target, &seen)?;
            let old = if dropped {
                0
            } else {
                states.get(&target.id).copied().unwrap_or(0_i8)
            };
            let (row, mut next) = analyze_target(target, &values, old);
            if dropped && next < 0 {
                next = 0;
            }
            states.insert(target.id.clone(), next);
            if std::ptr::eq(run, current) {
                record_current_row(row, values.len(), old, next, result);
            }
        }
        seen.push(run);
    }
    Ok(())
}

fn preceding_count_drop(target: &Target, history: &[&Run]) -> Result<bool> {
    let Some(previous) = history
        .last()
        .and_then(|run| run.targets.iter().find(|prior| prior.id == target.id))
    else {
        return Ok(false);
    };
    Ok(target.counts.passed < previous.counts.passed
        || target.counts.total()? < previous.counts.total()?)
}

fn prior_values(target: &Target, history: &[&Run]) -> Result<Vec<f64>> {
    let total = target.counts.total()?;
    let mut values = Vec::new();
    for run in history.iter().rev() {
        if let Some(prior) = run.targets.iter().find(|prior| prior.id == target.id) {
            if prior.counts.passed <= target.counts.passed && prior.counts.total()? <= total {
                values.push(prior.median_seconds);
            }
        }
        if values.len() == 10 {
            break;
        }
    }
    Ok(values)
}

fn analyze_target(target: &Target, values: &[f64], previous: i8) -> (Row, i8) {
    let mut row = Row {
        id: target.id.clone(),
        seconds: target.median_seconds,
        baseline: None,
        mad: None,
        threshold: None,
        counts: target.counts.clone(),
    };
    if values.len() < 5 {
        return (row, 0);
    }
    let baseline = median(values);
    let deviations: Vec<_> = values.iter().map(|v| (v - baseline).abs()).collect();
    let mad = median(&deviations);
    let threshold = (baseline * 0.1).max(0.1).max(3.0 * 1.4826 * mad);
    let next = direction(target.median_seconds, baseline, threshold, previous);
    row.baseline = Some(baseline);
    row.mad = Some(mad);
    row.threshold = Some(threshold);
    (row, next)
}

fn record_current_row(row: Row, observations: usize, previous: i8, next: i8, result: &mut Summary) {
    if row.baseline.is_none() {
        result.note(
            Outcome::Warning,
            format!("{}: warmup ({observations}/5 prior samples)", row.id),
        );
    } else if next != 0 {
        let (level, description) = if next > 0 && previous > 0 {
            (Outcome::Error, "repeated slowdown")
        } else if next > 0 {
            (Outcome::Warning, "slowdown")
        } else {
            (Outcome::Warning, "speedup")
        };
        result.note(level, format!("{}: {description}", row.id));
    }
    result.rows.push(row);
}

fn direction(seconds: f64, baseline: f64, threshold: f64, previous: i8) -> i8 {
    let delta = seconds - baseline;
    // Subtraction can round decimal equality below the entry or hold boundary.
    let tolerance = 4.0 * f64::EPSILON * seconds.max(baseline);
    if delta + tolerance >= threshold || (previous > 0 && delta + tolerance >= threshold / 2.0) {
        1
    } else if -delta + tolerance >= threshold
        || (previous < 0 && -delta + tolerance >= threshold / 2.0)
    {
        -1
    } else {
        0
    }
}

fn coverage(current: &Run, previous: &Run, result: &mut Summary) -> Result<()> {
    let current_counts: BTreeMap<_, _> = current
        .targets
        .iter()
        .map(|t| (&t.id, &t.counts))
        .chain(current.doctests.iter().map(|t| (&t.id, &t.counts)))
        .collect();
    for (id, counts) in previous
        .targets
        .iter()
        .map(|t| (&t.id, &t.counts))
        .chain(previous.doctests.iter().map(|t| (&t.id, &t.counts)))
    {
        if let Some(now) = current_counts.get(id) {
            if now.passed < counts.passed || now.total()? < counts.total()? {
                result.note(Outcome::Error, format!("{id}: test count dropped"));
            }
        } else {
            result.note(Outcome::Error, format!("{id}: target missing"));
        }
    }
    for (id, _) in current_counts {
        let existed = previous.targets.iter().any(|t| &t.id == id)
            || previous.doctests.iter().any(|t| &t.id == id);
        if !existed {
            result.note(Outcome::Warning, format!("{id}: new target"));
        }
    }
    Ok(())
}

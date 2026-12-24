use crate::test_runtime::comparison::Outcome;
use crate::test_runtime::record::median;

use super::record::{Conclusion, Job, RunRecord};

const MIN_SAMPLES: usize = 5;
const MAX_SAMPLES: usize = 14;

pub struct Row {
    pub series: String,
    pub conclusion: Option<Conclusion>,
    pub seconds: Option<u32>,
    pub baseline: Option<f64>,
    pub level: Outcome,
}

pub struct RunReport<'a> {
    pub run: &'a RunRecord,
    pub rows: Vec<Row>,
}

/// Compares each new run with earlier successful runs of its workflow, old and new.
pub fn compare<'a>(new: &'a [RunRecord], history: &[RunRecord]) -> Vec<RunReport<'a>> {
    let mut earlier: Vec<_> = history
        .iter()
        .chain(new)
        .filter(|run| run.conclusion == Conclusion::Success)
        .collect();
    earlier.sort_by_key(|run| std::cmp::Reverse(run.order()));
    let mut ordered: Vec<_> = new.iter().collect();
    ordered.sort_by_key(|run| (run.workflow, run.order()));
    ordered
        .into_iter()
        .map(|run| {
            let priors: Vec<_> = earlier
                .iter()
                .copied()
                .filter(|prior| prior.workflow == run.workflow && prior.order() < run.order())
                .collect();
            RunReport {
                run,
                rows: run
                    .jobs
                    .iter()
                    .flat_map(|job| rows(run, job, &priors))
                    .collect(),
            }
        })
        .collect()
}

pub fn outcome(reports: &[RunReport]) -> Outcome {
    reports
        .iter()
        .flat_map(|report| &report.rows)
        .map(|row| row.level)
        .max()
        .unwrap_or(Outcome::Clean)
}

/// Every job has a row; a step has one only when it alerts.
fn rows(run: &RunRecord, job: &Job, priors: &[&RunRecord]) -> Vec<Row> {
    let compared = |step: Option<&str>| {
        if run.conclusion != Conclusion::Success {
            return (None, Outcome::Clean);
        }
        let baseline = baseline(priors, job, step);
        let level = sample(run, job, step)
            .zip(baseline)
            .map_or(Outcome::Clean, |(seconds, baseline)| {
                level(seconds, baseline)
            });
        (baseline, level)
    };
    let (baseline, level) = compared(None);
    let mut rows = vec![Row {
        series: job.name.clone(),
        conclusion: job.conclusion,
        seconds: job.seconds,
        baseline,
        level,
    }];
    for step in &job.steps {
        let (baseline, level) = compared(Some(&step.name));
        if level > Outcome::Clean {
            rows.push(Row {
                series: format!("{} / {}", job.name, step.name),
                conclusion: step.conclusion,
                seconds: step.seconds,
                baseline,
                level,
            });
        }
    }
    rows
}

fn baseline(priors: &[&RunRecord], job: &Job, step: Option<&str>) -> Option<f64> {
    let samples: Vec<_> = priors
        .iter()
        .filter_map(|run| sample(run, job, step))
        .take(MAX_SAMPLES)
        .map(f64::from)
        .collect();
    (samples.len() >= MIN_SAMPLES).then(|| median(&samples))
}

/// The duration in `run` of the series that `series` and `step` name, if it succeeded.
fn sample(run: &RunRecord, series: &Job, step: Option<&str>) -> Option<u32> {
    let job = run
        .jobs
        .iter()
        .find(|job| job.name == series.name && job.labels == series.labels)?;
    let (conclusion, seconds) = match step {
        None => (job.conclusion, job.seconds),
        Some(name) => {
            let step = job.steps.iter().find(|step| step.name == name)?;
            (step.conclusion, step.seconds)
        }
    };
    seconds.filter(|_| conclusion == Some(Conclusion::Success))
}

fn level(seconds: u32, baseline: f64) -> Outcome {
    let change = (f64::from(seconds) - baseline).abs();
    if change > 60.0 && change > 0.5 * baseline {
        Outcome::Error
    } else if change > 30.0 && change > 0.25 * baseline {
        Outcome::Warning
    } else {
        Outcome::Clean
    }
}

#[cfg(test)]
#[path = "comparison_tests.rs"]
mod tests;

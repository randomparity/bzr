use super::{compare, level, outcome, RunReport};
use crate::ci_timing::record::{Conclusion, RunRecord, Workflow};
use crate::ci_timing::test_helpers::run;
use crate::test_runtime::comparison::Outcome;

fn history(count: u64, seconds: u32) -> Vec<RunRecord> {
    (1..=count).map(|id| run(id, seconds)).collect()
}

fn baseline(reports: &[RunReport]) -> Option<f64> {
    reports[0].rows[0].baseline
}

#[test]
fn ci_timing_limits_need_both_parts_in_both_directions() {
    for (baseline, seconds, expected) in [
        (100.0, 130, Outcome::Clean),
        (100.0, 131, Outcome::Warning),
        (100.0, 160, Outcome::Warning),
        (100.0, 161, Outcome::Error),
        (100.0, 70, Outcome::Clean),
        (100.0, 69, Outcome::Warning),
        (100.0, 40, Outcome::Warning),
        (100.0, 39, Outcome::Error),
        (1000.0, 1250, Outcome::Clean),
        (1000.0, 1251, Outcome::Warning),
        (1000.0, 1500, Outcome::Warning),
        (1000.0, 1501, Outcome::Error),
        (20.0, 45, Outcome::Clean),
    ] {
        assert_eq!(
            level(seconds, baseline),
            expected,
            "{baseline} -> {seconds}"
        );
    }
}

#[test]
fn ci_timing_baseline_uses_five_to_fourteen_successful_samples() {
    let new = [run(100, 400)];
    let few = compare(&new, &history(4, 100));
    assert_eq!((baseline(&few), outcome(&few)), (None, Outcome::Clean));
    let enough = compare(&new, &history(5, 100));
    assert_eq!(baseline(&enough), Some(100.0));
    assert_eq!(outcome(&enough), Outcome::Error);

    // The 14 newest samples are half 200 s and half 100 s, so a 13th or 15th moves the median.
    // Newer failed runs and failed jobs do not count.
    let mut runs = history(15, 900);
    for id in 20..34 {
        runs.push(run(id, if id < 27 { 200 } else { 100 }));
        let mut failed_run = run(id + 20, 900);
        failed_run.conclusion = Conclusion::Failure;
        runs.push(failed_run);
        let mut failed_job = run(id + 40, 900);
        failed_job.jobs[0].conclusion = Some(Conclusion::Failure);
        runs.push(failed_job);
    }
    runs.reverse();
    assert_eq!(baseline(&compare(&new, &runs)), Some(150.0));
}

#[test]
fn ci_timing_compares_new_runs_only_with_earlier_ones() {
    let mut new = history(6, 100);
    new[5] = run(6, 200);
    new.reverse();
    let reports = compare(&new, &[]);
    let ids: Vec<_> = reports.iter().map(|report| report.run.run_id).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6]);
    assert!(reports[4].rows[0].baseline.is_none());
    assert_eq!(reports[5].rows[0].baseline, Some(100.0));
    assert_eq!(baseline(&compare(&[run(3, 100)], &history(9, 100))), None);
}

#[test]
fn ci_timing_separates_series() {
    let changes: [fn(&mut RunRecord); 3] = [
        |run| run.workflow = Workflow::Functional,
        |run| run.jobs[0].labels = vec!["macos-15".into()],
        |run| run.jobs[0].name = "Clippy".into(),
    ];
    for change in changes {
        let mut other = run(100, 400);
        change(&mut other);
        assert_eq!(baseline(&compare(&[other], &history(5, 100))), None);
    }
}

#[test]
fn ci_timing_step_has_its_own_series() {
    let mut new = run(100, 100);
    new.jobs[0].steps[0].seconds = Some(135);
    let new = [new];
    let reports = compare(&new, &history(5, 100));
    let rows: Vec<_> = reports[0]
        .rows
        .iter()
        .map(|row| (row.series.as_str(), row.level))
        .collect();
    assert_eq!(
        rows,
        [
            ("Test", Outcome::Clean),
            ("Test / Run tests", Outcome::Warning)
        ]
    );
}

#[test]
fn ci_timing_failed_run_is_shown_without_comparison() {
    let mut failed = run(100, 400);
    failed.conclusion = Conclusion::Failure;
    let new = [failed];
    let reports = compare(&new, &history(5, 100));
    assert_eq!(
        (baseline(&reports), outcome(&reports)),
        (None, Outcome::Clean)
    );
    assert_eq!(reports[0].rows[0].seconds, Some(400));
}

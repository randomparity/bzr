use super::markdown;
use crate::ci_timing::comparison::compare;
use crate::ci_timing::record::Conclusion;
use crate::ci_timing::test_helpers::run;

#[test]
fn ci_timing_report_lists_jobs_and_alerting_steps() {
    let history: Vec<_> = (1..=5).map(|id| run(id, 100)).collect();
    let new = [run(6, 161)];
    let report = markdown(&compare(&new, &history));
    assert!(report.starts_with("# CI timing: Error\n"));
    assert!(report.contains("### Run 6 attempt 1: Success"));
    assert!(report.contains("| Test | Success | 161 s | 100 s | +61 s | Error |"));
    assert!(report.contains("| Test / Run tests | Success | 161 s | 100 s | +61 s | Error |"));
    assert!(report.contains("## Scheduled functional tests\n\nNo new runs."));
}

#[test]
fn ci_timing_report_shows_failed_runs_and_escapes_names() {
    let mut failed = run(6, 161);
    failed.conclusion = Conclusion::Failure;
    failed.jobs[0].name = "a|<b>\n[c](d)".into();
    failed.jobs[0].conclusion = None;
    failed.jobs[0].seconds = None;
    let report = markdown(&compare(&[failed], &[]));
    assert!(report.starts_with("# CI timing: Clean\n"));
    assert!(report.contains("### Run 6 attempt 1: Failure"));
    let name = "a&#124;&lt;b&gt; &#91;c&#93;&#40;d&#41;";
    assert!(report.contains(&format!("| {name} | — | — | — | — |  |")));
}

#![expect(clippy::unwrap_used)]

use super::markdown;
use crate::test_runtime::{
    comparison::{compare, Outcome},
    test_helpers::run,
};

#[test]
fn test_runtime_report_escapes_table_content_and_separates_phases() {
    let mut record = run(6, 1.0);
    record.context.label = "machine|<script>\nrow".into();
    let summary = compare(&record, &[]).unwrap();
    let report = markdown(&record, &summary);
    assert!(report.contains("&lt;script&gt;"));
    assert!(!report.contains("machine|"));
    assert!(report.contains("Build"));
    assert!(report.contains("Delta"));
    assert!(report.contains("Doctest compilation + execution"));
    assert!(report.contains("10 / 1 / 0"));
}

#[test]
fn test_runtime_failed_late_phase_retains_completed_rows_without_baselines() {
    let history: Vec<_> = (1..=5).map(|timestamp| run(timestamp, 1.0)).collect();
    let mut record = run(6, 10.0);
    let alerting = compare(&record, &history).unwrap();
    assert!(alerting.rows[0].baseline.is_some());
    assert!(markdown(&record, &alerting).contains("slowdown"));

    record.failure = Some("doctest coverage failed".into());
    let summary = compare(&record, &history).unwrap();
    assert_eq!(summary.outcome, Outcome::Error);
    assert_eq!(summary.rows.len(), 1);
    assert!(summary.rows[0].baseline.is_none());
    assert!(summary.rows[0].mad.is_none());
    assert!(summary.rows[0].threshold.is_none());
    let report = markdown(&record, &summary);
    assert!(report.contains("| bzr:lib:bzr | 10.000000s | — | — | — | — | 10 / 1 / 0 |"));
    assert!(report.contains("doctest coverage failed"));
    for absent in ["warmup", "slowdown", "speedup"] {
        assert!(!report.contains(absent), "failed run reports {absent}");
    }
}

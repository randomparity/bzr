#![expect(clippy::unwrap_used)]

use super::markdown;
use crate::test_runtime::{comparison::compare, test_helpers::run};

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

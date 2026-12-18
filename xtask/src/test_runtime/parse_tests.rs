#![expect(clippy::unwrap_used)]

use super::{artifacts, doctests, inventory, summary};

const SUMMARY: &str = "test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; \
                      3 filtered out; finished in 0.01s";

#[test]
fn test_runtime_summary_counts_and_zero_targets() {
    let counts = summary(SUMMARY).unwrap();
    assert_eq!((counts.passed, counts.ignored, counts.filtered), (2, 1, 3));
    assert_eq!(counts.total().unwrap(), 6);
    assert_eq!(
        summary(&SUMMARY.replace("2 passed", "0 passed"))
            .unwrap()
            .passed,
        0
    );
}

#[test]
fn test_runtime_summary_rejects_missing_duplicate_failed_and_truncated() {
    for text in [
        String::new(),
        format!("{SUMMARY}\n{SUMMARY}"),
        SUMMARY.replace("ok.", "FAILED."),
        SUMMARY.replace("0 failed", "1 failed"),
        SUMMARY.replace("2 passed", "invalid passed"),
        SUMMARY.replace("; finished in 0.01s", ""),
    ] {
        assert!(summary(&text).is_err(), "accepted {text}");
    }
}

pub(crate) const METADATA: &str = r#"{"workspace_root":"/workspace","workspace_members":["pkg"],
 "packages":[{"id":"pkg","name":"sample","manifest_path":"/workspace/Cargo.toml",
 "targets":[{"name":"sample","kind":["lib"],"test":true,"doctest":true}]}]}"#;

const ARTIFACTS: &str = concat!(
    r#"{"reason":"compiler-artifact","package_id":"pkg","#,
    r#""target":{"name":"sample","kind":["lib"]},"#,
    r#""profile":{"test":true},"executable":"/workspace/test"}"#,
    "\n",
    r#"{"reason":"build-finished","success":true}"#,
);

#[test]
fn test_runtime_discovery_requires_complete_unique_build_artifacts() {
    let mut targets = inventory(METADATA).unwrap();
    artifacts(ARTIFACTS, &mut targets).unwrap();
    assert_eq!(targets.targets[0].id, "sample:lib:sample");
    for text in [
        "{}".to_owned(),
        ARTIFACTS.replace("true", "false"),
        format!("{ARTIFACTS}\n{ARTIFACTS}"),
        "not-json".to_owned(),
    ] {
        assert!(artifacts(&text, &mut inventory(METADATA).unwrap()).is_err());
    }
}

#[test]
fn test_runtime_doctests_require_heading_counts_and_complete_inventory() {
    let targets = inventory(METADATA).unwrap();
    let text = format!("   Doc-tests sample\n{SUMMARY}\n");
    assert_eq!(doctests(&text, &targets).unwrap()[0].counts.passed, 2);
    for text in [
        SUMMARY.to_owned(),
        text.replace("sample", "unknown"),
        text.replace("2 passed", "1 failed"),
        format!("{text}\n{text}"),
    ] {
        assert!(doctests(&text, &targets).is_err());
    }
}

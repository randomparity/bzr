#![expect(clippy::unwrap_used)]

use std::path::Path;

use super::test_helpers::{payloads, save};
use super::{execute, Args};

fn args(dir: &Path, history: Option<&str>, output: &str) -> Args {
    Args {
        api: dir.join("api"),
        history: history.map(|name| dir.join(name)),
        jsonl: dir.join(format!("{output}.jsonl")),
        markdown: dir.join(format!("{output}.md")),
    }
}

fn payload_dir(seconds: &[u64]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("api")).unwrap();
    for (id, seconds) in (1..).zip(seconds) {
        save(&dir.path().join("api"), id, &payloads(id, *seconds));
    }
    dir
}

#[test]
fn ci_timing_records_each_run_once() {
    let dir = payload_dir(&[100, 100, 100]);
    let root = dir.path();
    assert_eq!(execute(&args(root, None, "first")), 0);
    let first = std::fs::read_to_string(root.join("first.jsonl")).unwrap();
    assert_eq!(first.lines().count(), 3);

    save(&root.join("api"), 4, &payloads(4, 100));
    assert_eq!(execute(&args(root, Some("first.jsonl"), "second")), 0);
    let second = std::fs::read_to_string(root.join("second.jsonl")).unwrap();
    assert_eq!(second.lines().count(), 1);
    assert!(second.contains("\"run_id\":4"));

    std::fs::write(root.join("all.jsonl"), first + &second).unwrap();
    assert_eq!(execute(&args(root, Some("all.jsonl"), "third")), 0);
    assert_eq!(std::fs::read(root.join("third.jsonl")).unwrap(), b"");
}

#[test]
fn ci_timing_returns_alert_status_and_still_writes_records() {
    for (seconds, status) in [(100, 0), (131, 1), (161, 2)] {
        let dir = payload_dir(&[100, 100, 100, 100, 100, seconds]);
        assert_eq!(execute(&args(dir.path(), None, "out")), status);
        let records = std::fs::read_to_string(dir.path().join("out.jsonl")).unwrap();
        assert_eq!(records.lines().count(), 6);
        assert!(dir.path().join("out.md").is_file());
    }
}

#[test]
fn ci_timing_invalid_input_creates_no_output() {
    let dir = payload_dir(&[100]);
    let root = dir.path();
    std::fs::write(root.join("bad.jsonl"), "{}\n").unwrap();
    assert_eq!(execute(&args(root, Some("bad.jsonl"), "out")), 2);
    assert_eq!(execute(&args(root, Some("absent.jsonl"), "out")), 2);
    std::fs::write(root.join("api/run-2-1.json"), "{}").unwrap();
    assert_eq!(execute(&args(root, None, "out")), 2);
    assert!(!root.join("out.jsonl").exists());
    assert!(!root.join("out.md").exists());
}

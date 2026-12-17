#![expect(clippy::unwrap_used)]

use super::{execute, Action};
use crate::test_runtime::test_helpers::run;

#[test]
fn test_runtime_compare_outcomes_and_output_collisions_preserve_history() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("current.jsonl");
    let history = dir.path().join("history.jsonl");
    let prior = (1..=5)
        .map(|i| serde_json::to_string(&run(i, 1.0)).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&history, &prior).unwrap();
    for (index, (seconds, baseline, code)) in [(1.0, true, 0), (1.0, false, 1), (1.3, true, 1)]
        .into_iter()
        .enumerate()
    {
        std::fs::write(&input, serde_json::to_string(&run(6, seconds)).unwrap()).unwrap();
        let out = dir.path().join(format!("{index}.md"));
        let action = || Action::Compare {
            input: input.clone(),
            history: baseline.then(|| history.clone()),
            markdown: out.clone(),
        };
        assert_eq!(execute(action()), code);
        let before = std::fs::read(&out).unwrap();
        assert_eq!(execute(action()), 2);
        assert_eq!(std::fs::read(&out).unwrap(), before);
    }
    assert_eq!(std::fs::read_to_string(history).unwrap(), prior);
}

#[test]
fn test_runtime_compare_rejects_bad_current_and_failed_records() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.jsonl");
    let mut failed = run(1, 1.0);
    failed.failure = Some("fixture build failure".into());
    for (index, text) in ["bad-json".into(), serde_json::to_string(&failed).unwrap()]
        .into_iter()
        .enumerate()
    {
        std::fs::write(&input, text).unwrap();
        assert_eq!(
            execute(Action::Compare {
                input: input.clone(),
                history: None,
                markdown: dir.path().join(format!("{index}.md"))
            }),
            2
        );
    }
}

#[test]
fn test_runtime_bad_metadata_paths_and_empty_context_fail_before_measurement() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        execute(Action::Collect {
            context: "  ".into(),
            jsonl: dir.path().join("r.jsonl"),
            markdown: dir.path().join("r.md"),
            history: None,
            runs: 1
        }),
        2
    );
    assert_eq!(
        execute(Action::Compare {
            input: dir.path().join("absent"),
            history: None,
            markdown: dir.path().join("r.md")
        }),
        2
    );
    assert!(super::tool_output("__bzr_test_missing_tool_1366__", &[]).is_err());
    assert!(!dir.path().join("r.md").exists());
}

#[test]
fn test_runtime_collection_rejects_future_history_without_creating_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let history = dir.path().join("future.jsonl");
    std::fs::write(
        &history,
        serde_json::to_string(&run(u64::MAX, 1.0)).unwrap(),
    )
    .unwrap();
    let jsonl = dir.path().join("run.jsonl");
    let markdown = dir.path().join("run.md");
    assert_eq!(
        execute(Action::Collect {
            context: "fixture".into(),
            jsonl: jsonl.clone(),
            markdown: markdown.clone(),
            history: Some(history),
            runs: 1
        }),
        2
    );
    assert!(!jsonl.exists());
    assert!(!markdown.exists());
}

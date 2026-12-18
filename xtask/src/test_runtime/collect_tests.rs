#![expect(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::path::Path;

use super::{measure, Invocation, ProcessResult, Runner};
use crate::test_runtime::test_helpers::run;

const METADATA: &str = r#"{"workspace_root":"/workspace","workspace_members":["pkg"],
 "packages":[{"id":"pkg","name":"sample","manifest_path":"/workspace/Cargo.toml",
 "targets":[{"name":"sample","kind":["lib"],"test":true,"doctest":true}]}]}"#;
const BUILD: &str = concat!(
    r#"{"reason":"compiler-artifact","package_id":"pkg","#,
    r#""target":{"name":"sample","kind":["lib"]},"#,
    r#""profile":{"test":true},"executable":"/workspace/test"}"#,
    "\n",
    r#"{"reason":"build-finished","success":true}"#,
);
const SUMMARY: &str =
    "test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s";

struct Fake {
    results: VecDeque<ProcessResult>,
    calls: Vec<Invocation>,
}

impl Runner for Fake {
    fn run(&mut self, invocation: Invocation) -> anyhow::Result<ProcessResult> {
        self.calls.push(invocation);
        Ok(self.results.pop_front().unwrap())
    }
}

fn fake() -> Fake {
    let mut texts = vec![METADATA.to_owned(), BUILD.to_owned()];
    texts.extend((0..6).map(|_| SUMMARY.to_owned()));
    texts.push(format!("   Doc-tests sample\n{SUMMARY}"));
    Fake {
        results: texts
            .into_iter()
            .enumerate()
            .map(|(i, text)| ProcessResult {
                success: true,
                text,
                seconds: if i == 2 { 100.0 } else { i as f64 },
            })
            .collect(),
        calls: Vec::new(),
    }
}

#[test]
fn test_runtime_collector_discards_warmup_and_preserves_context() {
    let mut fake = fake();
    let mut record = run(1, 1.0);
    record.targets.clear();
    record.doctests.clear();
    measure(&mut fake, &mut record, Path::new("/workspace")).unwrap();
    assert_eq!(record.targets[0].seconds, [3., 4., 5., 6., 7.]);
    assert_eq!(record.targets[0].median_seconds, 5.0);
    assert_eq!(record.build_seconds, Some(1.0));
    assert_eq!(record.doctest_check_seconds, Some(8.0));
    assert_eq!(record.doctests[0].counts.passed, 2);
    assert_eq!(fake.calls.len(), 9);
    assert_eq!(fake.calls[2].cwd, Path::new("/workspace"));
    assert!(fake.calls[2].args.iter().any(|arg| arg == "--test-threads"));
    assert!(fake.calls[1].args.iter().any(|arg| arg == "--locked"));
    assert!(fake.calls[1].args.iter().any(|arg| arg == "--offline"));
    assert!(fake.calls.last().unwrap().merge_stderr);
}

#[test]
fn test_runtime_collector_attributes_metadata_build_run_and_doc_failures() {
    for (index, phase) in [
        (0, "metadata"),
        (1, "build"),
        (2, "execution sample:lib:sample"),
        (8, "doctest"),
    ] {
        let mut fake = fake();
        fake.results[index].success = false;
        let mut record = run(1, 1.0);
        let error = measure(&mut fake, &mut record, Path::new("/workspace")).unwrap_err();
        assert!(error.to_string().contains(phase), "wrong phase: {error:#}");
    }
    for index in [0, 1, 2, 8] {
        let mut fake = fake();
        fake.results[index].text.clear();
        assert!(measure(&mut fake, &mut run(1, 1.0), Path::new("/workspace")).is_err());
    }
    let mut fake = fake();
    fake.results[3].text = SUMMARY.replace("2 passed", "3 passed");
    assert!(measure(&mut fake, &mut run(1, 1.0), Path::new("/workspace")).is_err());
}

#[test]
fn test_runtime_collector_attributes_spawn_errors() {
    struct Unavailable;
    impl Runner for Unavailable {
        fn run(&mut self, _invocation: Invocation) -> anyhow::Result<ProcessResult> {
            anyhow::bail!("fixture process unavailable")
        }
    }
    let error = measure(&mut Unavailable, &mut run(1, 1.0), Path::new("/workspace")).unwrap_err();
    assert!(format!("{error:#}").contains("workspace metadata: fixture process unavailable"));
}

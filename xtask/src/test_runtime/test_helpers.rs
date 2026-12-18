use super::record::{Context, Counts, DocTarget, Run, Target};

pub fn run(timestamp: u64, seconds: f64) -> Run {
    let counts = Counts {
        passed: 10,
        failed: 0,
        ignored: 1,
        measured: 0,
        filtered: 0,
    };
    Run {
        schema_version: 1,
        timestamp_ms: timestamp,
        commit: "abc123".into(),
        context: Context {
            label: "fixture".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            rustc: "1.89.0".into(),
            cargo: "1.89.0".into(),
            threads: 2,
            runs: 5,
            policy: "debug-default-test-helpers-warmup1-v1".into(),
            steering_sha256: "abc".into(),
        },
        build_seconds: Some(3.0),
        doctest_check_seconds: Some(1.0),
        targets: vec![Target {
            id: "bzr:lib:bzr".into(),
            counts: counts.clone(),
            seconds: vec![seconds; 5],
            median_seconds: seconds,
        }],
        doctests: vec![DocTarget {
            id: "bzr:doc:bzr".into(),
            counts,
        }],
        failure: None,
    }
}

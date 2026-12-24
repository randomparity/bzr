#![expect(clippy::unwrap_used)]

use serde_json::{json, Value};

use super::{epoch_seconds, load};
use crate::ci_timing::record::{Conclusion, Workflow};
use crate::ci_timing::test_helpers::{payloads, run, save};

fn load_one(payload: &(Value, Value)) -> anyhow::Result<Vec<super::RunRecord>> {
    let dir = tempfile::tempdir().unwrap();
    save(dir.path(), 1, payload);
    load(dir.path())
}

#[test]
fn ci_timing_loads_runs_with_job_and_step_durations() {
    assert_eq!(load_one(&payloads(1, 100)).unwrap(), [run(1, 100)]);

    let mut scheduled = payloads(1, 100);
    scheduled.0["path"] = json!(".github/workflows/functional-tests.yml");
    scheduled.0["event"] = json!("schedule");
    scheduled.0["conclusion"] = json!("failure");
    let loaded = load_one(&scheduled).unwrap().remove(0);
    assert_eq!(loaded.workflow, Workflow::Functional);
    assert_eq!(loaded.conclusion, Conclusion::Failure);
}

#[test]
fn ci_timing_keeps_incomplete_intervals_as_null() {
    for (field, value) in [
        ("started_at", Value::Null),
        ("completed_at", Value::Null),
        ("completed_at", json!("1970-01-01T00:59:59Z")),
    ] {
        let mut payload = payloads(1, 100);
        payload.1["jobs"][0][field] = value;
        payload.1["jobs"][0]["conclusion"] = Value::Null;
        let job = load_one(&payload).unwrap().remove(0).jobs.remove(0);
        assert_eq!((job.seconds, job.conclusion), (None, None), "{field}");
        assert_eq!(job.steps[0].seconds, Some(100));
    }
}

#[test]
fn ci_timing_rejects_payloads_outside_the_contract() {
    let changes: [(&str, Value); 9] = [
        ("path", json!(".github/workflows/release.yml")),
        ("event", json!("pull_request")),
        ("event", json!("schedule")),
        ("head_branch", json!("feature")),
        ("head_branch", Value::Null),
        ("status", json!("in_progress")),
        ("conclusion", Value::Null),
        ("head_sha", json!(" ")),
        ("run_started_at", json!("1970-01-01 01:00:00")),
    ];
    for (field, value) in changes {
        let mut payload = payloads(1, 100);
        payload.0[field] = value.clone();
        assert!(load_one(&payload).is_err(), "accepted {field} = {value}");
    }
    let mut partial = payloads(1, 100);
    partial.1["total_count"] = json!(2);
    assert!(load_one(&partial).is_err(), "accepted a partial jobs page");
    for (parent, field) in [
        ("/jobs/0", "completed_at"),
        ("/jobs/0/steps/0", "conclusion"),
    ] {
        let mut missing = payloads(1, 100);
        let object = missing.1.pointer_mut(parent).unwrap();
        object.as_object_mut().unwrap().remove(field).unwrap();
        assert!(load_one(&missing).is_err(), "accepted no {field}");
    }
}

#[test]
fn ci_timing_requires_runs_and_their_jobs() {
    let dir = tempfile::tempdir().unwrap();
    assert!(load(dir.path()).is_err(), "accepted an empty directory");
    save(dir.path(), 1, &payloads(1, 100));
    std::fs::remove_file(dir.path().join("jobs-1-1.json")).unwrap();
    assert!(load(dir.path()).is_err(), "accepted a run without jobs");
}

#[test]
fn ci_timing_parses_github_timestamps() {
    for (text, seconds) in [
        ("1970-01-01T00:00:00Z", 0),
        ("2000-02-29T00:00:00Z", 951_782_400),
        ("2000-03-01T00:00:00Z", 951_868_800),
        ("2026-12-24T17:18:59Z", 1_798_132_739),
    ] {
        assert_eq!(epoch_seconds(text), Some(seconds), "{text}");
    }
    for text in [
        "",
        "2026-12-24",
        "2026-12-24T17:18:59+00:00",
        "2026-12-24T17:18:59.1Z",
        "2026-13-24T17:18:59Z",
        "2026-12-00T17:18:59Z",
        "2026-12-24T24:00:00Z",
        "1969-12-31T23:59:59Z",
        "２026-12-24T17:18Z",
    ] {
        assert_eq!(epoch_seconds(text), None, "{text}");
    }
}

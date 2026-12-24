use std::path::Path;

use serde_json::{json, Value};

use super::record::{Conclusion, Job, RunRecord, Step, Workflow};

/// A successful run that starts at `id` hours, with one job and one step.
pub fn run(id: u64, seconds: u32) -> RunRecord {
    let conclusion = Some(Conclusion::Success);
    RunRecord {
        schema_version: 1,
        workflow: Workflow::Ci,
        run_id: id,
        attempt: 1,
        commit: "c4262eaa".to_owned().try_into().expect("commit"),
        started_at: id * 3600,
        conclusion: Conclusion::Success,
        jobs: vec![Job {
            name: "Test".into(),
            labels: vec!["ubuntu-latest".into()],
            conclusion,
            seconds: Some(seconds),
            steps: vec![Step {
                name: "Run tests".into(),
                conclusion,
                seconds: Some(seconds),
            }],
        }],
    }
}

/// GitHub payloads of a successful push run that starts at `id` hours on 1970-01-01.
pub fn payloads(id: u64, seconds: u64) -> (Value, Value) {
    let start = format!("1970-01-01T{id:02}:00:00Z");
    let end = format!(
        "1970-01-01T{id:02}:{:02}:{:02}Z",
        seconds / 60,
        seconds % 60
    );
    let run = json!({
        "id": id, "run_attempt": 1, "path": ".github/workflows/ci.yml", "event": "push",
        "head_branch": "main", "head_sha": "c4262eaa", "status": "completed",
        "conclusion": "success", "run_started_at": start, "run_number": 7
    });
    let jobs = json!({"total_count": 1, "jobs": [{
        "name": "Test", "labels": ["ubuntu-latest"], "status": "completed",
        "conclusion": "success", "started_at": start, "completed_at": end,
        "steps": [{
            "name": "Run tests", "number": 1, "status": "completed",
            "conclusion": "success", "started_at": start, "completed_at": end
        }]
    }]});
    (run, jobs)
}

pub fn save(dir: &Path, id: u64, (run, jobs): &(Value, Value)) {
    std::fs::write(dir.join(format!("run-{id}-1.json")), run.to_string()).expect("save run");
    std::fs::write(dir.join(format!("jobs-{id}-1.json")), jobs.to_string()).expect("save jobs");
}

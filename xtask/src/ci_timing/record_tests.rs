#![expect(clippy::unwrap_used)]

use serde_json::{json, Value};

use super::read_history;
use crate::ci_timing::test_helpers::run;

#[test]
fn ci_timing_history_roundtrips() {
    let runs = [run(1, 100), run(2, 100)];
    let text: String = runs
        .iter()
        .map(|run| serde_json::to_string(run).unwrap() + "\n")
        .collect();
    assert_eq!(read_history(&text).unwrap(), runs);
    assert!(read_history("").unwrap().is_empty());
}

#[test]
fn ci_timing_rejects_history_outside_the_contract() {
    let valid = serde_json::to_value(run(1, 100)).unwrap();
    let line = valid.to_string();
    assert!(read_history(&line).is_ok());
    assert!(read_history(&format!("{line}\n{line}")).is_err(), "repeat");
    assert!(read_history(&line[..line.len() - 1]).is_err(), "truncated");

    let changes: [(&str, Value); 8] = [
        ("/schema_version", json!(2)),
        ("/workflow", json!(".github/workflows/release.yml")),
        ("/commit", json!("")),
        ("/commit", json!(" \t")),
        ("/conclusion", Value::Null),
        ("/run_id", json!(-1)),
        ("/jobs/0/conclusion", json!("passed")),
        ("/jobs/0/seconds", json!(1.5)),
    ];
    for (pointer, value) in changes {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = value.clone();
        let result = read_history(&invalid.to_string());
        assert!(result.is_err(), "accepted {pointer} = {value}");
    }
    for (parent, field) in [
        ("", "started_at"),
        ("/jobs/0", "seconds"),
        ("/jobs/0/steps/0", "conclusion"),
    ] {
        let mut invalid = valid.clone();
        let object = invalid
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap();
        let value = object.remove(field).unwrap();
        assert!(read_history(&invalid.to_string()).is_err(), "no {field}");
        let object = invalid
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap();
        object.insert(field.into(), value);
        object.insert("extra".into(), json!(1));
        assert!(read_history(&invalid.to_string()).is_err(), "extra field");
    }
}

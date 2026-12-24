#![expect(clippy::unwrap_used)]

use super::{median, read_jsonl, validate_history, Counts, Run};
use crate::test_runtime::test_helpers::run;

#[test]
fn test_runtime_history_rejects_future_and_unordered_samples_before_collection() {
    assert!(validate_history(&[run(1, 1.0)], 2).is_ok());
    assert!(validate_history(&[run(2, 1.0)], 2).is_err());
    assert!(validate_history(&[run(3, 1.0)], 2).is_err());
    assert!(validate_history(&[run(2, 1.0), run(1, 1.0)], 3).is_err());
}

#[test]
fn test_runtime_record_requires_declared_nullable_status_and_phase_fields() {
    for field in ["failure", "build_seconds", "doctest_check_seconds"] {
        let mut value = serde_json::to_value(run(1, 1.0)).unwrap();
        value.as_object_mut().unwrap().remove(field);
        let text = serde_json::to_string(&value).unwrap();
        assert!(read_jsonl(&text).is_err(), "accepted missing {field}");
    }
}

#[test]
fn test_runtime_records_validate_roundtrip_and_reject_invalid_samples_and_order() {
    let valid = run(1, 1.0);
    let text = serde_json::to_string(&valid).unwrap();
    assert_eq!(read_jsonl(&text).unwrap().len(), 1);
    assert!(read_jsonl(&format!("{text}\n{text}")).is_err());
    assert!(read_jsonl(&text.replace("\"schema_version\":1", "\"schema_version\":2")).is_err());
    let mutations: [fn(&mut Run); 13] = [
        |r| r.targets[0].seconds.truncate(4),
        |r| r.targets[0].seconds[0] = -1.0,
        |r| r.targets[0].median_seconds = 2.0,
        |r| r.targets[0].median_seconds = -f64::EPSILON,
        |r| r.targets[0].median_seconds = f64::NAN,
        |r| r.targets[0].median_seconds = f64::INFINITY,
        |r| r.targets.push(r.targets[0].clone()),
        |r| r.build_seconds = None,
        |r| r.context.runs = 0,
        |r| r.targets[0].seconds[0] = f64::NAN,
        |r| r.doctest_check_seconds = Some(f64::INFINITY),
        |r| r.context.threads = 0,
        |r| r.context.label.clear(),
    ];
    for mutate in mutations {
        let mut invalid = valid.clone();
        mutate(&mut invalid);
        assert!(invalid.validate().is_err());
    }
    assert_eq!(median(&[2.0, 1.0]), 1.5);
}

#[test]
fn test_runtime_record_roundtrips_even_sample_medians_at_nanosecond_precision() {
    let mut state = 1366_u64;
    for _ in 0..256 {
        let mut valid = run(1, 1.0);
        valid.context.runs = 2;
        valid.targets[0].seconds = (0..2)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                std::time::Duration::from_nanos(state % 300_000_000_000).as_secs_f64()
            })
            .collect();
        valid.targets[0].median_seconds = median(&valid.targets[0].seconds);
        let text = serde_json::to_string(&valid).unwrap();
        assert!(read_jsonl(&text).is_ok(), "rejected native record: {text}");
        valid.targets[0].median_seconds += 0.000_000_001;
        assert!(
            valid.validate().is_err(),
            "accepted a one-nanosecond median error"
        );
    }
}

#[test]
fn test_runtime_record_rejects_bad_json_and_count_overflow() {
    for text in ["", "{}", "null", "{invalid}"] {
        assert!(read_jsonl(text).is_err());
    }
    let counts = Counts {
        passed: u64::MAX,
        failed: 0,
        ignored: 1,
        measured: 0,
        filtered: 0,
    };
    assert!(counts.total().is_err());
}

#[test]
fn test_runtime_record_rejects_cross_category_duplicates_and_category_swaps() {
    for id in ["bzr:lib:bzr", "bzr:lib:missing"] {
        let mut invalid = run(1, 1.0);
        invalid.doctests[0].id = id.into();
        assert!(read_jsonl(&serde_json::to_string(&invalid).unwrap()).is_err());
    }
    let mut invalid = run(1, 1.0);
    invalid.targets[0].id = "bzr:doc:other".into();
    assert!(read_jsonl(&serde_json::to_string(&invalid).unwrap()).is_err());
}

#[test]
fn test_runtime_record_requires_objects_and_preserves_duplicate_key_rejection() {
    let valid = serde_json::to_value(run(1, 1.0)).unwrap();
    for pointer in [
        "",
        "/context",
        "/targets/0",
        "/targets/0/counts",
        "/doctests/0",
        "/doctests/0/counts",
    ] {
        let mut invalid = valid.clone();
        let object = invalid.pointer_mut(pointer).unwrap();
        *object = serde_json::Value::Array(object.as_object().unwrap().values().cloned().collect());
        assert!(
            read_jsonl(&serde_json::to_string(&invalid).unwrap()).is_err(),
            "accepted positional structure at {pointer}"
        );
    }
    let text = serde_json::to_string(&valid).unwrap();
    for (field, replacement) in [
        (
            "\"schema_version\":1",
            "\"schema_version\":1,\"schema_version\":1",
        ),
        ("\"passed\":10", "\"passed\":10,\"passed\":9"),
    ] {
        assert!(read_jsonl(&text.replacen(field, replacement, 1)).is_err());
    }
}

#[test]
fn test_runtime_record_rejects_each_blank_comparison_identity_field() {
    for field in ["os", "arch", "rustc", "cargo", "policy", "steering_sha256"] {
        for blank in ["", " \t"] {
            let mut invalid = serde_json::to_value(run(1, 1.0)).unwrap();
            invalid["context"][field] = blank.into();
            assert!(
                read_jsonl(&serde_json::to_string(&invalid).unwrap()).is_err(),
                "accepted blank {field}"
            );
        }
    }
}

#[test]
fn test_runtime_record_rejects_blank_commit_in_history() {
    let current = serde_json::to_string(&run(2, 1.0)).unwrap();
    for blank in ["", " \t", "\u{a0}"] {
        let mut historical = run(1, 1.0);
        historical.commit = blank.into();
        let historical = serde_json::to_string(&historical).unwrap();
        assert!(
            read_jsonl(&format!("{historical}\n{current}\n")).is_err(),
            "accepted commit {blank:?}"
        );
    }
}

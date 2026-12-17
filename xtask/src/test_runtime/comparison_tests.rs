#![expect(clippy::unwrap_used)]

use super::{compare, Outcome};
use crate::test_runtime::test_helpers::run;

#[test]
fn test_runtime_initial_count_drop_errors_without_claiming_speedup() {
    let history: Vec<_> = (1..=5).map(|i| run(i, 1.0)).collect();
    let mut current = run(6, 0.5);
    current.targets[0].counts.passed -= 1;
    let result = compare(&current, &history).unwrap();
    assert_eq!(result.outcome, Outcome::Error);
    assert!(!result
        .messages
        .iter()
        .any(|message| message.contains("speedup")));
}

#[test]
fn test_runtime_repeated_reduced_suite_requires_compatible_timing_history() {
    let mut history: Vec<_> = (1..=5).map(|i| run(i, 1.0)).collect();
    let mut current = run(6, 0.5);
    current.targets[0].counts.passed -= 1;
    history.push(current.clone());
    current.timestamp_ms = 7;
    let result = compare(&current, &history).unwrap();
    assert_eq!(result.outcome, Outcome::Warning);
    assert!(!result
        .messages
        .iter()
        .any(|message| message.contains("speedup")));
    assert!(result
        .messages
        .iter()
        .any(|message| message.contains("warmup")));
}

#[test]
fn test_runtime_threshold_boundaries_reversal_and_rolling_window() {
    let mut history: Vec<_> = (1..=5).map(|i| run(i, 0.0)).collect();
    assert_eq!(
        compare(&run(6, 0.1), &history).unwrap().outcome,
        Outcome::Warning
    );
    history.push(run(6, 0.1));
    assert_eq!(
        compare(&run(7, 0.05), &history).unwrap().outcome,
        Outcome::Error
    );
    let mut history: Vec<_> = (1..=15)
        .map(|i| run(i, if i <= 5 { 100.0 } else { 1.0 }))
        .collect();
    assert_eq!(
        compare(&run(16, 1.0), &history).unwrap().outcome,
        Outcome::Clean
    );
    history.push(run(16, 0.7));
    assert_eq!(
        compare(&run(17, 0.7), &history).unwrap().outcome,
        Outcome::Warning
    );
    assert_eq!(
        compare(&run(17, 1.3), &history).unwrap().outcome,
        Outcome::Warning
    );
}

#[test]
fn test_runtime_relative_floor_new_target_increase_and_ordering() {
    let history: Vec<_> = (1..=5).map(|i| run(i, 100.0)).collect();
    assert_eq!(
        compare(&run(6, 109.0), &history).unwrap().outcome,
        Outcome::Clean
    );
    assert_eq!(
        compare(&run(6, 110.0), &history).unwrap().outcome,
        Outcome::Warning
    );
    let mut current = run(6, 100.0);
    current.targets[0].counts.passed += 1;
    assert_eq!(compare(&current, &history).unwrap().outcome, Outcome::Clean);
    let mut extra = current.targets[0].clone();
    extra.id = "new:bin:target".into();
    current.targets.push(extra);
    assert_eq!(
        compare(&current, &history).unwrap().outcome,
        Outcome::Warning
    );
    assert!(compare(&run(6, 1.0), &[run(2, 1.0), run(1, 1.0)]).is_err());
    assert!(compare(&run(6, 1.0), &[run(6, 1.0)]).is_err());
}

#[test]
fn test_runtime_slowdown_warns_then_errors_and_speedup_warns() {
    let mut history: Vec<_> = (1..=5).map(|i| run(i, 1.0)).collect();
    assert_eq!(
        compare(&run(6, 1.3), &history).unwrap().outcome,
        Outcome::Warning
    );
    history.push(run(6, 1.3));
    assert_eq!(
        compare(&run(7, 1.3), &history).unwrap().outcome,
        Outcome::Error
    );
    assert_eq!(
        compare(&run(7, 0.7), &history).unwrap().outcome,
        Outcome::Warning
    );
    assert_eq!(
        compare(&run(7, 1.01), &history).unwrap().outcome,
        Outcome::Clean
    );
}

#[test]
fn test_runtime_missing_targets_and_counts_error_without_history_warmup() {
    let history = vec![run(1, 1.0)];
    let mut current = run(2, 1.0);
    current.targets[0].counts.passed -= 1;
    assert_eq!(compare(&current, &history).unwrap().outcome, Outcome::Error);
    current = run(2, 1.0);
    current.doctests.clear();
    assert_eq!(compare(&current, &history).unwrap().outcome, Outcome::Error);
    current = run(2, 1.0);
    current.targets[0].id = "different:lib:target".into();
    assert_eq!(compare(&current, &history).unwrap().outcome, Outcome::Error);
}

#[test]
fn test_runtime_context_partition_and_failed_history() {
    let mut history: Vec<_> = (1..=5).map(|i| run(i, 1.0)).collect();
    let mut current = run(6, 1.0);
    current.context.threads = 8;
    assert_eq!(
        compare(&current, &history).unwrap().outcome,
        Outcome::Warning
    );
    current = run(6, 1.0);
    history[0].failure = Some("build failed".into());
    assert_eq!(
        compare(&current, &history).unwrap().outcome,
        Outcome::Warning
    );
    current.failure = Some("execution failed".into());
    assert_eq!(compare(&current, &history).unwrap().outcome, Outcome::Error);
}

#[test]
fn test_runtime_mad_noise_and_absolute_floor() {
    let history: Vec<_> = (1..=5).map(|i| run(i, 0.001)).collect();
    assert_eq!(
        compare(&run(6, 0.05), &history).unwrap().outcome,
        Outcome::Clean
    );
    let history: Vec<_> = [1., 2., 3., 4., 5.]
        .into_iter()
        .enumerate()
        .map(|(i, s)| run(i as u64 + 1, s))
        .collect();
    assert_eq!(
        compare(&run(6, 4.0), &history).unwrap().outcome,
        Outcome::Clean
    );
}

#[test]
fn test_runtime_hysteresis_retains_half_threshold_then_clears() {
    let mut history: Vec<_> = (1..=5).map(|i| run(i, 1.0)).collect();
    history.push(run(6, 1.3));
    assert_eq!(
        compare(&run(7, 1.06), &history).unwrap().outcome,
        Outcome::Error
    );
    assert_eq!(
        compare(&run(7, 1.04), &history).unwrap().outcome,
        Outcome::Clean
    );
}

#[test]
fn test_runtime_growth_then_drop_suppresses_speedup_and_its_hysteresis() {
    let mut history: Vec<_> = (1..=5).map(|i| run(i, 1.0)).collect();
    let mut grown = run(6, 1.0);
    grown.targets[0].counts.passed += 1;
    history.push(grown);
    let reduced = run(7, 0.5);
    let result = compare(&reduced, &history).unwrap();
    assert_eq!(result.outcome, Outcome::Error);
    assert!(!result.messages.iter().any(|m| m.contains("speedup")));
    history.push(reduced);
    assert_eq!(
        compare(&run(8, 0.93), &history).unwrap().outcome,
        Outcome::Clean
    );
}

#[test]
fn test_runtime_decimal_entry_and_hold_equalities_and_nanosecond_neighbors() {
    for (baseline, current, prior, expected) in [
        (0.2, 0.3, None, Outcome::Warning),
        (1.0, 0.9, None, Outcome::Warning),
        (0.2, 0.25, Some(0.4), Outcome::Error),
        (0.3, 0.25, Some(0.1), Outcome::Warning),
        (0.2, 0.3 - 1e-9, None, Outcome::Clean),
        (1.0, 0.9 + 1e-9, None, Outcome::Clean),
        (0.2, 0.25 - 1e-9, Some(0.4), Outcome::Clean),
        (0.3, 0.25 + 1e-9, Some(0.1), Outcome::Clean),
    ] {
        let mut history: Vec<_> = (1..=5).map(|i| run(i, baseline)).collect();
        if let Some(seconds) = prior {
            history.push(run(6, seconds));
        }
        assert_eq!(
            compare(&run(7, current), &history).unwrap().outcome,
            expected,
            "baseline={baseline} current={current} prior={prior:?}"
        );
    }
}

#[test]
fn test_runtime_overflowing_noise_threshold_does_not_create_an_alert() {
    let history: Vec<_> = [0.0, 4.1e307, 8.2e307, 1.23e308, 1.64e308]
        .into_iter()
        .enumerate()
        .map(|(i, s)| run(i as u64 + 1, s))
        .collect();
    assert_eq!(
        compare(&run(6, 8.2e307), &history).unwrap().outcome,
        Outcome::Clean
    );
}

#[test]
fn test_runtime_returning_target_does_not_inherit_excluded_suite_direction() {
    for (excursion, returning) in [(1.3, 1.06), (0.7, 0.94)] {
        let mut history: Vec<_> = (1..=5)
            .map(|i| {
                let mut sample = run(i, 1.0);
                let mut second = sample.targets[0].clone();
                second.id = "bzr:bin:bzr".into();
                sample.targets.push(second);
                sample
            })
            .collect();
        let mut larger = history[0].clone();
        larger.timestamp_ms = 6;
        larger.targets[0].counts.passed += 1;
        larger.targets[0].seconds.fill(excursion);
        larger.targets[0].median_seconds = excursion;
        history.push(larger);
        let mut absent = history[0].clone();
        absent.timestamp_ms = 7;
        absent.targets.remove(0);
        history.push(absent);
        let mut current = history[0].clone();
        current.timestamp_ms = 8;
        current.targets[0].seconds.fill(returning);
        current.targets[0].median_seconds = returning;
        let result = compare(&current, &history).unwrap();
        assert_eq!(result.outcome, Outcome::Warning);
        assert_eq!(result.messages, ["bzr:lib:bzr: new target"]);
    }
}

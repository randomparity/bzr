#![expect(clippy::unwrap_used)]

use super::{parse_date_only, parse_iso8601_or_date, timestamp_compare_key};

const FLAG: &str = "--created-since";

#[test]
fn timestamp_compare_key_is_transport_agnostic() {
    // REST canonical (Z), REST naive, and XML-RPC basic forms of the same
    // instant all key identically.
    let rest_z = timestamp_compare_key("2026-06-19T12:00:00Z").unwrap();
    let rest_naive = timestamp_compare_key("2026-06-19T12:00:00").unwrap();
    let xmlrpc_basic = timestamp_compare_key("20260619T12:00:00").unwrap();
    assert_eq!(rest_z, "20260619120000");
    assert_eq!(rest_z, rest_naive);
    assert_eq!(rest_z, xmlrpc_basic);
    // A bare date expands to midnight.
    assert_eq!(
        timestamp_compare_key("2026-06-19").unwrap(),
        "20260619000000"
    );
}

#[test]
fn timestamp_compare_key_rejects_offsets_and_garbage() {
    // Offset forms are rejected so two different instants are never keyed equal.
    assert!(timestamp_compare_key("2026-06-19T12:00:00+01:00").is_none());
    assert!(timestamp_compare_key("not-a-timestamp").is_none());
    assert!(timestamp_compare_key("").is_none());
    // Different instants key differently.
    assert_ne!(
        timestamp_compare_key("2026-06-19T12:00:00Z"),
        timestamp_compare_key("2026-06-19T13:00:00Z")
    );
}

#[test]
fn canonicalizes_bare_dates_to_midnight() {
    for (input, expected) in [
        ("2026-04-01", "2026-04-01T00:00:00Z"),
        ("2025-02-28", "2025-02-28T00:00:00Z"),
        ("2024-02-29", "2024-02-29T00:00:00Z"),
        ("2000-02-29", "2000-02-29T00:00:00Z"),
        // Structural validation imposes no lower year bound.
        ("0000-01-01", "0000-01-01T00:00:00Z"),
    ] {
        let result = parse_iso8601_or_date(input, FLAG);
        assert_eq!(
            result.as_deref().ok(),
            Some(expected),
            "{input:?} gave {result:?}"
        );
    }
}

#[test]
fn accepts_datetimes_unchanged() {
    for input in [
        "2026-04-01T12:30:45",
        "2026-04-01T12:30:45Z",
        "2016-12-31T23:59:60Z", // Leap second.
        "2026-04-01T12:30:45+05:30",
        "2026-04-01T12:30:45-08:00",
        "2026-04-01T12:30:45+13:59",
        "2026-04-01T12:30:45+14:00",
    ] {
        let result = parse_iso8601_or_date(input, FLAG);
        assert_eq!(
            result.as_deref().ok(),
            Some(input),
            "{input:?} gave {result:?}"
        );
    }
}

#[test]
fn rejects_empty_string() {
    let err = parse_iso8601_or_date("", FLAG).unwrap_err();
    assert!(err.to_string().contains(FLAG));
}

#[test]
fn rejects_garbage_word() {
    let err = parse_iso8601_or_date("tomorrow", FLAG).unwrap_err();
    assert!(err.to_string().contains("tomorrow"));
    assert!(err.to_string().contains(FLAG));
}

fn assert_rejected(inputs: &[&str]) {
    for input in inputs {
        let result = parse_iso8601_or_date(input, FLAG);
        assert!(result.is_err(), "accepted {input:?} as {result:?}");
    }
}

#[test]
fn rejects_unsupported_date_formats() {
    assert_rejected(&[
        "2026",
        "2026-04",
        "2026/04/01",
        "2026-W18-3",
        "2026-128",
        "2026-04-0\u{00E9}",
        "2026-04-01 12:30:45",
        "2026-04-01T12:30:45.123Z",
    ]);
}

#[test]
fn rejects_invalid_calendar_dates() {
    assert_rejected(&[
        "2026-00-15",
        "2026-13-01",
        "2026-04-00",
        "2026-04-32",
        "2026-04-31",
        "2026-02-30",
        "2025-02-29",
        "1900-02-29", // Divisible by 100 but not by 400.
    ]);
}

#[test]
fn rejects_out_of_range_times() {
    assert_rejected(&[
        "2026-04-01T25:00:00Z",
        "2026-04-01T12:60:00Z",
        "2026-04-01T12:30:61Z",
    ]);
}

#[test]
fn rejects_invalid_offsets() {
    assert_rejected(&[
        "2026-04-01T12:30:45+0530",
        "2026-04-01T12:30:45 05:30",
        "2026-04-01T12:30:45+15:00",
        "2026-04-01T12:30:45+14:01",
        "2026-04-01T12:30:45+05:60",
    ]);
}

#[test]
fn error_message_includes_expected_forms() {
    let err = parse_iso8601_or_date("nope", FLAG).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("YYYY-MM-DD"));
    assert!(msg.contains("YYYY-MM-DDTHH:MM:SS"));
    assert!(msg.contains("YYYY-MM-DDTHH:MM:SSZ"));
    assert!(msg.contains("YYYY-MM-DDTHH:MM:SS±HH:MM"));
}

#[test]
fn date_only_accepts_bare_date_verbatim() {
    // Unlike parse_iso8601_or_date, no datetime expansion.
    assert_eq!(
        parse_date_only("2026-12-31", "--deadline").unwrap(),
        "2026-12-31"
    );
}

#[test]
fn date_only_rejects_datetime() {
    assert!(parse_date_only("2026-12-31T00:00:00Z", "--deadline").is_err());
}

#[test]
fn date_only_rejects_garbage_and_names_flag() {
    let err = parse_date_only("garbage", "--deadline").unwrap_err();
    assert_eq!(err.exit_code(), 7);
    assert!(err.to_string().contains("--deadline"));
}

#[test]
fn date_only_rejects_century_non_leap_feb_29() {
    assert!(parse_date_only("1900-02-29", "--deadline").is_err());
}

// --- Targeted boundary cases for the date/time field guards ---------------
//
// The checks below pin individual boolean operators and match arms in the
// parser that broader "all separators wrong" / "obviously invalid" tests
// leave unconstrained.

#[test]
fn rejects_single_wrong_date_separator() {
    // Exactly one of the two date separators is wrong. A guard that ANDs the
    // two separator checks (instead of ORing) would accept these, since only
    // one position fails. Both positions are exercised.
    assert!(parse_iso8601_or_date("2026-04/01", FLAG).is_err());
    assert!(parse_iso8601_or_date("2026/04-01", FLAG).is_err());
}

#[test]
fn rejects_plus_signed_date_fields() {
    // `+4` is rejected by `is_ascii_digit` but ACCEPTED by `u32::parse`, so a
    // guard that ANDs the per-field digit checks would let these through and
    // then parse them. Pins both the month-field and day-field digit guards.
    assert!(parse_iso8601_or_date("2026-+4-01", FLAG).is_err());
    assert!(parse_iso8601_or_date("2026-04-+1", FLAG).is_err());
}

#[test]
fn rejects_single_wrong_time_separator() {
    // Exactly one of the two time colons is wrong (date part valid).
    assert!(parse_iso8601_or_date("2026-04-01T12-30:45", FLAG).is_err());
    assert!(parse_iso8601_or_date("2026-04-01T12:30-45", FLAG).is_err());
}

#[test]
fn rejects_plus_signed_time_fields() {
    // `+` in the minute and second fields: rejected by the digit guard,
    // accepted by parse. Pins the minute-field and second-field digit guards.
    assert!(parse_iso8601_or_date("2026-04-01T12:+0:45", FLAG).is_err());
    assert!(parse_iso8601_or_date("2026-04-01T12:30:+5", FLAG).is_err());
}

#[test]
fn rejects_plus_signed_offset_field() {
    // `+` in the offset hour field: rejected by the digit guard, accepted by
    // parse. Pins the offset digit guard.
    assert!(parse_iso8601_or_date("2026-04-01T12:30:45++5:00", FLAG).is_err());
}

#[test]
fn rejected_iso8601_carries_field_and_value_attribution() {
    let err = parse_iso8601_or_date("nope", FLAG).unwrap_err();
    let d = err.structured_detail();
    assert_eq!(
        d.get("field").and_then(serde_json::Value::as_str),
        Some(FLAG)
    );
    assert_eq!(
        d.get("value").and_then(serde_json::Value::as_str),
        Some("nope")
    );
}

#[test]
fn rejected_date_only_carries_field_and_value_attribution() {
    let err = parse_date_only("2026-13-99", "--deadline").unwrap_err();
    let d = err.structured_detail();
    assert_eq!(
        d.get("field").and_then(serde_json::Value::as_str),
        Some("--deadline")
    );
    assert_eq!(
        d.get("value").and_then(serde_json::Value::as_str),
        Some("2026-13-99")
    );
}

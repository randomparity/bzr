#![expect(clippy::unwrap_used)]

use super::{write_field_aliases, write_field_names, write_field_values};
use crate::types::field::FIELD_NAME_FIELDS;
use crate::types::{FieldName, FieldNameSource, FieldValue, OutputFormat, StatusTransition};

fn capture_names(
    format: OutputFormat,
    projection: &crate::validation::fields::FieldProjection,
    rows: &[FieldName],
) -> String {
    let mut buf = Vec::new();
    write_field_names(rows, format, projection, None, &mut buf);
    String::from_utf8(buf).unwrap()
}

#[test]
fn write_field_names_table() {
    let rows = vec![
        FieldName {
            name: "keywords".into(),
            source: FieldNameSource::Both,
        },
        FieldName {
            name: "status_whiteboard".into(),
            source: FieldNameSource::Server,
        },
    ];
    let text = capture_names(
        OutputFormat::Table,
        &crate::validation::fields::FieldProjection::none(),
        &rows,
    );
    assert!(text.contains("NAME"), "{text}");
    assert!(text.contains("SOURCE"), "{text}");
    assert!(text.contains("status_whiteboard"), "{text}");
    assert!(text.contains("server"), "{text}");
    assert!(text.contains("both"), "{text}");
}

/// Mirrors the comment-tag guard added by `8afa1c7a`: field names come from
/// the server, table output goes to a terminal, so a control character must
/// not reach it verbatim. The JSON family is deliberately not covered: it is a
/// published schema surface, and `serde_json` escapes only `"`, `\`, and code
/// points below `0x20` — so a bidi override passes through it verbatim. See
/// ADR 0065.
#[test]
fn write_field_names_table_escapes_control_characters() {
    let rows = vec![FieldName {
        name: "cf_evil\u{1b}[2Jclear".into(),
        source: FieldNameSource::Server,
    }];
    let text = capture_names(
        OutputFormat::Table,
        &crate::validation::fields::FieldProjection::none(),
        &rows,
    );
    assert!(
        !text.contains('\u{1b}'),
        "raw ESC reached the table: {text}"
    );
    assert!(text.contains("\\u{1b}"), "escaped form missing: {text}");
}

#[test]
fn write_field_names_json_projects() {
    let rows = vec![FieldName {
        name: "whiteboard".into(),
        source: FieldNameSource::Bzr,
    }];
    let projection =
        crate::validation::fields::FieldProjection::resolve(Some("name"), None, FIELD_NAME_FIELDS)
            .unwrap();
    let text = capture_names(OutputFormat::Json, &projection, &rows);
    assert!(text.contains("whiteboard"), "{text}");
    // The negative half is what bites: without it this passes whether or not
    // the projection applied.
    assert!(!text.contains("source"), "{text}");
}

fn capture_values(format: OutputFormat, values: &[FieldValue]) -> String {
    let mut buf = Vec::new();
    write_field_values(
        values,
        format,
        &crate::validation::fields::FieldProjection::none(),
        None,
        &mut buf,
    );
    String::from_utf8(buf).unwrap()
}

fn capture_aliases(format: OutputFormat, aliases: &[(&'static str, &'static str)]) -> String {
    let mut buf = Vec::new();
    write_field_aliases(
        aliases,
        format,
        &crate::validation::fields::FieldProjection::none(),
        None,
        &mut buf,
    );
    String::from_utf8(buf).unwrap()
}

#[test]
fn write_field_values_json_empty() {
    let values: Vec<FieldValue> = vec![];
    let json = serde_json::to_string_pretty(&values).unwrap();
    assert_eq!(json, "[]");
}

#[test]
fn write_field_values_json_with_transitions() {
    let values = vec![FieldValue {
        name: Some("NEW".into()),
        sort_key: Some(0),
        is_active: Some(true),
        can_change_to: Some(vec![
            StatusTransition {
                name: "ASSIGNED".into(),
            },
            StatusTransition {
                name: "RESOLVED".into(),
            },
        ]),
    }];
    let json = serde_json::to_string_pretty(&values).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed[0]["name"], "NEW");
    assert_eq!(parsed[0]["is_active"], true);
    let transitions = parsed[0]["can_change_to"].as_array().unwrap();
    assert_eq!(transitions.len(), 2);
    assert_eq!(transitions[0]["name"], "ASSIGNED");
}

#[test]
fn write_field_values_json_active_and_inactive() {
    let values = vec![
        FieldValue {
            name: Some("NEW".into()),
            sort_key: Some(0),
            is_active: Some(true),
            can_change_to: Some(vec![StatusTransition {
                name: "ASSIGNED".into(),
            }]),
        },
        FieldValue {
            name: Some("CLOSED".into()),
            sort_key: Some(1),
            is_active: Some(false),
            can_change_to: None,
        },
    ];
    let json = serde_json::to_string_pretty(&values).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed[0]["name"], "NEW");
    assert_eq!(parsed[0]["is_active"], true);
    assert_eq!(parsed[1]["name"], "CLOSED");
    assert_eq!(parsed[1]["is_active"], false);
    assert!(parsed[1]["can_change_to"].is_null());
}

#[test]
fn write_field_aliases_json_serialization() {
    let aliases: &[(&str, &str)] = &[("status", "bug_status"), ("severity", "bug_severity")];
    let rows: Vec<super::FieldAliasRow> = aliases
        .iter()
        .map(|&(alias, api_name)| super::FieldAliasRow { alias, api_name })
        .collect();
    let json = serde_json::to_string_pretty(&rows).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    let arr = parsed.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["alias"], "status");
    assert_eq!(arr[0]["api_name"], "bug_status");
    assert_eq!(arr[1]["alias"], "severity");
    assert_eq!(arr[1]["api_name"], "bug_severity");
    let serialized: Vec<_> = arr[0].as_object().unwrap().keys().collect();
    assert_eq!(serialized, super::FIELD_ALIAS_FIELDS);
}

#[test]
fn write_field_values_table_empty_renders_only_headers() {
    let output = capture_values(OutputFormat::Table, &[]);
    assert!(output.contains("NAME"));
    assert!(output.contains("ACTIVE"));
    assert!(output.contains("CAN CHANGE TO"));
}

#[test]
fn write_field_values_json_empty_renders_empty_array() {
    let output = capture_values(OutputFormat::Json, &[]);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert!(parsed.is_array());
    assert_eq!(parsed.as_array().unwrap().len(), 0);
}

#[test]
fn write_field_values_table_renders_transitions_and_inactive() {
    let values = vec![
        FieldValue {
            name: Some("NEW".into()),
            sort_key: Some(0),
            is_active: Some(true),
            can_change_to: Some(vec![
                StatusTransition {
                    name: "ASSIGNED".into(),
                },
                StatusTransition {
                    name: "RESOLVED".into(),
                },
            ]),
        },
        FieldValue {
            name: Some("CLOSED".into()),
            sort_key: Some(1),
            is_active: Some(false),
            can_change_to: None,
        },
    ];
    let output = capture_values(OutputFormat::Table, &values);
    assert!(output.contains("NEW"));
    assert!(output.contains("CLOSED"));
    assert!(output.contains("Yes"));
    assert!(output.contains("No"));
    assert!(output.contains("ASSIGNED, RESOLVED"));
}

#[test]
fn write_field_values_table_renders_blank_for_null_name() {
    let values = vec![FieldValue {
        name: None,
        sort_key: Some(0),
        is_active: Some(true),
        can_change_to: None,
    }];
    let output = capture_values(OutputFormat::Table, &values);
    assert!(output.contains("Yes"));
    assert!(!output.contains("None"));
    assert!(!output.contains("null"));
}

#[test]
fn write_field_values_table_handles_unicode_value_name() {
    let values = vec![FieldValue {
        name: Some("résolu".into()),
        sort_key: Some(0),
        is_active: Some(true),
        can_change_to: Some(vec![StatusTransition {
            name: "fermé".into(),
        }]),
    }];
    let output = capture_values(OutputFormat::Table, &values);
    assert!(output.contains("résolu"));
    assert!(output.contains("fermé"));
}

#[test]
fn write_field_values_json_via_write() {
    let values = vec![FieldValue {
        name: Some("NEW".into()),
        sort_key: Some(0),
        is_active: Some(true),
        can_change_to: Some(vec![StatusTransition {
            name: "ASSIGNED".into(),
        }]),
    }];
    let output = capture_values(OutputFormat::Json, &values);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["name"], "NEW");
    assert_eq!(parsed[0]["is_active"], true);
}

#[test]
fn write_field_values_json_preserves_unknown_scalars() {
    let values = vec![FieldValue {
        name: Some("NEW".into()),
        sort_key: None,
        is_active: None,
        can_change_to: None,
    }];
    let output = capture_values(OutputFormat::Json, &values);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert!(parsed[0]["sort_key"].is_null());
    assert!(parsed[0]["is_active"].is_null());
}

#[test]
fn write_field_values_table_renders_unknown_active_state() {
    let values = vec![FieldValue {
        name: Some("NEW".into()),
        sort_key: None,
        is_active: None,
        can_change_to: None,
    }];
    let output = capture_values(OutputFormat::Table, &values);
    assert!(output.contains("NEW"));
    let row = output
        .lines()
        .find(|line| line.contains("NEW"))
        .expect("table should contain the field value row");
    assert!(row.contains('-'));
    assert!(!row.contains("No"));
}

#[test]
fn write_field_aliases_table_renders_rows() {
    let aliases: &[(&'static str, &'static str)] =
        &[("status", "bug_status"), ("severity", "bug_severity")];
    let output = capture_aliases(OutputFormat::Table, aliases);
    assert!(output.contains("ALIAS"));
    assert!(output.contains("API FIELD NAME"));
    assert!(output.contains("status"));
    assert!(output.contains("bug_status"));
    assert!(output.contains("severity"));
    assert!(output.contains("bug_severity"));
}

#[test]
fn write_field_aliases_json_via_write() {
    let aliases: &[(&'static str, &'static str)] = &[("status", "bug_status")];
    let output = capture_aliases(OutputFormat::Json, aliases);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["alias"], "status");
    assert_eq!(parsed[0]["api_name"], "bug_status");
}

// ── terminal-control escaping (ADR 0065) ─────────────────────────

use crate::test_helpers::{
    assert_terminal_controls_escaped as assert_escaped, TERMINAL_CONTROL_PROBE as PROBE,
};

#[test]
fn field_writers_table_escape_terminal_controls() {
    let names = vec![FieldName {
        name: PROBE.into(),
        source: FieldNameSource::Server,
    }];
    assert_escaped(
        &capture_names(
            OutputFormat::Table,
            &crate::validation::fields::FieldProjection::none(),
            &names,
        ),
        "write_field_names",
    );

    let values = vec![FieldValue {
        name: Some(PROBE.into()),
        sort_key: Some(0),
        is_active: Some(true),
        can_change_to: Some(vec![StatusTransition { name: PROBE.into() }]),
    }];
    assert_escaped(
        &capture_values(OutputFormat::Table, &values),
        "write_field_values",
    );
}

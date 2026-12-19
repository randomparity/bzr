#![expect(clippy::unwrap_used)]

use serde_json::json;

use crate::validation::fields::FieldProjection;

const KNOWN: &[&str] = &["id", "name", "description", "is_active"];

#[test]
fn include_keeps_only_named_keys() {
    let proj = FieldProjection::resolve(Some("id,name"), None, KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x", "description": "y", "is_active": true});
    proj.apply(&mut v);
    assert_eq!(v, json!({"id": 1, "name": "x"}));
}

#[test]
fn exclude_drops_named_keys() {
    let proj = FieldProjection::resolve(None, Some("description,is_active"), KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x", "description": "y", "is_active": true});
    proj.apply(&mut v);
    assert_eq!(v, json!({"id": 1, "name": "x"}));
}

#[test]
fn neither_is_identity() {
    let proj = FieldProjection::resolve(None, None, KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x"});
    proj.apply(&mut v);
    assert_eq!(v, json!({"id": 1, "name": "x"}));
}

#[test]
fn unknown_include_token_errors() {
    let err = FieldProjection::resolve(Some("id,bogus"), None, KNOWN).unwrap_err();
    assert_eq!(err.exit_code(), 7);
    let d = err.structured_detail();
    assert_eq!(
        d.get("field").and_then(serde_json::Value::as_str),
        Some("--fields")
    );
    assert_eq!(
        d.get("value").and_then(serde_json::Value::as_str),
        Some("bogus")
    );
}

#[test]
fn unknown_exclude_token_errors() {
    let err = FieldProjection::resolve(None, Some("bogus"), KNOWN).unwrap_err();
    assert_eq!(err.exit_code(), 7);
    let d = err.structured_detail();
    assert_eq!(
        d.get("field").and_then(serde_json::Value::as_str),
        Some("--exclude-fields")
    );
    assert_eq!(
        d.get("value").and_then(serde_json::Value::as_str),
        Some("bogus")
    );
}

#[test]
fn exclude_every_key_errors() {
    let err =
        FieldProjection::resolve(None, Some("id,name,description,is_active"), KNOWN).unwrap_err();
    assert_eq!(err.exit_code(), 7);
}

#[test]
fn blank_include_is_identity() {
    let proj = FieldProjection::resolve(Some(" , ,"), None, KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x"});
    proj.apply(&mut v);
    assert_eq!(v, json!({"id": 1, "name": "x"}));
}

#[test]
fn combined_subtracts_exclude_from_include() {
    let proj = FieldProjection::resolve(Some("id,name"), Some("id"), KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x"});
    proj.apply(&mut v);
    assert_eq!(v, json!({"name": "x"}));
}

#[test]
fn combined_exclude_absent_from_include_is_inert() {
    let proj = FieldProjection::resolve(Some("id,name"), Some("description"), KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x", "description": "y"});
    proj.apply(&mut v);
    assert_eq!(v, json!({"id": 1, "name": "x"}));
}

#[test]
fn combined_empty_result_errors() {
    let err = FieldProjection::resolve(Some("id"), Some("id"), KNOWN).unwrap_err();
    assert_eq!(err.exit_code(), 7);
}

#[test]
fn apply_projects_every_array_element() {
    let proj = FieldProjection::resolve(Some("id"), None, KNOWN).unwrap();
    let mut v = json!([{"id": 1, "name": "a"}, {"id": 2, "name": "b"}]);
    proj.apply(&mut v);
    assert_eq!(v, json!([{"id": 1}, {"id": 2}]));
}

#[test]
fn apply_on_scalar_is_noop() {
    let proj = FieldProjection::resolve(Some("id"), None, KNOWN).unwrap();
    let mut v = json!("hello");
    proj.apply(&mut v);
    assert_eq!(v, json!("hello"));
}

#[test]
fn apply_absent_key_yields_sparse_object() {
    let proj = FieldProjection::resolve(Some("description"), None, KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x"});
    proj.apply(&mut v);
    assert_eq!(v, json!({}));
}

#[test]
fn projected_key_order_follows_serialization_not_request_order() {
    let proj = FieldProjection::resolve(Some("name,id"), None, KNOWN).unwrap();
    let mut v = json!({"id": 1, "name": "x"});
    proj.apply(&mut v);
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["id", "name"]);
}

#[test]
fn projection_for_table_warns_and_returns_identity() {
    use crate::types::output::OutputFormat;
    let mut err = Vec::new();
    let proj = crate::validation::fields::projection_for(
        OutputFormat::Table,
        Some("id"),
        None,
        KNOWN,
        &mut err,
    )
    .unwrap();
    // Table mode returns the identity projection (no trimming).
    let mut v = json!({"id": 1, "name": "x"});
    proj.apply(&mut v);
    assert_eq!(v, json!({"id": 1, "name": "x"}));
    let warning = String::from_utf8(err).unwrap();
    assert!(warning.contains("--fields/--exclude-fields only affect"));
}

#[test]
fn projection_for_json_validates() {
    use crate::types::output::OutputFormat;
    let mut err = Vec::new();
    let result = crate::validation::fields::projection_for(
        OutputFormat::Json,
        Some("bogus"),
        None,
        KNOWN,
        &mut err,
    );
    assert_eq!(result.unwrap_err().exit_code(), 7);
}

#[test]
fn retain_key_keeps_a_field_an_include_list_omits() {
    let mut projection =
        FieldProjection::resolve(Some("id"), None, crate::types::comment::COMMENT_FIELDS).unwrap();
    assert!(projection.would_drop("bug_id"));
    projection.retain_key("bug_id");
    assert!(!projection.would_drop("bug_id"));

    let mut value = serde_json::json!([{ "id": 1, "bug_id": 42, "text": "t" }]);
    projection.apply(&mut value);
    assert_eq!(value[0]["id"], 1);
    assert_eq!(value[0]["bug_id"], 42);
    assert!(value[0].get("text").is_none());
}

#[test]
fn retain_key_keeps_a_field_an_exclude_list_drops() {
    let mut projection =
        FieldProjection::resolve(None, Some("bug_id"), crate::types::comment::COMMENT_FIELDS)
            .unwrap();
    assert!(projection.would_drop("bug_id"));
    projection.retain_key("bug_id");
    assert!(!projection.would_drop("bug_id"));

    let mut value = serde_json::json!([{ "id": 1, "bug_id": 42 }]);
    projection.apply(&mut value);
    assert_eq!(value[0]["bug_id"], 42);
}

#[test]
fn would_drop_is_false_for_the_identity_projection() {
    let projection = FieldProjection::none();
    assert!(!projection.would_drop("bug_id"));
}

#[test]
fn validation_field_review_shared_projection() {
    let cases = [
        (
            None,
            Some("id,name,description,is_active"),
            KNOWN,
            Some("--exclude-fields"),
        ),
        (
            Some(" ,\t,"),
            Some("id,name,description,is_active"),
            KNOWN,
            Some("--exclude-fields"),
        ),
        (Some("id"), Some("id"), KNOWN, None),
        (None, None, &[][..], None),
        (Some(","), Some(" ,"), &[][..], None),
    ];
    for (include, exclude, known, expected) in cases {
        let error = FieldProjection::resolve(include, exclude, known).unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert_eq!(
            error.to_string(),
            "the field selection leaves no fields to emit; adjust --fields / --exclude-fields"
        );
        let detail = error.structured_detail();
        assert_eq!(
            detail.get("field").and_then(serde_json::Value::as_str),
            expected
        );
        assert!(detail.get("value").is_none());
    }
}

#![expect(clippy::unwrap_used, clippy::panic)]

//! Drift guard for the published JSON Schemas.
//!
//! Output schemas are validated against the *actual serialized output* of a
//! representative typed value: every serialized key must be declared in the
//! schema's `properties` (unless the schema is open via `additionalProperties:
//! true`), and every `required` key must be present in the serialization.
//! Structured input schemas are guarded beside their parsers. A field added,
//! removed, or renamed therefore fails CI until its schema is updated, keeping
//! the published contract honest without a runtime schema-validation
//! dependency.

use serde_json::{json, Value};

use super::SCHEMAS;
use crate::output::resources::bug::SingleUpdate;
use crate::types::bug::UpdateRecord;

#[test]
fn qa_contact_projection_schema_declares_nullable_string() {
    assert_eq!(
        schema_for("bug")["properties"]["qa_contact"]["type"],
        json!(["string", "null"])
    );
}
use crate::output::resources::attachment::{
    AttachmentBatchResult, AttachmentDownloadResult, BatchSummary, BatchUploadResult,
    BugDownloadResult, DownloadResult, DownloadedFile, TargetStatus, UploadFailure, UploadResult,
    UploadTarget,
};
use crate::output::resources::bug::{
    BatchCreateResult, BatchFailure, BatchResult, BugHistoryRecord, BugViewFailure,
    CompoundCreateResult, CompoundUpdateResult, CreateFailure, MultiBugViewResult, SubStepFailure,
};
use crate::output::resources::comment::{SearchResult, TagResult};
use crate::output::resources::config::ConfigResult;
use crate::output::resources::group::MembershipResult;
use crate::output::result_types::{
    ActionKind, ActionResult, CountResult, DryRunResult, ResourceKind,
};
use crate::test_helpers::CapturedIo;
use crate::types::{
    Attachment, AuthMode, BugAdjacencyBug, BugAdjacencyError, BugAdjacencyRequest,
    BugAdjacencyResult, BugzillaUser, Classification, Comment, Component, CustomFieldSummary,
    FieldName, FieldNameSource, FieldValue, FlagTypeSummary, GroupInfo, HistoryRecord,
    OutputFormat, Product, ServerCapabilities, StatusTransitionSummary, WhoamiOutput,
    WhoamiResponse,
};

/// Look up a schema body by registry name.
pub(super) fn schema_for(name: &str) -> Value {
    let (_, body) = SCHEMAS
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no schema registered for {name}"));
    serde_json::from_str(body).unwrap_or_else(|e| panic!("schema {name} is not valid JSON: {e}"))
}

/// Assert `value` (the serialized form of a typed result) conforms to the named
/// schema, including nested constraints.
///
/// `value` must be **maximally populated** — every optional field set — so the
/// check is a bijection for closed schemas: every serialized key must be a
/// declared property (no undocumented field), AND every declared property must
/// appear in the serialization (no *phantom* property the type never emits).
/// `required` keys must all be present. Open schemas (`additionalProperties:
/// true`, e.g. `bug`) skip the bijection since custom fields flatten in.
fn assert_conforms(name: &str, value: &Value) {
    let schema = schema_for(name);
    let obj = value
        .as_object()
        .unwrap_or_else(|| panic!("{name} sample is not a JSON object"));
    let properties = schema
        .get("properties")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("{name} schema has no properties object"));
    let open = schema
        .get("additionalProperties")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if !open {
        for key in obj.keys() {
            assert!(
                properties.contains_key(key),
                "{name}: serialized key '{key}' is not declared in the schema's properties \
                 (schema drift — update schemas/{name}.json)"
            );
        }
        // No phantom properties: a maximally-populated value must exercise every
        // declared property, or the schema advertises a field that cannot occur.
        for prop in properties.keys() {
            assert!(
                obj.contains_key(prop),
                "{name}: schema declares property '{prop}' but a maximally-populated value \
                 never serializes it (phantom property — fix schemas/{name}.json or the sample)"
            );
        }
    }

    assert!(accepts(&schema, value), "{name} schema rejected {value}");
}

fn to_value(value: &impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

fn serialized_fixture<T: serde::de::DeserializeOwned + serde::Serialize>(wire: Value) -> Value {
    to_value(&serde_json::from_value::<T>(wire).unwrap())
}

pub(super) fn schema_accepts(name: &str, value: &Value) -> bool {
    accepts(&schema_for(name), value)
}

fn accepts(schema: &Value, value: &Value) -> bool {
    value_matches_schema(schema, value, schema)
}

#[test]
fn all_of_requires_each_member() {
    let schema = json!({"allOf": [{"minimum": 1}, {"maximum": 2}]});
    assert!(accepts(&schema, &json!(1)));
    assert!(!accepts(&schema, &json!(0)));
    assert!(!accepts(&schema, &json!(3)));
    assert!(schema_accepts("bug-update-input", &json!([{"id":1}])));
    assert!(!schema_accepts("bug-update-input", &json!([{}])));
}

#[test]
fn additional_property_schema_checks_undeclared_keys() {
    let schema = json!({
        "properties": {"known": {"type": "integer"}},
        "additionalProperties": {"type": "string"},
    });
    assert_supported_keywords("map", &schema);
    assert!(accepts(&schema, &json!({"known": 1, "other": "text"})));
    assert!(!accepts(&schema, &json!({"known": 1, "other": 1})));
}

#[test]
#[should_panic(expected = "map: unsupported schema keyword 'future'")]
fn additional_property_schema_rejects_unknown_keywords() {
    assert_supported_keywords("map", &json!({"additionalProperties": {"future": 1}}));
}

#[test]
fn successful_references_and_alternatives_still_check_siblings() {
    let reference = json!({"$defs":{"any":{}}, "$ref":"#/$defs/any", "const":1});
    let alternative = json!({"oneOf":[{"type":"integer"}], "const":1});
    for schema in [reference, alternative] {
        assert!(accepts(&schema, &json!(1)));
        assert!(!accepts(&schema, &json!(2)));
    }
}

#[test]
fn conditional_checks_only_the_selected_branch() {
    let schema = json!({"if":{"type":"string"}, "then":{"const":"yes"}, "else":{"const":0}});
    assert!(accepts(&schema, &json!("yes")));
    assert!(accepts(&schema, &json!(0)));
    assert!(!accepts(&schema, &json!("no")));
    assert!(!accepts(&schema, &json!(1)));
    assert!(accepts(&json!({"if":{}, "else":{"const":0}}), &json!(1)));
    assert!(accepts(&json!({"then":{"const":0}}), &json!(1)));
}

#[test]
fn item_bounds_apply_only_to_arrays() {
    let schema = json!({"minItems":1,"maxItems":2});
    assert!(accepts(&schema, &json!(null)));
    assert!(accepts(&schema, &json!([1])));
    assert!(accepts(&schema, &json!([1, 2])));
    assert!(!accepts(&schema, &json!([])));
    assert!(!accepts(&schema, &json!([1, 2, 3])));
}

#[test]
fn envelope_requires_three_decimal_components() {
    for (version, valid) in [
        ("0.12.3", true),
        ("1.2", false),
        ("1..2", false),
        ("1.2.x", false),
    ] {
        let envelope = json!({"schema_version":version,"data":{}});
        assert_eq!(schema_accepts("envelope", &envelope), valid, "{version}");
    }
}

#[test]
fn create_deadline_requires_a_calendar_date_or_null() {
    assert!(schema_accepts(
        "bug-create-input",
        &json!({"deadline":"2024-02-29"})
    ));
    assert!(schema_accepts(
        "bug-create-input",
        &json!({"deadline":null})
    ));
    assert!(!schema_accepts(
        "bug-create-input",
        &json!({"deadline":"2025-02-29"})
    ));
}

const UTC_PATTERN: &str = "^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$";
const VERSION_PATTERN: &str = r"^\d+\.\d+\.\d+$";
const SKILL_DIGEST_PATTERN: &str = r"^[0-9a-f]{64}(?![\s\S])";
const SKILL_COMMIT_PATTERN: &str = r"^(unknown|[0-9a-fA-F]{8,})(?![\s\S])";

/// Visit schema positions independently of which branches the fixtures exercise.
/// Property names and literal objects inside examples, const and enum are data.
fn assert_supported_keywords(name: &str, schema: &Value) {
    for (keyword, argument) in schema.as_object().unwrap() {
        match keyword.as_str() {
            "properties" | "$defs" => {
                for child in argument.as_object().unwrap().values() {
                    assert_supported_keywords(name, child);
                }
            }
            "allOf" | "oneOf" => {
                for child in argument.as_array().unwrap() {
                    assert_supported_keywords(name, child);
                }
            }
            "additionalProperties" | "uniqueItems" if argument.is_boolean() => {}
            "items" | "if" | "then" | "else" | "additionalProperties" => {
                assert_supported_keywords(name, argument);
            }
            "pattern" => assert!(
                [
                    UTC_PATTERN,
                    VERSION_PATTERN,
                    SKILL_DIGEST_PATTERN,
                    SKILL_COMMIT_PATTERN
                ]
                .iter()
                .any(|pattern| argument == pattern),
                "{name}: unsupported pattern {argument}",
            ),
            "format" => assert!(
                argument == "date" || argument == "date-time",
                "{name}: unsupported format"
            ),
            "$id" | "$schema" | "title" | "description" | "examples" | "$ref" | "type"
            | "const" | "enum" | "minimum" | "maximum" | "minLength" | "minItems" | "maxItems"
            | "required" => {}
            other => panic!("{name}: unsupported schema keyword '{other}'"),
        }
    }
}

#[test]
#[should_panic(expected = "dry-run-result: unsupported schema keyword 'future'")]
fn rejects_unknown_keyword_in_unused_branch() {
    let mut schema = schema_for("dry-run-result");
    schema["allOf"][0]["else"] = json!({"items":{"future":1}});
    assert_supported_keywords("dry-run-result", &schema);
}

fn value_matches_schema(schema: &Value, value: &Value, root: &Value) -> bool {
    let matches = |child: &Value| value_matches_schema(child, value, root);
    if let Some(reference) = schema.get("$ref") {
        if !reference_matches_schema(reference.as_str().unwrap(), value, root) {
            return false;
        }
    }
    if let Some(variants) = schema.get("oneOf").and_then(Value::as_array) {
        if variants.iter().filter(|variant| matches(variant)).count() != 1 {
            return false;
        }
    }
    if let Some(members) = schema.get("allOf").and_then(Value::as_array) {
        if !members.iter().all(matches) {
            return false;
        }
    }
    if let Some(condition) = schema.get("if") {
        let branch = if matches(condition) { "then" } else { "else" };
        if !schema.get(branch).is_none_or(matches) {
            return false;
        }
    }
    scalar_constraints_match(schema, value)
        && array_constraints_match(schema, value, root)
        && object_constraints_match(schema, value, root)
}

fn reference_matches_schema(reference: &str, value: &Value, root: &Value) -> bool {
    if let Some(pointer) = reference.strip_prefix('#') {
        let target = root
            .pointer(pointer)
            .unwrap_or_else(|| panic!("no local schema target for {reference}"));
        return value_matches_schema(target, value, root);
    }
    let (file, fragment) = reference.split_once('#').unwrap_or((reference, ""));
    let name = file
        .strip_suffix(".json")
        .unwrap_or_else(|| panic!("unsupported schema reference {reference}"));
    let referenced_schema = schema_for(name);
    value_matches_schema(
        referenced_schema.pointer(fragment).unwrap(),
        value,
        &referenced_schema,
    )
}

fn value_matches_primitive_type(kind: &Value, value: &Value) -> bool {
    match kind.as_str() {
        Some("object") => value.is_object(),
        Some("array") => value.is_array(),
        Some("string") => value.is_string(),
        Some("integer") => value.as_i64().is_some() || value.as_u64().is_some(),
        Some("number") => value.is_number(),
        Some("boolean") => value.is_boolean(),
        Some("null") => value.is_null(),
        Some(_) | None => false,
    }
}

#[test]
fn query_comparison_schema_checks_observation_times() {
    let value = |time| {
        json!({"entered":[1],"left":[2],"changed":[{
            "id":3, "before":"2016-12-31T23:59:60Z","after":time
        }]})
    };
    assert!(schema_accepts(
        "query-comparison",
        &value("2026-02-28T12:34:56Z")
    ));
    assert!(!schema_accepts(
        "query-comparison",
        &value("2026-02-28T12:34:60Z")
    ));
}

fn string_constraints_match(schema: &Value, text: &str) -> bool {
    if schema["format"] == "date-time" && !crate::types::query::Observation::valid_time(text) {
        return false;
    }
    if schema["format"] == "date" && crate::validation::parse_date_only(text, "date").is_err() {
        return false;
    }
    let pattern_matches = match schema.get("pattern").and_then(Value::as_str) {
        // The date-time check above requires the same canonical UTC syntax.
        Some(UTC_PATTERN) => schema["format"] == "date-time",
        Some(VERSION_PATTERN) => {
            let mut parts = text.split('.');
            let decimal = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            (0..3).all(|_| parts.next().is_some_and(decimal)) && parts.next().is_none()
        }
        Some(SKILL_DIGEST_PATTERN) => {
            text.len() == 64
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        }
        Some(SKILL_COMMIT_PATTERN) => {
            text == "unknown"
                || (text.len() >= 8 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
        }
        Some(_) => false,
        None => true,
    };
    if !pattern_matches {
        return false;
    }
    schema
        .get("minLength")
        .and_then(Value::as_u64)
        .is_none_or(|minimum| text.chars().count() as u64 >= minimum)
}

fn scalar_constraints_match(schema: &Value, value: &Value) -> bool {
    if schema
        .get("const")
        .is_some_and(|expected| value != expected)
        || schema
            .get("enum")
            .and_then(Value::as_array)
            .is_some_and(|variants| !variants.contains(value))
    {
        return false;
    }
    let right_type = schema.get("type").is_none_or(|kind| match kind.as_array() {
        Some(types) => types
            .iter()
            .any(|kind| value_matches_primitive_type(kind, value)),
        None => value_matches_primitive_type(kind, value),
    });
    if !right_type {
        return false;
    }
    if value
        .as_str()
        .is_some_and(|text| !string_constraints_match(schema, text))
    {
        return false;
    }
    if let Some(number) = value
        .as_i64()
        .map(i128::from)
        .or_else(|| value.as_u64().map(i128::from))
    {
        if schema
            .get("minimum")
            .and_then(Value::as_i64)
            .is_some_and(|minimum| number < i128::from(minimum))
            || schema
                .get("maximum")
                .and_then(Value::as_u64)
                .is_some_and(|maximum| number > i128::from(maximum))
        {
            return false;
        }
    }
    true
}

fn array_constraints_match(schema: &Value, value: &Value, root: &Value) -> bool {
    let Some(values) = value.as_array() else {
        return true;
    };
    if schema.get("uniqueItems") == Some(&Value::Bool(true))
        && values
            .iter()
            .enumerate()
            .any(|(i, item)| values[..i].contains(item))
    {
        return false;
    }
    let len = values.len() as u64;
    schema
        .get("minItems")
        .and_then(Value::as_u64)
        .is_none_or(|min| len >= min)
        && schema
            .get("maxItems")
            .and_then(Value::as_u64)
            .is_none_or(|max| len <= max)
        && schema.get("items").is_none_or(|items| {
            values
                .iter()
                .all(|item| value_matches_schema(items, item, root))
        })
}

fn object_constraints_match(schema: &Value, value: &Value, root: &Value) -> bool {
    if let Some(object) = value.as_object() {
        let properties = schema.get("properties").and_then(Value::as_object);
        if schema
            .get("required")
            .and_then(Value::as_array)
            .is_some_and(|required| {
                required
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|key| !object.contains_key(key))
            })
        {
            return false;
        }
        let mut undeclared = object
            .iter()
            .filter(|(key, _)| properties.is_none_or(|known| !known.contains_key(*key)));
        let undeclared_match = match schema.get("additionalProperties") {
            Some(Value::Bool(false)) => undeclared.next().is_none(),
            Some(Value::Bool(true)) | None => true,
            Some(extra) => undeclared.all(|(_, item)| value_matches_schema(extra, item, root)),
        };
        if !undeclared_match {
            return false;
        }
        if properties.is_some_and(|known| {
            object.iter().any(|(key, item)| {
                known
                    .get(key)
                    .is_some_and(|item_schema| !value_matches_schema(item_schema, item, root))
            })
        }) {
            return false;
        }
    }
    true
}

/// A representative wire bug, deserialized through `Bug`'s real `Deserialize`.
fn sample_bug() -> crate::types::Bug {
    serde_json::from_value(json!({
        "id": 1,
        "summary": "s",
        "status": "NEW",
        "keywords": [],
        "blocks": [],
        "depends_on": [],
        "cc": [],
    }))
    .unwrap()
}

// ── Envelope / result types ──────────────────────────────────────────

#[test]
fn action_result_conforms() {
    let named = ActionResult::created_named(7, "acme", ResourceKind::Product);
    assert!(schema_accepts("action-result", &to_value(&named)));
    // Exercise the union of optional keys across the two real output forms.
    let updated = SingleUpdate {
        result: ActionResult::updated(7, ResourceKind::Bug),
        updates: [UpdateRecord::confirmed(7, None)],
    };
    let mut maximal = to_value(&updated);
    assert!(schema_accepts("action-result", &maximal));
    maximal["name"] = to_value(&named)["name"].take();
    assert_conforms("action-result", &maximal);
}

#[test]
fn count_result_conforms() {
    assert_conforms("count-result", &to_value(&CountResult::new(5)));
}

#[test]
fn batch_result_conforms() {
    let mut batch = BatchResult::new(
        vec![1, 2],
        vec![
            BatchFailure::new(3, "boom"),
            BatchFailure::comment_tags(4, "not found"),
        ],
    );
    batch.updates = vec![
        UpdateRecord::confirmed(1, None),
        UpdateRecord::confirmed(2, None),
        UpdateRecord::unknown(3),
        UpdateRecord::confirmed(4, None),
    ];
    assert_conforms("batch-result", &to_value(&batch));
}

#[test]
fn batch_create_result_conforms() {
    let batch = BatchCreateResult::new(
        vec![10, 11],
        vec![
            CreateFailure::create(0, "boom"),
            CreateFailure::sub_step(2, 11, "attachment", Some("t.log".into()), "500"),
        ],
    );
    assert_conforms("batch-create-result", &to_value(&batch));
}

/// Builds each sub-step failure the way `bug create --from-json` does: the
/// compound runner's `SubStepFailure` copied into `CreateFailure::sub_step`.
#[test]
fn batch_create_result_schema_accepts_every_sub_step() {
    let sub_steps = [
        SubStepFailure::comment("comment service unavailable"),
        SubStepFailure::attachment("trace.log", "413 payload too large"),
        SubStepFailure::comment_tags("comment tag too long"),
    ];
    let failed = sub_steps
        .into_iter()
        .map(|sub| CreateFailure::sub_step(1, 11, sub.step, sub.file, sub.error))
        .collect();
    let batch = to_value(&BatchCreateResult::new(vec![11], failed));
    assert!(
        schema_accepts("batch-create-result", &batch),
        "rejected {batch}"
    );
}

#[test]
fn batch_create_result_schema_rejects_unknown_step() {
    let batch = json!({
        "resource": "bug",
        "action": "created",
        "created": [11],
        "failed": [{"index": 1, "bug_id": 11, "step": "comment_tag", "error": "x"}]
    });
    assert!(
        !schema_accepts("batch-create-result", &batch),
        "accepted {batch}"
    );
}

#[test]
fn compound_create_result_conforms() {
    let result = CompoundCreateResult::new(
        42,
        vec![
            SubStepFailure::comment("comment service unavailable"),
            SubStepFailure::attachment("trace.log", "413 payload too large"),
            SubStepFailure::comment_tags("comment not found"),
        ],
    );
    assert_conforms("compound-create-result", &to_value(&result));
}

#[test]
fn multi_bug_view_conforms() {
    let result = MultiBugViewResult {
        bugs: vec![sample_bug()],
        failed: vec![BugViewFailure {
            id: "missing".into(),
            error: "not found".into(),
            details: None,
        }],
    };
    assert_conforms("multi-bug-view", &to_value(&result));
}

#[test]
fn bug_adjacency_maximal_success_conforms() {
    let maximal = u64::try_from(i64::MAX).unwrap();
    let result = BugAdjacencyResult {
        requests: vec![BugAdjacencyRequest::Success {
            requested: "release/2026".into(),
            bug_id: maximal,
        }],
        bugs: vec![BugAdjacencyBug {
            id: maximal,
            summary: Some("summary".into()),
            status: Some("NEW".into()),
            resolution: Some("FIXED".into()),
            product: Some("Product".into()),
            version: Some(vec!["1.0".into()]),
            assigned_to: Some("owner@example.invalid".into()),
            last_change_time: Some("2026-08-29T00:00:00Z".into()),
            target_milestone: Some("---".into()),
            blocks: vec![0, maximal],
            depends_on: vec![1],
        }],
    };
    let value = to_value(&result);
    assert_conforms("bug-adjacency", &value);
}

#[test]
fn bug_adjacency_nullable_scalars_and_failure_variants_conform() {
    let nullable = json!({
        "requests": [{"requested": "1", "bug_id": 1}],
        "bugs": [{
            "id": 1,
            "summary": null,
            "status": null,
            "resolution": null,
            "product": null,
            "version": null,
            "assigned_to": null,
            "last_change_time": null,
            "target_milestone": null,
            "blocks": [],
            "depends_on": []
        }]
    });
    assert!(schema_accepts("bug-adjacency", &nullable));

    for error in [
        BugAdjacencyError::NotFoundAlias,
        BugAdjacencyError::NotFoundId,
        BugAdjacencyError::Inaccessible,
    ] {
        let result = BugAdjacencyResult {
            requests: vec![BugAdjacencyRequest::Failure {
                requested: "missing".into(),
                error,
            }],
            bugs: vec![],
        };
        assert!(schema_accepts("bug-adjacency", &to_value(&result)));
    }
}

#[test]
fn bug_adjacency_schema_rejects_invalid_failure_pairings_and_empty_strings() {
    for value in [
        json!({
            "requests": [{
                "requested": "missing",
                "error": {"type": "inaccessible", "api_code": 100}
            }],
            "bugs": []
        }),
        json!({
            "requests": [{
                "requested": "missing",
                "error": {"type": "not_found", "api_code": 102}
            }],
            "bugs": []
        }),
        json!({"requests": [{"requested": "", "bug_id": 1}], "bugs": []}),
        json!({
            "requests": [{"requested": "1", "bug_id": 1}],
            "bugs": [{
                "id": 1,
                "summary": "",
                "status": null,
                "resolution": null,
                "product": null,
                "version": null,
                "assigned_to": null,
                "last_change_time": null,
                "target_milestone": null,
                "blocks": [],
                "depends_on": []
            }]
        }),
    ] {
        assert!(!schema_accepts("bug-adjacency", &value), "accepted {value}");
    }
}

#[test]
fn bug_adjacency_schema_rejects_undeclared_keys_and_out_of_range_ids() {
    let maximal = u64::try_from(i64::MAX).unwrap();
    for value in [
        json!({"requests": [], "bugs": [], "extra": true}),
        json!({"requests": [{"requested": "1", "bug_id": 1, "extra": true}], "bugs": []}),
        json!({"requests": [{"requested": "1", "bug_id": maximal + 1}], "bugs": []}),
        json!({"requests": [{"requested": "1", "bug_id": -1}], "bugs": []}),
        json!({
            "requests": [],
            "bugs": [{
                "id": 1,
                "summary": null,
                "status": null,
                "resolution": null,
                "product": null,
                "version": null,
                "assigned_to": null,
                "last_change_time": null,
                "target_milestone": null,
                "blocks": [maximal + 1],
                "depends_on": []
            }]
        }),
    ] {
        assert!(!schema_accepts("bug-adjacency", &value), "accepted {value}");
    }
}

#[test]
fn tag_result_conforms() {
    assert_conforms(
        "tag-result",
        &to_value(&TagResult::updated(7, vec!["triage".into()])),
    );
}

#[test]
fn membership_result_conforms() {
    assert_conforms(
        "membership-result",
        &to_value(&MembershipResult::added("alice", "editbugs")),
    );
}

#[test]
fn download_result_conforms() {
    assert_conforms(
        "download-result",
        &to_value(&DownloadResult::new(1, "patch.diff", 2048)),
    );
}

#[test]
fn upload_result_conforms() {
    assert_conforms("upload-result", &to_value(&UploadResult::new(9, 1, 2048)));
}

#[test]
fn attachment_download_batch_result_conforms() {
    // Maximal: one successful bug, one failed bug with a partial write, one
    // successful attachment target, one failed attachment target — so the
    // nested walk exercises every declared property including both `status`
    // enum values and the optional `files`/`error`/`bug_id`/`path`/`bytes`
    // fields.
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "/tmp/out".into(),
        bug_results: vec![
            BugDownloadResult {
                bug_id: 1,
                status: TargetStatus::Ok,
                files: vec![DownloadedFile {
                    attachment_id: 11,
                    path: "/tmp/out/11-a.txt".into(),
                    bytes: 10,
                }],
                error: None,
            },
            BugDownloadResult {
                bug_id: 2,
                status: TargetStatus::Error,
                files: vec![DownloadedFile {
                    attachment_id: 12,
                    path: "/tmp/out/12-b.txt".into(),
                    bytes: 5,
                }],
                error: Some("boom".into()),
            },
        ],
        attachment_results: vec![
            AttachmentDownloadResult {
                attachment_id: 21,
                status: TargetStatus::Ok,
                bug_id: Some(3),
                path: Some("/tmp/out/21-c.txt".into()),
                bytes: Some(20),
                error: None,
            },
            AttachmentDownloadResult {
                attachment_id: 22,
                status: TargetStatus::Error,
                bug_id: Some(4),
                path: None,
                bytes: None,
                error: Some("404 not found".into()),
            },
        ],
        summary: BatchSummary {
            succeeded: 2,
            failed: 2,
            total_bytes: 35,
        },
    };
    let value = to_value(&result);
    assert_conforms("attachment-download-batch-result", &value);

    let mut missing_attachment_id = value.clone();
    missing_attachment_id["attachment_results"] = json!([{"status": "ok"}]);
    assert!(!schema_accepts(
        "attachment-download-batch-result",
        &missing_attachment_id
    ));
}

#[test]
fn attachment_upload_batch_result_conforms() {
    // Maximal: one plain failure, one `comment_private`-stepped failure, and
    // one `not_attempted`-stepped failure, so the bijection exercises every
    // declared property including every `step` enum value.
    let result = BatchUploadResult::new(
        2048,
        vec![
            UploadTarget {
                bug_id: 1,
                attachment_id: 11,
            },
            UploadTarget {
                bug_id: 2,
                attachment_id: 22,
            },
        ],
        vec![
            UploadFailure::new(3, "boom"),
            UploadFailure::comment_private(2, "403 forbidden"),
            UploadFailure::not_attempted(4, 2),
        ],
    );
    let value = to_value(&result);
    assert_conforms("attachment-upload-batch-result", &value);

    let mut missing_attachment_id = value.clone();
    missing_attachment_id["uploaded"] = json!([{"bug_id": 1}]);
    assert!(!schema_accepts(
        "attachment-upload-batch-result",
        &missing_attachment_id
    ));
}

#[test]
fn config_result_conforms() {
    // Maximal: previous_name + url + is_default all populated. No public
    // constructor sets all three (each models a distinct operation), so build
    // the widest shape directly to exercise every declared property.
    let maximal = ConfigResult {
        name: "new".into(),
        previous_name: Some("old".into()),
        url: Some("https://bugs.example.com".into()),
        is_default: Some(true),
        config_file: "/cfg.toml".into(),
        resource: ResourceKind::Server,
        action: ActionKind::Renamed,
    };
    assert_conforms("config-result", &to_value(&maximal));
}

#[test]
fn search_result_conforms() {
    assert_conforms(
        "search-result",
        &to_value(&SearchResult::new(vec!["regression".into()])),
    );
}

#[test]
fn dry_run_result_conforms() {
    let ids = [1u64, 2];
    let changes = json!({ "summary": "new title" });
    let dry = DryRunResult::new(ResourceKind::Bug, &ids, &changes);
    assert_conforms("dry-run-result", &to_value(&dry));
}

/// The `data` payload of `--dry-run bug external-bug <verb>` as the command emits it.
async fn external_bug_previews() -> Vec<Value> {
    use crate::cli::{
        AddExternalBugArgs, BugAction, ExternalBugAction, ExternalBugArgs, RemoveExternalBugArgs,
        UpdateExternalBugArgs,
    };
    let actions = [
        ExternalBugAction::Add(AddExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "EXT-1".into(),
            status: "NEW".into(),
            description: "created".into(),
        }),
        ExternalBugAction::Update(UpdateExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "EXT-1".into(),
            status: "ASSIGNED".into(),
            description: "updated".into(),
        }),
        ExternalBugAction::Remove(RemoveExternalBugArgs {
            id: 42,
            tracker: 7,
            external_id: "EXT-1".into(),
        }),
    ];
    let mut previews = Vec::new();
    for action in actions {
        let mut io = CapturedIo::new();
        crate::commands::bug::execute(
            &BugAction::ExternalBug(ExternalBugArgs { action }),
            &crate::commands::runtime::invocation::CommandContext::new(
                None,
                crate::types::OutputFormat::Json,
                None,
            )
            .with_dry_run(true),
            &mut io.writers(),
        )
        .await
        .unwrap();
        previews.push(crate::test_helpers::json_envelope_data(io.out_str()));
    }
    previews
}

#[tokio::test]
async fn external_bug_dry_run_previews_conform() {
    for preview in external_bug_previews().await {
        assert_conforms("dry-run-result", &preview);
    }
}

#[test]
fn external_bug_changes_variants_are_closed() {
    let root = schema_for("dry-run-result");
    let changes_schema = json!({"$ref": "#/$defs/external_bug_changes"});
    let accepts = |changes: Value| value_matches_schema(&changes_schema, &changes, &root);
    let add = json!({"operation": "add", "tracker_id": 7, "external_id": "EXT-1",
        "status": "NEW", "description": "created"});
    assert!(accepts(add.clone()));
    let mut missing_status = add.clone();
    missing_status.as_object_mut().unwrap().remove("status");
    assert!(!accepts(missing_status));
    let mut unknown_key = add.clone();
    unknown_key["bug_id"] = json!(42);
    assert!(!accepts(unknown_key));
    let mut unknown_operation = add.clone();
    unknown_operation["operation"] = json!("replace");
    assert!(!accepts(unknown_operation));
    let mut zero_tracker = add.clone();
    zero_tracker["tracker_id"] = json!(0);
    assert!(!accepts(zero_tracker));
    let mut empty_external_id = add;
    empty_external_id["external_id"] = json!("");
    assert!(!accepts(empty_external_id));
    assert!(!accepts(
        json!({"operation": "remove", "tracker_id": 7, "external_id": "EXT-1", "status": "NEW"})
    ));
    assert!(!accepts(json!("Remove(RemoveExternalBugArgs { id: 42 })")));
}

#[tokio::test]
async fn external_bug_preview_rejects_invalid_fields() {
    let preview = &external_bug_previews().await[0];
    for (field, invalid) in [
        ("ids", json!([])),
        ("ids", json!([42, 43])),
        ("action", json!("updated")),
        ("changes", json!({})),
    ] {
        let mut changed = preview.clone();
        changed[field] = invalid;
        assert!(!schema_accepts("dry-run-result", &changed), "{changed}");
    }
}

#[tokio::test]
async fn small_mutation_previews_conform() {
    let (_tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    for command in [
        "bug tag 1 --add new --remove old",
        "comment add 1 --body text --private",
        "comment tag 7 --remove spam",
        "group add-user --group testers --user alice@example.com",
        "group remove-user --group testers --user alice@example.com",
    ] {
        let args: Vec<_> = std::iter::once("--dry-run")
            .chain(command.split(' '))
            .collect();
        assert_conforms("dry-run-result", &mutation_data(&config, &args).await);
    }
}

#[tokio::test]
async fn attachment_previews_conform() {
    let (tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    let file = tmp.path().join("fix.patch");
    std::fs::write(&file, "diff").unwrap();
    let file = file.to_str().unwrap();
    for args in [
        &["upload", "1", file][..],
        &[
            "upload",
            "1",
            "2",
            file,
            "--private",
            "--patch",
            "--comment",
            "text",
            "--comment-private",
            "--flag",
            "review?(a@b.c)",
        ],
        &["update", "7", "--obsolete", "--flag", "review+"],
    ] {
        let args: Vec<_> = ["--dry-run", "attachment"]
            .iter()
            .chain(args)
            .copied()
            .collect();
        assert_conforms("dry-run-result", &mutation_data(&config, &args).await);
    }
}

#[test]
fn dry_run_result_schema_allows_admin_resources() {
    let schema = schema_for("dry-run-result");
    let resources = schema
        .pointer("/properties/resource/enum")
        .and_then(Value::as_array)
        .unwrap();
    for resource in ["product", "component", "user", "group"] {
        assert!(
            resources.contains(&Value::String(resource.into())),
            "dry-run-result schema must allow {resource} dry-run previews"
        );
    }
}

async fn mutation_data(config: &std::path::Path, args: &[&str]) -> Value {
    use clap::Parser;
    let cli = crate::cli::Cli::try_parse_from(
        ["bzr", "--json", "--config", config.to_str().unwrap()]
            .into_iter()
            .chain(args.iter().copied()),
    )
    .unwrap();
    let mut io = CapturedIo::new();
    crate::test_helpers::dispatch(&cli, crate::types::OutputFormat::Json, &mut io.writers())
        .await
        .unwrap();
    crate::test_helpers::json_envelope_data(io.out_str())
}

async fn extension_server() -> (wiremock::MockServer, tempfile::TempDir, std::path::PathBuf) {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};

    let env = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "extensions": {"ExternalBugs": {}, "RedHat": {}}
        })))
        .mount(&env.0)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_string(concat!(
            "<?xml version=\"1.0\"?><methodResponse><params><param>",
            "<value><struct/></value></param></params></methodResponse>"
        )))
        .mount(&env.0)
        .await;
    env
}

#[tokio::test]
async fn mutation_schema_external_bug_successes() {
    let (_server, _tmp, config) = extension_server().await;
    for (verb, action) in [
        ("add", "created"),
        ("update", "updated"),
        ("remove", "removed"),
    ] {
        let mut args = vec![
            "bug",
            "external-bug",
            verb,
            "42",
            "--tracker",
            "7",
            "--external-id",
            "EXT-1",
        ];
        if verb != "remove" {
            args.extend(["--status", "NEW", "--description", "linked"]);
        }
        let mut data = mutation_data(&config, &args).await;
        assert_eq!(data["action"], action);
        assert_eq!(data["bug_id"], 42);
        assert_eq!(data["tracker_id"], 7);
        assert_eq!(data["external_id"], "EXT-1");
        assert_resource_conforms("external-bug-result", &data);
        data["tracker_id"] = json!(0);
        assert!(!schema_accepts("external-bug-result", &data));
    }
}

#[tokio::test]
async fn mutation_schema_component_success() {
    let (_server, _tmp, config) = extension_server().await;
    let data = mutation_data(
        &config,
        &[
            "component",
            "update",
            "--product",
            "Widget",
            "--component",
            "Core",
            "--description",
            "new",
        ],
    )
    .await;
    assert_resource_conforms("component-update-result", &data);
    assert_eq!(data["product"], "Widget");
    assert_eq!(data["component"], "Core");
}

#[tokio::test]
async fn mutation_schema_component_preview() {
    let (_tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    let mut data = mutation_data(
        &config,
        &[
            "--dry-run",
            "component",
            "update",
            "--product",
            "Widget",
            "--component",
            "Core",
            "--is-active",
            "false",
        ],
    )
    .await;
    let schema = "component-update-dry-run-result";
    assert_resource_conforms(schema, &data);
    assert_eq!(
        data["changes"],
        json!({
            "description": null, "default_assignee": null, "is_active": false
        })
    );
    let text = mutation_data(
        &config,
        &[
            "--dry-run",
            "component",
            "update",
            "--product",
            "Widget",
            "--component",
            "Core",
            "--description",
            "new",
            "--default-assignee",
            "owner@example.test",
        ],
    )
    .await;
    assert_resource_conforms(schema, &text);
    assert_eq!(
        text["changes"],
        json!({
            "description": "new", "default_assignee": "owner@example.test", "is_active": null
        })
    );
    data["changes"]["extra"] = json!(true);
    assert!(!schema_accepts(schema, &data));
}

#[tokio::test]
async fn mutation_schema_batch_previews() {
    let (tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    let input = tmp.path().join("batch.json");
    let schema = "batch-bug-dry-run-result";
    for (verb, items, ids) in [
        (
            "create",
            json!([{"product": "P", "component": "C", "summary": "new"}]),
            json!([]),
        ),
        (
            "update",
            json!([{"id": 9, "summary": "a"}, {"id": 2, "summary": "b"}]),
            json!([9, 2]),
        ),
    ] {
        std::fs::write(&input, items.to_string()).unwrap();
        let mut data = mutation_data(
            &config,
            &[
                "--dry-run",
                "bug",
                verb,
                "--from-json",
                input.to_str().unwrap(),
            ],
        )
        .await;
        assert_resource_conforms(schema, &data);
        assert_eq!(data["ids"], ids);
        let changes = data["changes"].as_array().unwrap();
        assert_eq!(changes.len(), items.as_array().unwrap().len());
        for (i, change) in changes.iter().enumerate() {
            assert_eq!(change["summary"], items[i]["summary"]);
        }
        data["changes"][0] = json!("bad");
        assert!(!schema_accepts(schema, &data));
    }
    assert_eq!(schema_for(schema)["properties"]["changes"]["minItems"], 1);
}

#[test]
fn mutation_schema_version() {
    assert_eq!(crate::output::SCHEMA_VERSION, "4.0.26");
}

// ── Resource object types ────────────────────────────────────────────

fn assert_resource_conforms(name: &str, resource: &impl serde::Serialize) {
    assert_conforms(name, &to_value(resource));
}

#[test]
fn resource_schemas_accept_sparse_serialization() {
    let id_only = json!({"id": 1});
    let fixtures = [
        (
            "bug",
            serialized_fixture::<crate::types::Bug>(id_only.clone()),
        ),
        (
            "attachment",
            serialized_fixture::<Attachment>(id_only.clone()),
        ),
        ("comment", serialized_fixture::<Comment>(id_only.clone())),
        ("component", serialized_fixture::<Component>(id_only)),
        (
            "classification",
            serialized_fixture::<Classification>(json!({
                "id": 1, "products": [{"id": 2}]
            })),
        ),
        (
            "group",
            serialized_fixture::<GroupInfo>(json!({
                "id": 1, "membership": [{"id": 2}]
            })),
        ),
        (
            "product",
            serialized_fixture::<Product>(json!({
                "id": 1, "versions": [{"id": 2}], "milestones": [{"id": 3}]
            })),
        ),
        (
            "user",
            serialized_fixture::<BugzillaUser>(json!({"id": 1, "groups": [{}]})),
        ),
    ];
    let rejected: Vec<_> = fixtures
        .iter()
        .filter(|(name, value)| !schema_accepts(name, value))
        .map(|(name, _)| *name)
        .collect();
    assert!(
        rejected.is_empty(),
        "sparse output rejected by {rejected:?}"
    );
}

#[test]
fn resource_schema_rejects_invalid_values_in_type_unions() {
    for invalid in [
        json!({"summary": 7}),
        json!({"qa_contact": false}),
        json!({"dupe_of": 1.5}),
        json!({"dupe_of": -1}),
        json!({"estimated_time": "2.5"}),
    ] {
        assert!(!schema_accepts("bug", &invalid), "accepted {invalid}");
    }
}

#[test]
fn resource_schema_accepts_fractional_bug_hours() {
    let bug = serialized_fixture::<crate::types::Bug>(json!({
        "id": 1, "summary": "A bug", "status": "NEW",
        "estimated_time": 2.5, "remaining_time": 0.25,
    }));
    assert_eq!(bug["estimated_time"], json!(2.5));
    assert_eq!(bug["remaining_time"], json!(0.25));
    assert!(schema_accepts("bug", &bug));
}

#[test]
fn product_conforms() {
    let product: Product = serde_json::from_value(json!({
        "id": 1, "name": "core", "description": "d", "is_active": true,
        "components": [{
            "id": 2, "name": "backend", "description": "c", "is_active": false,
            "default_assignee": "a@b.c"
        }],
        "versions": [{"id": 3, "name": "2.0", "sort_key": -1, "is_active": true}],
        "milestones": [{"id": 4, "name": "future", "sort_key": 1, "is_active": false}],
    }))
    .unwrap();
    assert_resource_conforms("product", &product);
}

#[test]
fn resource_schema_validates_referenced_product_components() {
    let mut product = serialized_fixture::<Product>(json!({
        "id": 1, "components": [{"id": 2}]
    }));
    assert!(schema_accepts("product", &product), "rejected {product}");
    product["components"][0]["is_active"] = json!(7);
    assert!(!schema_accepts("product", &product), "accepted {product}");
}

#[test]
fn resource_schema_resolves_local_refs_in_the_referenced_document() {
    let schema = json!({"$ref": "bug-adjacency.json"});
    let mut value = json!({"requests": [{"requested": "1", "bug_id": 1}], "bugs": []});
    assert!(value_matches_schema(&schema, &value, &schema));
    value["requests"][0]["requested"] = json!("");
    assert!(!value_matches_schema(&schema, &value, &schema));
}

#[test]
#[should_panic(expected = "no schema registered for unregistered-resource")]
fn resource_schema_reports_missing_registry_reference() {
    let schema = json!({"$ref": "unregistered-resource.json"});
    value_matches_schema(&schema, &json!({}), &schema);
}

#[test]
#[should_panic(expected = "no local schema target for #/$defs/missing")]
fn resource_schema_reports_missing_local_reference() {
    let schema = json!({"$ref": "#/$defs/missing"});
    value_matches_schema(&schema, &json!({}), &schema);
}

#[test]
#[should_panic(expected = "unsupported schema reference component.yml")]
fn resource_schema_reports_unsupported_reference() {
    let schema = json!({"$ref": "component.yml"});
    value_matches_schema(&schema, &json!({}), &schema);
}

#[test]
fn comment_conforms() {
    let comment: Comment = serde_json::from_value(json!({
        "id": 1, "bug_id": 2, "text": "hi", "creator": "a@b.c",
        "creation_time": "2026-01-01T00:00:00Z", "count": 0,
        "is_private": false, "attachment_id": null,
        "tags": ["needs-info", "follow-up"],
    }))
    .unwrap();
    assert_resource_conforms("comment", &comment);
}

#[test]
fn comment_schema_accepts_tags() {
    let comment = json!({
        "id": 1, "bug_id": 2, "text": "hi", "creator": "a@b.c",
        "creation_time": "2026-01-01T00:00:00Z", "count": 0,
        "is_private": false, "attachment_id": null,
        "tags": ["needs-info", "follow-up"],
    });
    assert!(schema_accepts("comment", &comment));
}

#[test]
fn comment_schema_requires_tags() {
    let comment = json!({
        "id": 1, "bug_id": 2, "text": "hi", "creator": "a@b.c",
        "creation_time": "2026-01-01T00:00:00Z", "count": 0,
        "is_private": false, "attachment_id": null,
    });
    assert!(!schema_accepts("comment", &comment));
}

#[test]
fn comment_schema_rejects_non_array_tags() {
    let comment = json!({
        "id": 1, "bug_id": 2, "text": "hi", "creator": "a@b.c",
        "creation_time": "2026-01-01T00:00:00Z", "count": 0,
        "is_private": false, "attachment_id": null,
        "tags": "needs-info",
    });
    assert!(!schema_accepts("comment", &comment));
}

#[test]
fn comment_schema_rejects_non_string_tag() {
    let comment = json!({
        "id": 1, "bug_id": 2, "text": "hi", "creator": "a@b.c",
        "creation_time": "2026-01-01T00:00:00Z", "count": 0,
        "is_private": false, "attachment_id": null,
        "tags": ["needs-info", 7],
    });
    assert!(!schema_accepts("comment", &comment));
}

#[test]
fn history_record_conforms() {
    let record = HistoryRecord {
        when: "2026-06-01T14:22:01Z".into(),
        who: "alice@example.com".into(),
        field: "status".into(),
        old_value: Some("NEW".into()),
        new_value: Some("ASSIGNED".into()),
        comment_id: Some(42),
    };
    // Single-ID output carries no `bug_id`.
    let single = to_value(&record);
    assert!(single.get("bug_id").is_none());
    assert!(schema_accepts("history", &single));
    // Maximal: multi-ID attribution plus a comment_id, so the closed-schema
    // bijection exercises every declared property.
    assert_conforms(
        "history",
        &to_value(&BugHistoryRecord { bug_id: 7, record }),
    );
}

#[test]
fn attachment_conforms() {
    let attachment: Attachment = serde_json::from_value(json!({
        "id": 1, "bug_id": 2, "file_name": "f.txt", "summary": "s",
        "content_type": "text/plain", "creator": "a@b.c",
        "creation_time": "t", "last_change_time": "t", "size": 10,
        "is_obsolete": false, "is_private": false, "is_patch": false,
        "data": "aGVsbG8=",
    }))
    .unwrap();
    assert_resource_conforms("attachment", &attachment);
}

#[test]
fn field_value_conforms() {
    // Maximal: the optional `can_change_to` populated so the schema's declared
    // property is exercised.
    let field_value: FieldValue = serde_json::from_value(json!({
        "name": "NEW", "sort_key": 0, "is_active": true,
        "can_change_to": [{"name": "ASSIGNED"}],
    }))
    .unwrap();
    assert_conforms("field-value", &to_value(&field_value));
}

#[test]
fn field_name_conforms() {
    // Closed schema, both keys always emitted: the bijection `assert_conforms`
    // enforces is exact here, with no optional property to leave unexercised.
    let row = FieldName {
        name: "status_whiteboard".into(),
        source: FieldNameSource::Server,
    };
    assert_conforms("field-name", &to_value(&row));
}

/// A single sample cannot exercise all permitted source values.
#[test]
fn field_name_source_enum_is_closed() {
    let schema = schema_for("field-name");
    assert_eq!(
        schema.pointer("/properties/source/enum").unwrap(),
        &json!([
            FieldNameSource::Server.as_str(),
            FieldNameSource::Bzr.as_str(),
            FieldNameSource::Both.as_str()
        ])
    );
}

#[test]
fn metadata_sort_key_schemas_are_nullable_bounded_integers() {
    let field = schema_for("field-value");
    let product = schema_for("product");
    let nodes = [
        field.pointer("/properties/sort_key").unwrap(),
        product
            .pointer("/properties/versions/items/properties/sort_key")
            .unwrap(),
        product
            .pointer("/properties/milestones/items/properties/sort_key")
            .unwrap(),
    ];

    let accepts = |node: &Value, value: &Value| {
        let types = node.get("type").and_then(Value::as_array).unwrap();
        let has_type = (value.is_null() && types.contains(&json!("null")))
            || ((value.as_i64().is_some() || value.as_u64().is_some())
                && types.contains(&json!("integer")));
        let number = value
            .as_i64()
            .map(i128::from)
            .or_else(|| value.as_u64().map(i128::from));
        has_type
            && number.is_none_or(|number| {
                number >= i128::from(node["minimum"].as_i64().unwrap())
                    && number <= i128::from(node["maximum"].as_u64().unwrap())
            })
    };

    for node in nodes {
        assert_eq!(node["type"], json!(["integer", "null"]));
        assert_eq!(node["minimum"], json!(i64::MIN));
        assert_eq!(node["maximum"], json!(u64::MAX));
        for value in [Value::Null, json!(i64::MIN), json!(u64::MAX)] {
            assert!(accepts(node, &value));
        }

        let mut wrong_type = node.clone();
        wrong_type["type"] = json!(["string", "null"]);
        assert!(!accepts(&wrong_type, &json!(-1)));
    }
}

#[test]
fn server_capabilities_conforms() {
    // Maximal: every nullable field (max_attachment_size, flag_types) populated so
    // the closed-schema bijection exercises all declared properties.
    let caps = ServerCapabilities {
        version: "5.0.4".to_string(),
        api_modes: vec!["rest".to_string(), "xmlrpc".to_string()],
        auth_modes: vec!["api_key".to_string()],
        max_attachment_size: Some(1_024_000),
        status_transitions: vec![StatusTransitionSummary {
            from: "NEW".to_string(),
            can_change_to: vec!["ASSIGNED".to_string()],
        }],
        flag_types: Some(vec![FlagTypeSummary {
            name: "review".to_string(),
            requestable: true,
            multiplicable: false,
        }]),
        custom_fields: vec![CustomFieldSummary {
            name: "cf_release".to_string(),
            field_type: "single_select".to_string(),
            values: vec!["1.0".to_string()],
        }],
        supports_comments: true,
        supports_attachments: true,
        supports_history: true,
        supports_flag_requests: true,
    };
    assert_conforms("server-capabilities", &to_value(&caps));
}

#[test]
fn component_conforms() {
    let component: Component = serde_json::from_value(json!({
        "id": 1, "name": "core", "description": "d", "is_active": true,
        "default_assignee": "a@b.c",
    }))
    .unwrap();
    assert_resource_conforms("component", &component);
}

#[test]
fn classification_conforms() {
    let classification: Classification = serde_json::from_value(json!({
        "id": 1, "name": "Unclassified", "description": "d", "sort_key": 0,
        "products": [{"id": 2, "name": "p", "description": "pd"}],
    }))
    .unwrap();
    assert_resource_conforms("classification", &classification);
}

#[test]
fn whoami_conforms() {
    // Maximal: every nullable identity field populated so the closed-schema
    // bijection exercises all declared properties.
    let output = WhoamiOutput {
        identity: WhoamiResponse {
            id: 1,
            name: Some("alice".into()),
            real_name: Some("Alice".into()),
            login: Some("alice@example.com".into()),
        },
        server_name: "prod".into(),
        auth_mode: AuthMode::ApiKey,
    };
    assert_conforms("whoami", &to_value(&output));
}

#[test]
fn whoami_schema_constrains_auth_mode_enum() {
    let schema = schema_for("whoami");
    let variants = schema
        .pointer("/properties/auth_mode/enum")
        .and_then(Value::as_array)
        .unwrap();
    for mode in ["api_key", "token", "anonymous"] {
        assert!(
            variants.contains(&Value::String(mode.into())),
            "whoami schema auth_mode enum must allow {mode}"
        );
    }
}

#[test]
fn user_conforms() {
    let user: BugzillaUser = serde_json::from_value(json!({
        "id": 1, "name": "alice", "real_name": "Alice", "email": "a@b.c",
        "groups": [{"id": 2, "name": "editbugs", "description": "d"}],
        "can_login": true,
    }))
    .unwrap();
    assert_resource_conforms("user", &user);
}

#[test]
fn group_conforms() {
    let group: GroupInfo = serde_json::from_value(json!({
        "id": 1, "name": "editbugs", "description": "d", "is_active": true,
        "membership": [{"id": 2, "name": "alice", "real_name": "Alice", "email": "a@b.c"}],
    }))
    .unwrap();
    assert_resource_conforms("group", &group);
}

#[test]
fn bug_object_is_open_and_documents_builtins() {
    // bug.json is intentionally open (additionalProperties: true) for flattened
    // custom fields, so conformance is trivial; assert the built-ins are still
    // documented so the schema stays useful.
    let schema = schema_for("bug");
    let props = schema.get("properties").and_then(Value::as_object).unwrap();
    for field in [
        "id",
        "summary",
        "status",
        "keywords",
        "groups",
        "estimated_time",
        "remaining_time",
        "custom_fields",
    ]
    .iter()
    .filter(|f| **f != "custom_fields")
    {
        assert!(props.contains_key(*field), "bug schema missing '{field}'");
    }
    assert_eq!(
        schema.get("additionalProperties").and_then(Value::as_bool),
        Some(true)
    );
}

// ── Registry / well-formedness ───────────────────────────────────────

#[test]
fn every_schema_is_wellformed_and_named_draft_2020_12() {
    let mut checked = 0_usize;
    for (name, body) in SCHEMAS {
        checked += 1;
        let schema: Value =
            serde_json::from_str(body).unwrap_or_else(|e| panic!("{name}: invalid JSON: {e}"));
        assert_supported_keywords(name, &schema);
        assert_eq!(
            schema.get("$schema").and_then(Value::as_str),
            Some("https://json-schema.org/draft/2020-12/schema"),
            "{name}: wrong or missing $schema"
        );
        assert!(
            schema.get("title").and_then(Value::as_str).is_some(),
            "{name}: missing title"
        );
        assert!(
            schema.get("type").is_some(),
            "{name}: missing top-level type"
        );
        assert!(
            body.ends_with('\n'),
            "{name}: schema file must end with a newline"
        );
    }
    assert!(checked > 0, "schema registry is empty");
}

// ── Command behavior ─────────────────────────────────────────────────

async fn run(name: Option<&str>, format: crate::types::OutputFormat) -> (CapturedIo, bool) {
    let mut io = CapturedIo::new();
    let ok = super::execute(
        name,
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None),
        &mut io.writers(),
    )
    .await
    .is_ok();
    (io, ok)
}

#[tokio::test]
async fn execute_prints_named_schema_verbatim() {
    let (io, ok) = run(Some("bug"), crate::types::OutputFormat::Json).await;
    assert!(ok);
    let parsed: Value = serde_json::from_str(io.out_str()).unwrap();
    assert_eq!(parsed.get("title").and_then(Value::as_str), Some("Bug"));
}

#[tokio::test]
async fn execute_named_schema_is_not_enveloped() {
    // `bzr schema <name>` emits the raw JSON-Schema document verbatim — it must
    // NOT be wrapped in the `{schema_version, data}` envelope (which would
    // corrupt the published schema document).
    let (io, ok) = run(Some("bug"), crate::types::OutputFormat::Json).await;
    assert!(ok);
    let parsed: Value = serde_json::from_str(io.out_str()).unwrap();
    assert!(
        parsed.get("schema_version").is_none(),
        "named schema document must not carry the envelope"
    );
    assert!(parsed.get("data").is_none());
    assert!(
        parsed.get("$schema").is_some(),
        "should be a raw schema doc"
    );
}

#[tokio::test]
async fn execute_unknown_schema_errors_with_available_list() {
    let (io, ok) = run(Some("nope"), crate::types::OutputFormat::Json).await;
    assert!(!ok);
    assert!(
        io.out_str().is_empty(),
        "nothing should be written on error"
    );
}

#[tokio::test]
async fn execute_list_json_is_array_of_names() {
    let (io, ok) = run(None, crate::types::OutputFormat::Json).await;
    assert!(ok);
    // `bzr schema` (list) flows through the success seam, so it is enveloped:
    // `{schema_version, data: [...names]}`.
    let parsed = crate::test_helpers::json_envelope_data(io.out_str());
    let names = parsed.as_array().unwrap();
    assert!(names.iter().any(|n| n == "attachment-update-input"));
    assert!(names.iter().any(|n| n == "bug"));
    assert!(names.iter().any(|n| n == "bug-adjacency"));
    assert!(names.iter().any(|n| n == "bug-create-input"));
    assert!(names.iter().any(|n| n == "bug-update-input"));
    assert!(names.iter().any(|n| n == "component-create-input"));
    assert!(names.iter().any(|n| n == "component-update-input"));
    assert!(names.iter().any(|n| n == "error"));
    assert!(names.iter().any(|n| n == "group-create-input"));
    assert!(names.iter().any(|n| n == "group-update-input"));
    assert!(names.iter().any(|n| n == "product-create-input"));
    assert!(names.iter().any(|n| n == "product-update-input"));
    assert!(names.iter().any(|n| n == "user-create-input"));
    assert!(names.iter().any(|n| n == "user-update-input"));
    assert!(names.iter().any(|n| n == "batch-result"));
}

#[tokio::test]
async fn execute_list_ndjson_is_one_name_per_line() {
    let (io, ok) = run(None, crate::types::OutputFormat::Ndjson).await;
    assert!(ok);
    let lines: Vec<&str> = io.out_str().lines().collect();
    assert_eq!(lines.len(), SCHEMAS.len());
    // Each line is a bare JSON string.
    for line in lines {
        let v: Value = serde_json::from_str(line).unwrap();
        assert!(v.is_string());
    }
}

#[tokio::test]
async fn execute_list_table_is_one_name_per_line() {
    let (io, ok) = run(None, crate::types::OutputFormat::Table).await;
    assert!(ok);
    assert_eq!(io.out_str().lines().count(), SCHEMAS.len());
}

#[test]
fn registry_is_sorted_and_unique() {
    let names: Vec<&str> = SCHEMAS.iter().map(|(n, _)| *n).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "SCHEMAS registry must stay sorted by name");
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        names.len(),
        "duplicate schema name in registry"
    );
}

#[test]
fn alias_see_also_schema() {
    let schema = schema_for("bug");
    for field in ["alias", "see_also"] {
        assert_eq!(schema["properties"][field]["type"], "array");
        assert_eq!(schema["properties"][field]["items"]["type"], "string");
    }
}

#[test]
fn bug_web_url_schema() {
    let urls = [crate::output::resources::bug::BugWebUrl {
        id: "42".into(),
        url: "https://bugs.example.test/show_bug.cgi?id=42".into(),
    }];
    let mut io = CapturedIo::new();
    crate::output::resources::bug::write_bug_web_urls(
        &urls,
        crate::types::OutputFormat::Json,
        io.writers().out,
    );
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_conforms("bug-web-url", &data[0]);
    for invalid in [
        json!({"id":"42"}),
        json!({"url":"https://bugs.example.test/"}),
        json!({"id":42,"url":"url"}),
        json!({"id":"42","url":false}),
        json!({"id":"42","url":"url","extra":true}),
    ] {
        assert!(
            !schema_accepts("bug-web-url", &invalid),
            "accepted {invalid}"
        );
    }
}

#[test]
fn compound_update_result_schema_rejects_invalid_recovery() {
    let valid = json!({"resource":"bug","action":"updated","id":42,
        "failed":[{"step":"comment_tags","error":"tag rejected"}]});
    assert!(schema_accepts("compound-update-result", &valid));
    assert_conforms(
        "compound-update-result",
        &to_value(&SingleUpdate {
            result: CompoundUpdateResult::new(
                42,
                vec![SubStepFailure::comment_tags("tag rejected")],
            ),
            updates: [UpdateRecord::confirmed(42, None)],
        }),
    );
    let schema = schema_for("compound-update-result");
    for invalid in [
        json!({"resource":"bug","action":"updated","failed":[{"step":"comment_tags","error":"x"}]}),
        json!({"resource":"bug","action":"updated","id":42,"failed":[]}),
        json!({"resource":"bug","action":"updated","id":"42","failed":[{"step":"comment_tags","error":"x"}]}),
        json!({"resource":"bug","action":"updated","id":42,"failed":[{"step":"comment","error":"x"}]}),
        json!({"resource":"bug","action":"updated","id":42,"failed":[{"step":"comment_tags"}]}),
    ] {
        assert!(!accepts(&schema, &invalid), "accepted {invalid}");
    }
}

#[test]
fn batch_error_details_schema_compatibility() {
    let fixtures = [
        (
            "batch-result",
            json!({"resource":"bug", "action":"updated", "succeeded":[1],
            "failed":[{"id":2,"error":"message"}]}),
        ),
        (
            "batch-create-result",
            json!({"resource":"bug", "action":"created", "created":[1],
            "failed":[{"index":1,"error":"message"}]}),
        ),
        (
            "multi-bug-view",
            json!({"bugs":[],"failed":[{"id":"alias","error":"message"}]}),
        ),
        (
            "attachment-upload-batch-result",
            json!({"resource":"attachment","action":"created",
            "size":1,"uploaded":[],"failed":[{"bug_id":2,"error":"message"}]}),
        ),
    ];
    for (name, mut value) in fixtures {
        assert!(schema_accepts(name, &value), "legacy {name}");
        value["failed"][0]["error_type"] = json!("api");
        value["failed"][0]["exit_code"] = json!(4);
        assert!(schema_accepts(name, &value), "typed {name}");
        for key in ["error_type", "exit_code"] {
            let mut missing = value.clone();
            missing["failed"][0].as_object_mut().unwrap().remove(key);
            assert!(!schema_accepts(name, &missing), "half pair {name} {key}");
        }
        for (key, invalid) in [
            ("error_type", json!(null)),
            ("error_type", json!(4)),
            ("exit_code", json!(null)),
            ("exit_code", json!("4")),
            ("exit_code", json!(0)),
            ("exit_code", json!(17)),
            ("unknown", json!(true)),
        ] {
            let mut malformed = value.clone();
            malformed["failed"][0][key] = invalid;
            assert!(!schema_accepts(name, &malformed), "invalid {name} {key}");
        }
    }
}

#[test]
fn batch_error_details_upload_schema_rejects_unattempted_identity() {
    let mut value = json!({
        "resource":"attachment", "action":"created", "size":1, "uploaded":[],
        "failed":[{"bug_id":3,"step":"not_attempted","error":"skipped"}]
    });
    let schema = "attachment-upload-batch-result";
    assert!(schema_accepts(schema, &value), "legacy skipped item");
    value["failed"][0]["error_type"] = json!("api");
    value["failed"][0]["exit_code"] = json!(4);
    assert!(
        !schema_accepts(schema, &value),
        "unattempted item has no typed cause"
    );
    value["failed"][0]["step"] = json!("comment_private");
    assert!(
        schema_accepts(schema, &value),
        "attempted follow-up failure"
    );
    value["failed"][0].as_object_mut().unwrap().remove("step");
    assert!(schema_accepts(schema, &value), "direct attempted failure");
}

#[tokio::test]
async fn config_update_server_preview_has_published_intent_schema() {
    let (_tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    crate::test_helpers::update_config_without_validation_at(&config, |c| {
        c.servers.insert(
            "test".into(),
            crate::config::ServerConfig {
                url: "https://example.test".into(),
                ..Default::default()
            },
        );
        Ok(())
    })
    .unwrap();
    let data = mutation_data(
        &config,
        &[
            "--dry-run",
            "config",
            "update-server",
            "test",
            "--email",
            "new@example.test",
        ],
    )
    .await;
    assert_conforms("dry-run-result", &data);
    let mut schema = schema_for("dry-run-result");
    assert!(
        schema["$defs"]["server_update_changes"].is_object(),
        "missing server preview definition"
    );
    schema = json!({"$defs": schema["$defs"], "$ref": "#/$defs/server_update_changes"});
    assert!(accepts(&schema, &data["changes"]));
    let mut leaking = data["changes"].clone();
    leaking["api_key"] = json!("synthetic");
    assert!(!accepts(&schema, &leaking));
    let legacy =
        json!({"resource":"server", "action":"dry-run", "ids":[], "changes":{"older":true}});
    assert!(schema_accepts("dry-run-result", &legacy));
}

#[test]
fn component_update_input_schema_admits_partial_nullable_objects() {
    let name = "component-update-input";
    for value in [
        json!({}),
        json!({"product":"P","component":"C"}),
        json!({"is_active":false}),
        json!({"product":null,"component":null,"description":null,
            "default_assignee":null,"is_active":null}),
        json!({"product":"P","component":"C","description":"D",
            "default_assignee":"owner@example.test","is_active":true}),
    ] {
        assert!(schema_accepts(name, &value), "rejected {value}");
    }
    for value in [
        json!([]),
        json!(null),
        json!(false),
        json!({"unknown":true}),
        json!({"product":42}),
        json!({"component":false}),
        json!({"description":false}),
        json!({"default_assignee":false}),
        json!({"is_active":"false"}),
    ] {
        assert!(!schema_accepts(name, &value), "accepted {value}");
    }
}

#[test]
fn attachment_update_input_schema_admits_partial_objects_and_its_example() {
    let name = "attachment-update-input";
    let example: serde_json::Map<_, _> = schema_for(name)["properties"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, property)| (key.clone(), property["examples"][0].clone()))
        .collect();
    for value in [
        json!({}),
        json!({"id":0,"is_private":false}),
        json!({"id":null,"summary":null,"file_name":null,"content_type":null,
            "is_obsolete":null,"is_patch":null,"is_private":null,"flags":[]}),
        Value::Object(example),
    ] {
        assert!(schema_accepts(name, &value), "rejected {value}");
    }
    for value in [
        json!([]),
        json!([{"id":1}]),
        json!(null),
        json!({"unknown":true}),
        json!({"id":"1"}),
        json!({"id":-1}),
        json!({"summary":false}),
        json!({"file_name":1}),
        json!({"content_type":1}),
        json!({"is_obsolete":"false"}),
        json!({"is_patch":0}),
        json!({"is_private":"true"}),
        json!({"flags":null}),
        json!({"flags":"review+"}),
        json!({"flags":[1]}),
    ] {
        assert!(!schema_accepts(name, &value), "accepted {value}");
    }
}

fn assert_mutation_schema(schema: &str, value: &Value) {
    assert_conforms(schema, value);
    for field in ["resource", "action"] {
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            !schema_accepts(schema, &missing),
            "{schema} accepts missing {field}"
        );
    }
    for (field, invalid) in [
        ("resource", json!("unknown")),
        ("action", json!("unknown")),
        ("extra", json!(true)),
    ] {
        let mut invalid_value = value.clone();
        invalid_value[field] = invalid;
        assert!(
            !schema_accepts(schema, &invalid_value),
            "{schema} accepts {field}"
        );
    }
}

#[test]
fn mutation_schema_owned_results() {
    use crate::output::resources::auth::AuthResult;
    use crate::output::resources::bug::{BugTagResult, ExternalBugResult};
    use crate::output::resources::component::{ComponentUpdateDryRunResult, ComponentUpdateResult};
    use crate::output::resources::config::ImportResult;
    use crate::output::result_types::{ActionKind, ResourceKind};
    use crate::types::component::UpdateComponentParams;

    let mut cases = vec![
        ("auth-result", to_value(&AuthResult::logged_in("named"))),
        ("auth-result", to_value(&AuthResult::logged_out("named"))),
        (
            "config-import-result",
            to_value(&ImportResult::new(1, 2, 3, "config.toml")),
        ),
        (
            "bug-tag-result",
            to_value(&BugTagResult::new(42, &["new".into()], &["old".into()])),
        ),
        (
            "bug-tag-result",
            to_value(&BugTagResult::new(42, &[], &["old".into()])),
        ),
        (
            "component-update-result",
            to_value(&ComponentUpdateResult::new("Product", "Core")),
        ),
        (
            "component-update-dry-run-result",
            to_value(&ComponentUpdateDryRunResult::new(&UpdateComponentParams {
                product: "Product",
                component: "Core",
                description: None,
                default_assignee: None,
                is_active: Some(false),
            })),
        ),
        (
            "attachment-download-batch-result",
            to_value(&AttachmentBatchResult {
                resource: ResourceKind::Attachment,
                action: ActionKind::Downloaded,
                out_dir: "out".into(),
                bug_results: vec![],
                attachment_results: vec![],
                summary: BatchSummary {
                    succeeded: 0,
                    failed: 0,
                    total_bytes: 0,
                },
            }),
        ),
    ];
    for action in [
        ActionKind::Created,
        ActionKind::Updated,
        ActionKind::Removed,
    ] {
        cases.push((
            "external-bug-result",
            to_value(&ExternalBugResult::new(42, 7, "EXT-1", action)),
        ));
    }
    for (schema, value) in cases {
        assert_mutation_schema(schema, &value);
    }
}

#[test]
fn mutation_schema_saved_results() {
    use crate::output::result_types::{ResourceKind, SavedResult};

    for resource in [ResourceKind::Template, ResourceKind::Query] {
        for verb in ["Saved", "Updated", "Deleted"] {
            let value = to_value(&SavedResult::new("named", verb, resource.clone()));
            assert_mutation_schema("saved-result", &value);
        }
    }
}

#[test]
fn mutation_schema_skills_results() {
    use crate::cli::AgentTarget;
    use crate::output::resources::skills::{SkillsDestinationResult, SkillsInstallResult};
    use crate::output::result_types::ResourceKind;

    for agent in [
        AgentTarget::Standard,
        AgentTarget::Bob,
        AgentTarget::Codex,
        AgentTarget::Claude,
        AgentTarget::All,
    ] {
        for project in [None, Some("/project".to_string())] {
            let result = SkillsInstallResult {
                resource: ResourceKind::Skills,
                action: "install".into(),
                agent,
                scope: if project.is_some() {
                    "project"
                } else {
                    "global"
                }
                .into(),
                project,
                destinations: ["agents", "claude"]
                    .into_iter()
                    .map(|layout| SkillsDestinationResult {
                        layout: layout.into(),
                        path: "/destination".into(),
                        installed: vec!["bzr-reference".into()],
                    })
                    .collect(),
            };
            assert_mutation_schema("skills-install-result", &to_value(&result));
        }
    }
}

#[test]
fn mutation_schema_skills_install_preview() {
    use crate::output::resources::skills::{
        DestinationPreview, PreviewAction, SkillPreview, SkillsInstallPreview, UnverifiedCheck,
        UnverifiedItem,
    };

    let skill = |action, reason: Option<&str>| SkillPreview {
        name: "bzr-reference".into(),
        action,
        reason: reason.map(str::to_owned),
    };
    let destination = |action, reason: Option<&str>, skills| DestinationPreview {
        layout: "agents".into(),
        path: "/destination".into(),
        action,
        reason: reason.map(str::to_owned),
        skills,
        unverified: [
            UnverifiedCheck::WriteAccess,
            UnverifiedCheck::Lock,
            UnverifiedCheck::StagingPermissions,
        ]
        .map(|check| UnverifiedItem {
            check,
            detail: "detail".into(),
        })
        .into(),
    };
    let preview = SkillsInstallPreview {
        resource: crate::output::result_types::ResourceKind::Skills,
        action: crate::output::result_types::ActionKind::DryRun,
        agent: crate::cli::AgentTarget::All,
        scope: "global".into(),
        project: None,
        refused: true,
        destinations: vec![
            destination(
                PreviewAction::Use,
                None,
                vec![
                    skill(PreviewAction::Create, None),
                    skill(PreviewAction::Replace, None),
                ],
            ),
            destination(PreviewAction::Create, None, vec![]),
            destination(
                PreviewAction::Refuse,
                Some("reason"),
                vec![skill(PreviewAction::Refuse, Some("reason"))],
            ),
        ],
    };
    let value = to_value(&preview);
    assert_mutation_schema("skills-install-preview", &value);
    for (pointer, invalid) in [
        ("/action", json!("install")),
        ("/destinations/0/action", json!("replace")),
        ("/destinations/0/reason", json!("reason")),
        ("/destinations/0/skills/0/action", json!("use")),
        ("/destinations/0/skills/0/reason", json!("reason")),
        ("/destinations/2/reason", json!(null)),
        ("/destinations/2/skills/0/reason", json!(null)),
        ("/destinations/0/unverified/0/check", json!("other")),
    ] {
        let mut record = value.clone();
        *record.pointer_mut(pointer).unwrap() = invalid;
        assert!(
            !schema_accepts("skills-install-preview", &record),
            "{pointer}"
        );
    }
}

#[test]
fn envelope_metadata_accepts_only_closed_applicable_shapes() {
    for meta in [
        json!({"truncated":false,"offset":0}),
        json!({"truncated":false,"limit":0,"offset":0}),
        json!({"truncated":true,"limit":2,"offset":10,"next_offset":12}),
        json!({"truncated":false,"limit":1000}),
        json!({"truncated":true,"categories":{"created":{"truncated":false,"limit":2,"offset":0},"cc":{"truncated":true,"limit":2,"offset":0,"next_offset":2}}}),
    ] {
        assert!(
            schema_accepts(
                "envelope",
                &json!({"schema_version":"4.0.26","data":[],"meta":meta})
            ),
            "{meta}"
        );
    }
    for meta in [
        json!(null),
        json!({}),
        json!({"truncated":"false","offset":0}),
        json!({"truncated":false,"offset":-1}),
        json!({"truncated":false,"offset":true}),
        json!({"truncated":false,"offset":0,"next_offset":1}),
        json!({"truncated":true,"offset":0,"limit":2}),
        json!({"truncated":true,"offset":0,"limit":0,"next_offset":0}),
        json!({"truncated":false,"limit":1000,"next_offset":1}),
        json!({"truncated":false,"categories":{"other":{"truncated":false,"offset":0}}}),
        json!({"truncated":false,"categories":{},"next_offset":1}),
        json!({"truncated":false,"categories":{}}),
        json!({"truncated":false,"categories":{"created":{"truncated":false,"offset":0}}}),
        json!({"truncated":false,"categories":{"cc":{"truncated":false,"offset":0}}}),
    ] {
        assert!(
            !schema_accepts(
                "envelope",
                &json!({"schema_version":"4.0.26","data":[],"meta":meta})
            ),
            "{meta}"
        );
    }
}

#[test]
fn skill_inventory_schema_enforces_fields_hash_and_commit() {
    for record in crate::skills::inventory::inventory().unwrap() {
        assert_conforms("skills-list", &to_value(&record));
    }
    let sample = json!({"name":"bzr-example", "description":"Example",
        "source_version":"0.11.1-dev", "source_commit":"unknown", "sha256":"a".repeat(64), "installations":[]});
    assert_conforms("skills-list", &sample);
    for commit in [
        "unknown",
        "aBcD0123",
        "abcdef0123456789abcdef0123456789abcdef0123",
    ] {
        let mut record = sample.clone();
        record["source_commit"] = json!(commit);
        assert!(schema_accepts("skills-list", &record));
    }
    for (field, values) in [
        (
            "sha256",
            vec![
                json!("a".repeat(63)),
                json!("a".repeat(65)),
                json!("A".repeat(64)),
                json!("g".repeat(64)),
                json!(format!("{}\n", "a".repeat(64))),
            ],
        ),
        (
            "source_commit",
            vec![
                json!(""),
                json!("1234567"),
                json!("not-a-commit"),
                json!("unknown\n"),
                json!("abcdef01\n"),
            ],
        ),
    ] {
        for value in values {
            let mut record = sample.clone();
            record[field] = value;
            assert!(!schema_accepts("skills-list", &record), "{record}");
        }
    }
    for field in [
        "name",
        "description",
        "source_version",
        "source_commit",
        "sha256",
        "installations",
    ] {
        let mut record = sample.clone();
        record.as_object_mut().unwrap().remove(field);
        assert!(!schema_accepts("skills-list", &record));
    }
    let mut extra = sample;
    extra["unknown_property"] = json!([]);
    assert!(!schema_accepts("skills-list", &extra));
}

#[test]
fn skill_inventory_schema_enforces_installations() {
    let mut record =
        serde_json::to_value(crate::skills::inventory::inventory().unwrap().remove(0)).unwrap();
    for layout in ["agents", "claude"] {
        for status in ["installed", "outdated", "missing", "foreign"] {
            record["installations"] = json!([{"layout":layout,"path":"/fixture/skill",
                "status":status}]);
            assert!(schema_accepts("skills-list", &record), "{record}");
        }
    }
    for (field, bad) in [
        ("layout", json!("codex")),
        ("path", json!("")),
        ("status", json!("unknown")),
        ("status", json!(null)),
        ("extra", json!(true)),
    ] {
        let mut invalid = record.clone();
        invalid["installations"][0][field] = bad;
        assert!(!schema_accepts("skills-list", &invalid), "{invalid}");
    }
    for field in ["layout", "path", "status"] {
        let mut invalid = record.clone();
        invalid["installations"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!schema_accepts("skills-list", &invalid));
    }
    for value in [json!(null), json!({}), json!([null]), json!([1])] {
        record["installations"] = value;
        assert!(!schema_accepts("skills-list", &record));
    }
}

// ── Local read commands (issue #1469) ────────────────────────────────

/// The `data` that a writer prints under `--json` without a field selection.
fn printed(write: impl FnOnce(&crate::validation::fields::FieldProjection, &mut Vec<u8>)) -> Value {
    let mut out = Vec::new();
    write(
        &crate::validation::fields::FieldProjection::none(),
        &mut out,
    );
    let mut envelope: Value = serde_json::from_slice(&out).unwrap();
    envelope["data"].take()
}

pub(super) fn assert_accepts(name: &str, value: &Value) {
    assert!(schema_accepts(name, value), "{name} rejected {value}");
}

/// Assert that `name` rejects `value` once `pointer` (an object in it) has `key`
/// set to `replacement`, or removed for `None`.
fn assert_rejects_edit(
    name: &str,
    value: &Value,
    pointer: &str,
    key: &str,
    replacement: Option<Value>,
) {
    let mut edited = value.clone();
    let object = edited
        .pointer_mut(pointer)
        .unwrap()
        .as_object_mut()
        .unwrap();
    match replacement {
        Some(replacement) => object.insert(key.to_owned(), replacement),
        None => object.remove(key),
    };
    assert_ne!(&edited, value, "{name}: the edit of {key} changed nothing");
    assert!(!schema_accepts(name, &edited), "{name} accepted {edited}");
}

pub(super) fn property_names(schema: &Value) -> std::collections::BTreeSet<&str> {
    schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

/// `config show` output for a config file that `Config::load_at` accepts.
fn shown_config(toml: &str) -> Value {
    let config: crate::config::Config = toml::from_str(toml).unwrap();
    config.validate().unwrap();
    let path = std::path::Path::new("/home/user/.config/bzr/config.toml");
    let view = crate::output::resources::config::ConfigView::from_config(&config, path);
    printed(|projection, out| {
        crate::output::resources::config::write_config(&view, OutputFormat::Json, projection, out);
    })
}

/// One server for each credential source, `auth_method_source` and TLS setting.
/// A new optional server key needs an entry here: a key that no server prints is not checked.
const EVERY_SERVER_SHAPE: &str = r#"
default_server = "env"
[servers.none]
url = "https://none.example"
[servers.inline]
url = "https://inline.example"
email = "user@example.com"
api_key = "stored-secret"
auth_method = "query_param"
auth_method_source = "pinned"
tls_insecure = true
[servers.env]
url = "https://env.example"
api_key_env = "BZR_KEY"
auth_method = "header"
auth_method_source = "differential-probe"
tls_ca_cert = "Cargo.toml"
[servers.command]
url = "https://command.example"
api_key_command = ["pass", "show", "bugzilla"]
auth_method = "header"
auth_method_source = "from-the-future"
tls_pin_sha256 = "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
tls_pin_issuer = "CN=Example CA"
[servers.keyring]
url = "https://keyring.example"
api_key_keyring = {}
[servers.keyring-account]
url = "https://keyring.example"
api_key_keyring = { service = "bzr", account = "me" }
[servers.token]
url = "https://token.example"
token = "stored-secret"
"#;

#[test]
fn local_read_schema_config_accepts_every_server_shape() {
    let shown = shown_config(EVERY_SERVER_SHAPE);
    assert_conforms("config", &shown);
    assert!(!shown.to_string().contains("stored-secret"));

    let servers = shown["servers"].as_object().unwrap();
    let printed_values = |key: &str| -> std::collections::BTreeSet<&str> {
        servers
            .values()
            .filter_map(|server| server[key].as_str())
            .collect()
    };
    let schema = schema_for("config");
    let server = &schema["$defs"]["server"];
    for key in ["api_key_source", "auth_method", "auth_method_source"] {
        let declared = server["properties"][key]["enum"].as_array().unwrap();
        assert_eq!(
            declared
                .iter()
                .filter_map(Value::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            printed_values(key),
            "{key}"
        );
    }
    let printed_keys: std::collections::BTreeSet<&str> = servers
        .values()
        .flat_map(|server| server.as_object().unwrap().keys().map(String::as_str))
        .collect();
    assert_eq!(property_names(server), printed_keys);

    let empty = shown_config("");
    assert_eq!(empty["default_server"], Value::Null);
    assert_accepts("config", &empty);
}

#[test]
fn local_read_schema_config_rejects_wrong_shapes_and_stored_keys() {
    let shown = shown_config(EVERY_SERVER_SHAPE);
    for key in ["config_file", "default_server", "servers"] {
        assert_rejects_edit("config", &shown, "", key, None);
    }
    for key in ["url", "email", "api_key", "api_key_source"] {
        assert_rejects_edit("config", &shown, "/servers/none", key, None);
    }
    assert_rejects_edit("config", &shown, "", "extra", Some(json!(1)));
    assert_rejects_edit("config", &shown, "", "servers", Some(json!([])));
    for (key, wrong) in [
        ("token", json!("stored-secret")),
        ("url", json!(null)),
        ("auth_method", json!("cookie")),
        ("tls_insecure", json!(false)),
    ] {
        assert_rejects_edit("config", &shown, "/servers/none", key, Some(wrong));
    }
    for server in ["inline", "token", "none"] {
        let pointer = format!("/servers/{server}");
        let stored = Some(json!("stored-secret"));
        assert_rejects_edit("config", &shown, &pointer, "api_key", stored);
    }
}

#[test]
fn local_read_schema_field_alias() {
    let rows = printed(|projection, out| {
        crate::output::resources::field::write_field_aliases(
            crate::types::FIELD_ALIASES,
            OutputFormat::Json,
            projection,
            None,
            out,
        );
    });
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), crate::types::FIELD_ALIASES.len());
    for row in rows {
        assert_conforms("field-alias", row);
    }
    assert_rejects_edit("field-alias", &rows[0], "", "api_name", None);
    assert_rejects_edit("field-alias", &rows[0], "", "extra", Some(json!("x")));
    assert_rejects_edit("field-alias", &rows[0], "", "alias", Some(json!(7)));
}

/// What `<resource> list` prints for a TOML table of entries, and what
/// `<resource> show` prints for each of them.
fn shown_templates(toml: &str) -> (Value, Vec<Value>) {
    use crate::output::resources::template::{write_template_detail, write_template_list};
    let entries: std::collections::HashMap<String, crate::types::template::BugTemplate> =
        toml::from_str(toml).unwrap();
    let list = printed(|projection, out| {
        write_template_list(&entries, OutputFormat::Json, projection, out);
    });
    let records = entries
        .iter()
        .map(|(name, entry)| {
            printed(|projection, out| {
                write_template_detail(name, entry, OutputFormat::Json, projection, out);
            })
        })
        .collect();
    (list, records)
}

fn shown_queries(toml: &str) -> (Value, Vec<Value>) {
    use crate::output::resources::query::{write_query_detail, write_query_list};
    let entries: std::collections::HashMap<String, crate::types::query::SavedQuery> =
        toml::from_str(toml).unwrap();
    let list = printed(|projection, out| {
        write_query_list(&entries, OutputFormat::Json, projection, out);
    });
    let records = entries
        .iter()
        .map(|(name, entry)| {
            printed(|projection, out| {
                write_query_detail(name, entry, OutputFormat::Json, projection, out);
            })
        })
        .collect();
    (list, records)
}

const FULL_TEMPLATE: &str = r#"
[full]
product = "p"
component = "c"
version = "v"
priority = "high"
severity = "low"
assignee = "a@example.com"
op_sys = "Linux"
rep_platform = "PC"
description = "d"
url = "not a url"
whiteboard = "w"
target_milestone = "M1"
deadline = "not a date"
cc = ["a"]
keywords = ["k"]
groups = ["g"]
flags = ["review?"]
"#;

#[test]
fn local_read_schema_template() {
    let (list, records) = shown_templates(FULL_TEMPLATE);
    assert_accepts("template-list", &list);
    let full = &records[0];
    assert_conforms("template", full);

    // Entries named like a field, one without stored keys and one with empty lists.
    let (sparse, records) = shown_templates("[product]\n[name]\ncc = []\n");
    assert_eq!(sparse, json!({"product": {}, "name": {}}));
    assert_accepts("template-list", &sparse);
    for record in &records {
        assert_accepts("template", record);
    }
    let (empty, _) = shown_templates("");
    assert_eq!(empty, json!({}));
    assert_accepts("template-list", &empty);

    assert_rejects_edit("template", full, "", "name", None);
    for (name, value, pointer) in [("template", full, ""), ("template-list", &list, "/full")] {
        for (key, wrong) in [
            ("extra", json!("x")),
            ("product", json!(["p"])),
            ("version", json!(null)),
            ("cc", json!("a")),
            ("flags", json!([1])),
            ("groups", json!([])),
        ] {
            assert_rejects_edit(name, value, pointer, key, Some(wrong));
        }
    }
    // A list entry has no `name`, and the list is not an array.
    assert_rejects_edit("template-list", &list, "/full", "name", Some(json!("full")));
    assert!(!schema_accepts("template-list", &json!([])));
}

const FULL_QUERY: &str = r#"
[full]
product = ["p"]
component = ["c"]
status = ["NEW"]
assignee = ["a"]
creator = ["b"]
priority = ["high"]
severity = ["low"]
quicksearch = "crash"
limit = 4294967295
fields = "id"
exclude_fields = "summary"
source_url = "not a url"
server = "gone"
raw_params = [["f1", "bug_id"], ["v1", ""]]
creation_time = "not a date"
last_change_time = "2026-01-01T00:00:00Z"
whiteboard = ["w"]
target_milestone = ["M1"]
version = ["v"]
op_sys = ["Linux"]
platform = ["PC"]
resolution = [""]
qa_contact = ["q"]
url = ["u"]
tags = ["t"]
order = "bug_id"
"#;

#[test]
fn local_read_schema_query() {
    let (list, records) = shown_queries(FULL_QUERY);
    assert_accepts("query-list", &list);
    let full = &records[0];
    assert_conforms("query", full);

    // An entry without filters still has its computed kind; a stored one is ignored.
    let (sparse, records) = shown_queries(
        "[product]\nkind = \"stale\"\n[name]\nquicksearch = \"\"\nlimit = 0\nstatus = []\n",
    );
    assert_eq!(
        sparse,
        json!({
            "product": {"kind": "list"},
            "name": {"kind": "search", "quicksearch": "", "limit": 0},
        })
    );
    assert_accepts("query-list", &sparse);
    for record in &records {
        assert_accepts("query", record);
    }
    let (empty, _) = shown_queries("");
    assert_eq!(empty, json!({}));
    assert_accepts("query-list", &empty);

    assert_rejects_edit("query", full, "", "name", None);
    for (name, value, pointer) in [("query", full, ""), ("query-list", &list, "/full")] {
        assert_rejects_edit(name, value, pointer, "kind", None);
        for (key, wrong) in [
            ("extra", json!("x")),
            ("kind", json!("filter")),
            ("product", json!("p")),
            ("status", json!([])),
            ("limit", json!(-1)),
            ("limit", json!("10")),
            ("order", json!(null)),
            ("raw_params", json!([["f1"]])),
            ("raw_params", json!([["f1", "bug_id", "x"]])),
            ("raw_params", json!([{"f1": "bug_id"}])),
        ] {
            assert_rejects_edit(name, value, pointer, key, Some(wrong));
        }
    }
    assert_rejects_edit("query-list", &list, "/full", "name", Some(json!("full")));
    assert!(!schema_accepts("query-list", &json!([])));
}

#[test]
fn local_read_schema_properties_match_field_lists() {
    use std::collections::BTreeSet;

    let declared = |fields: &[&'static str]| fields.iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(
        property_names(&schema_for("config")),
        declared(crate::output::resources::config::CONFIG_FIELDS)
    );
    assert_eq!(
        property_names(&schema_for("field-alias")),
        declared(crate::output::resources::field::FIELD_ALIAS_FIELDS)
    );
    for (record, list, fields) in [
        (
            "template",
            "template-list",
            crate::types::template::TEMPLATE_FIELDS,
        ),
        ("query", "query-list", crate::types::query::QUERY_FIELDS),
    ] {
        let mut record = schema_for(record);
        let list = schema_for(list);
        let entry = &list["additionalProperties"];
        assert_eq!(property_names(entry), declared(fields));

        // One entry has the same keys and constraints in both documents.
        let name = record["properties"].as_object_mut().unwrap().remove("name");
        assert_eq!(name.unwrap()["type"], "string");
        assert_eq!(record["properties"], entry["properties"]);
        assert_eq!(record["$defs"], list["$defs"]);
    }
}

// ── Links, server info and progress events (issue #1470) ─────────────

#[test]
fn link_server_progress_schema_bug_link() {
    use crate::types::bug::{BugLink, LinkRelation, BUG_LINK_FIELDS};

    let links: Vec<_> = LinkRelation::ALL
        .into_iter()
        .zip([Some("text".to_owned()), None].into_iter().cycle())
        .map(|(relation, text)| BugLink {
            id: 2,
            relation,
            direction: relation.direction(),
            depth: 10,
            summary: text.clone(),
            status: text,
        })
        .collect();
    let metadata = crate::output::pagination::ResultMetadata::Links {
        truncated: false,
        limit: crate::types::bug::LINKS_MAX_NODES,
    };
    let records = printed(|projection, out| {
        crate::output::resources::bug::write_bug_links(
            &links,
            &metadata,
            (OutputFormat::Json, projection),
            None,
            out,
        );
    });
    let records = records.as_array().unwrap();
    assert_eq!(records.len(), LinkRelation::ALL.len());
    for record in records {
        assert_conforms("bug-link", record);
        let reversed = if record["direction"] == "in" {
            "out"
        } else {
            "in"
        };
        assert_rejects_edit("bug-link", record, "", "direction", Some(json!(reversed)));
    }

    let schema = schema_for("bug-link");
    assert_eq!(
        property_names(&schema),
        BUG_LINK_FIELDS.iter().copied().collect()
    );
    for key in BUG_LINK_FIELDS {
        assert_rejects_edit("bug-link", &records[0], "", key, None);
    }
    for (key, wrong) in [
        ("extra", json!(1)),
        ("id", json!("2")),
        ("relation", json!("see_also")),
        ("depth", json!(0)),
        ("depth", json!(11)),
        ("summary", json!(1)),
        ("status", json!(["NEW"])),
    ] {
        assert_rejects_edit("bug-link", &records[0], "", key, Some(wrong));
    }
}

#[test]
fn link_server_progress_schema_server_info() {
    use crate::output::resources::server::{write_server_info, SERVER_INFO_FIELDS};

    let shown = |extensions: Value| {
        let response = crate::types::ServerInfoResponse {
            version: serde_json::from_value(json!({"version": "5.2+"})).unwrap(),
            extensions: serde_json::from_value(json!({"extensions": extensions})).unwrap(),
        };
        printed(|projection, out| {
            write_server_info(&response, OutputFormat::Json, projection, out);
        })
    };
    assert_conforms("server-info", &shown(json!({})));
    // A server can send more than the version; bzr does not print it.
    let info = shown(json!({"Voting": {"version": "1.0", "author": "x"}, "product": {}}));
    assert_conforms("server-info", &info);
    assert_eq!(info["extensions"]["Voting"], json!({"version": "1.0"}));
    assert_eq!(info["extensions"]["product"], json!({"version": null}));

    assert_eq!(
        property_names(&schema_for("server-info")),
        SERVER_INFO_FIELDS.iter().copied().collect()
    );
    for (pointer, key, wrong) in [
        ("", "version", None),
        ("", "extensions", None),
        ("", "version", Some(json!(null))),
        ("", "extensions", Some(json!([]))),
        ("", "extra", Some(json!(1))),
        ("/extensions", "Voting", Some(json!("1.0"))),
        ("/extensions/Voting", "version", None),
        ("/extensions/Voting", "version", Some(json!(1))),
        ("/extensions/Voting", "author", Some(json!("x"))),
    ] {
        assert_rejects_edit("server-info", &info, pointer, key, wrong);
    }
}

/// One line for each event and each metadata shape of `truncated`, from the real emitters.
fn emitted_events() -> Vec<Value> {
    use crate::output::pagination::{PageMetadata, ResultMetadata};
    use crate::output::progress;
    use crate::types::ProgressFormat::Ndjson;

    let window = |truncated, limit| PageMetadata::new(truncated, limit, None);
    let mut err = Vec::new();
    for metadata in [
        ResultMetadata::Search(PageMetadata::new(true, Some(1), Some(u32::MAX - 1))),
        ResultMetadata::Categories {
            truncated: true,
            categories: [
                ("assigned", window(false, None)),
                ("created", window(true, Some(2))),
                ("cc", window(false, Some(2))),
            ]
            .into(),
        },
        ResultMetadata::Categories {
            truncated: true,
            categories: [
                ("created", window(true, Some(2))),
                ("cc", window(true, Some(2))),
            ]
            .into(),
        },
        ResultMetadata::Links {
            truncated: true,
            limit: crate::types::bug::LINKS_MAX_NODES,
        },
    ] {
        progress::truncated_event(&metadata, &mut err);
    }
    progress::page_event(Some(Ndjson), &mut err, 1, 0);
    let counts = progress::BatchProgress {
        n: 1,
        total: 2,
        ok: 1,
        failed: 3,
    };
    progress::batch_event(Some(Ndjson), &mut err, &counts);
    progress::done_event(Some(Ndjson), &mut err, 0);
    for error in [
        crate::error::BzrError::config("x"),
        crate::error::BzrError::ResponseTooLarge {
            operation: "x".into(),
            limit_bytes: 1,
            status: None,
        },
    ] {
        progress::error_event(
            Some(Ndjson),
            &mut err,
            error.error_type(),
            error.exit_code(),
        );
    }
    String::from_utf8(err)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn link_server_progress_schema_events() {
    let name = "progress-event";
    let events = emitted_events();
    assert_eq!(events.len(), 9);
    for event in &events {
        assert_accepts(name, event);
        for key in event.as_object().unwrap().keys() {
            assert_rejects_edit(name, event, "", key, None);
            assert_rejects_edit(name, event, "", key, Some(json!([])));
        }
        assert_rejects_edit(name, event, "", "extra", Some(json!(1)));
        assert_rejects_edit(name, event, "", "event", Some(json!("other")));
        if event["event"] == "truncated" {
            assert_rejects_edit(name, event, "", "truncated", Some(json!(false)));
        }
    }

    let categories = events
        .iter()
        .find(|event| event["categories"]["assigned"].is_object())
        .unwrap();
    for (pointer, key, wrong) in [
        ("/categories", "created", None),
        ("/categories", "cc", None),
        ("/categories", "reported", Some(json!({}))),
        ("/categories/assigned", "next_offset", Some(json!(1))),
        ("/categories/created", "next_offset", None),
    ] {
        assert_rejects_edit(name, categories, pointer, key, wrong);
    }
}

#[test]
fn link_server_progress_schema_copies_envelope_metadata_rules() {
    let event = schema_for("progress-event");
    let envelope = schema_for("envelope");
    assert_eq!(
        event["$defs"]["page"]["oneOf"],
        envelope["$defs"]["page"]["oneOf"]
    );
    let shapes = envelope["properties"]["meta"]["oneOf"].as_array().unwrap();
    assert_eq!(shapes[0]["$ref"], "#/$defs/page");
    for (branch, shape) in [
        ("truncated_search", &envelope["$defs"]["page"]["oneOf"][1]),
        ("truncated_links", &shapes[1]),
        ("truncated_categories", &shapes[2]),
    ] {
        let mut expected = shape["properties"].clone();
        expected["event"] = json!({"const": "truncated"});
        expected["truncated"] = json!({"const": true});
        assert_eq!(event["$defs"][branch]["properties"], expected, "{branch}");
    }
}

/// Each command that prints one of these schemas, against a server that accepts every write.
#[tokio::test]
async fn resource_values_match_commands() {
    use wiremock::matchers::{method, path_regex};
    use wiremock::{Mock, ResponseTemplate};

    let (server, _tmp, config) = crate::test_helpers::setup_isolated_env().await;
    let id = json!({"id": 7, "ids": [7]});
    let updated = json!({"bugs": [], "attachments": [], "users": [], "groups": [], "products": []});
    let read = json!({"bugs": [{
        "id": 1, "summary": "s", "product": "P", "component": "C", "version": "1",
    }]});
    let comments = json!({"bugs": {"1": {"comments": []}}});
    // The first mock that matches answers, so the general ones come last.
    for (verb, path, body) in [
        ("PUT", "/tags$", json!(["new"])),
        ("GET", "/comment$", comments),
        ("POST", "", id),
        ("PUT", "", updated),
        ("GET", "", read),
    ] {
        Mock::given(method(verb))
            .and(path_regex(path))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
    }

    let commands = vec![
        ("action-result", "bug create --product P --component C --summary s --description d --version 1 --op-sys All --platform All"),
        ("action-result", "bug clone 1 --no-comment"),
        ("action-result", "bug update 1 --priority high"),
        ("action-result", "comment add 1 --body text"),
        ("action-result", "attachment update 7 --obsolete"),
        ("action-result", "user create --email a@example.com"),
        ("action-result", "user update a@example.com --real-name A"),
        ("action-result", "group create --name g --description d"),
        ("action-result", "group update g --description d"),
        ("action-result", "product create --name P --description d"),
        ("action-result", "product update P --description d"),
        ("action-result", "component create --product P --name C --description d --default-assignee a@example.com"),
        ("tag-result", "comment tag 7 --add new"),
        ("config-result", "config set-server extra --url https://extra.example --api-key-env CARGO_MANIFEST_DIR"),
        ("config-result", "config update-server extra --email a@example.com"),
        ("config-result", "config set-default test"),
        ("config-result", "config rename-server extra other"),
        ("config-result", "config remove-server other"),
    ];
    #[cfg(feature = "keyring")]
    crate::credentials::keyring::install_test_store();
    #[cfg(feature = "keyring")]
    let commands = [
        commands,
        vec![
            (
                "config-result",
                "config migrate-to-keyring test --service schema-1470",
            ),
            (
                "config-result",
                "config set-keyring test --service schema-1470 --api-key-env CARGO_MANIFEST_DIR",
            ),
            ("config-result", "config unset-keyring test"),
        ],
    ]
    .concat();

    let mut emitted = std::collections::BTreeMap::new();
    for (schema, command) in commands {
        let args: Vec<_> = std::iter::once("--yes").chain(command.split(' ')).collect();
        let data = mutation_data(&config, &args).await;
        assert_accepts(schema, &data);
        emitted
            .entry(schema)
            .or_insert_with(std::collections::BTreeSet::new)
            .insert(data["resource"].as_str().unwrap().to_owned());
    }
    for (schema, resources) in emitted {
        let allowed: std::collections::BTreeSet<String> =
            serde_json::from_value(schema_for(schema)["properties"]["resource"]["enum"].clone())
                .unwrap();
        assert_eq!(allowed, resources, "{schema}");
    }
}

#[test]
fn possible_duplicates_schema_requires_candidate_fields() {
    let name = "duplicate-candidate";
    let sample = serde_json::to_value(crate::types::bug::DuplicateCandidate {
        id: 7,
        summary: "First".into(),
        status: "NEW".into(),
        resolution: String::new(),
    })
    .unwrap();
    assert!(SCHEMAS.iter().any(|(n, _)| *n == name));
    assert_conforms(name, &sample);
    for key in ["id", "summary", "status", "resolution"] {
        let mut partial = sample.clone();
        partial.as_object_mut().unwrap().remove(key);
        assert!(!schema_accepts(name, &partial));
    }
    assert_eq!(crate::output::SCHEMA_VERSION, "4.0.26");
}

#[test]
fn query_departure_schema() {
    use crate::types::query::{Departure, DepartureOutcome};

    let mut data = json!({"entered":[],"left":[1],"changed":[]});
    let valid = |data: &Value| schema_accepts("query-comparison", data);
    assert!(valid(&data));
    data["departures"] = json!([{"id":1,"outcome":"inaccessible"}]);
    assert!(!valid(&data));
    data["departure_limit_reached"] = json!(false);
    assert!(valid(&data));
    data["departures"][0]["current"] = json!({});
    assert!(!valid(&data));
    for outcome in [
        DepartureOutcome::Failed {
            operation: "history",
            error: "http",
        },
        DepartureOutcome::Undetermined { error: "auth" },
    ] {
        data["departures"][0] = json!(Departure { id: 1, outcome });
        assert_conforms("query-comparison", &data);
        data["departures"][0]
            .as_object_mut()
            .unwrap()
            .remove("error");
        assert!(!valid(&data));
    }
    data["departures"][0] = json!({"id":1,"outcome":"visible","current":{"status":"NEW",
    "resolution":null,"product":"P","version":["1"],"target_milestone":null},
    "history":{"recorded":[{"who":"a","when":"2026-02-28T12:34:56Z","changes":[
        {"field_name":"status","removed":"NEW","added":"RESOLVED","attachment_id":null}
    ]}]}});
    assert_conforms("query-comparison", &data);
    data["departures"][0]["history"] = json!("unsupported");
    assert!(valid(&data));
    data["departures"][0]["history"] = Value::Null;
    assert!(!valid(&data));
}

#[test]
fn flag_request_schema_covers_targets_and_both_parties() {
    let name = "flag-request";
    let mut row = json!({"bug_id":7, "attachment_id":null, "flag":"review",
        "direction":"outgoing", "other_party":null, "modification_date":"2026-01-01T00:00:00Z"});
    assert!(SCHEMAS.iter().any(|(n, _)| *n == name));
    assert_conforms(name, &row);
    row["direction"] = json!("incoming");
    row["other_party"] = json!("a@example.org");
    row["attachment_id"] = json!(5);
    assert_conforms(name, &row);
    for key in row.as_object().unwrap().keys() {
        let mut partial = row.clone();
        partial.as_object_mut().unwrap().remove(key);
        assert!(!schema_accepts(name, &partial));
    }
    row["direction"] = json!("both");
    assert!(!schema_accepts(name, &row));
}

#[test]
fn blockers_schema_checks_evidence() {
    let mut report = json!({
        "root": 1, "complete": false,
        "blockers": [{"id": 2, "status": "NEW", "summary": null,
            "path": [1, 2], "has_open_blockers": null}],
        "issues": [{"kind": "inaccessible", "path": [1,2,3], "detail": "Access denied"}]
    });
    assert_conforms("bug-blockers", &report);
    report["issues"][0]["kind"] = json!("clear");
    assert!(!schema_accepts("bug-blockers", &report));
    report["issues"] = json!([]);
    let mut omitted = report.clone();
    omitted["blockers"][0]
        .as_object_mut()
        .unwrap()
        .remove("has_open_blockers");
    assert!(!schema_accepts("bug-blockers", &omitted));
    report["blockers"][0]["path"] = json!([]);
    assert!(!schema_accepts("bug-blockers", &report));
}

#[test]
fn receipt_schema_requires_explicit_complete_evidence() {
    let schema = "bug-update-record";
    let full = json!({"id":42,"outcome":"confirmed","receipt":{
        "changes":{"summary":{"added":"new","removed":"old"}},
        "last_change_time":"2026-02-03T04:05:06Z"}});
    assert_conforms(schema, &full);
    for outcome in ["confirmed", "failed", "unknown"] {
        assert!(schema_accepts(
            schema,
            &json!({"id":42,"outcome":outcome,"receipt":null})
        ));
    }
    for invalid in [
        json!({"id":42,"outcome":"confirmed"}),
        json!({"id":42,"outcome":"ok","receipt":null}),
        json!({"id":42,"outcome":"failed","receipt":full["receipt"]}),
        json!({"id":42,"outcome":"unknown","receipt":full["receipt"]}),
        json!({"id":42,"outcome":"confirmed","receipt":{"changes":{}}}),
        json!({"id":42,"outcome":"confirmed","receipt":{
            "changes":{"summary":{"added":"new"}},"last_change_time":"2026-02-03T04:05:06Z"}}),
    ] {
        assert!(!schema_accepts(schema, &invalid), "accepted {invalid}");
    }
}

#[test]
fn receipt_schema_covers_single_write_errors() {
    use crate::error::{BzrError, DispatchError};
    let error = DispatchError::from(BzrError::BugUpdate {
        id: 42,
        redirected: false,
        source: Box::new(BzrError::Api {
            code: 115,
            message: "denied".into(),
        }),
    });
    let mut detail = error.structured_detail();
    detail.insert("type".into(), error.error_type().into());
    detail.insert("message".into(), error.to_string().into());
    detail.insert("exit_code".into(), error.exit_code().into());
    let mut envelope = json!({"error":detail});
    assert!(schema_accepts("error", &envelope));
    envelope["schema_version"] = json!(crate::output::SCHEMA_VERSION);
    assert!(schema_accepts("error", &envelope));
    for invalid in [
        json!([]),
        json!([{"id":42, "outcome":"failed"}]),
        json!([{"id":42, "outcome":"unknown", "receipt":{}}]),
    ] {
        envelope["error"]["updates"] = invalid;
        assert!(!schema_accepts("error", &envelope));
    }
}

#[test]
fn receipt_file_header_requires_server_version_and_distinct_ids() {
    let schema = "bug-update-receipt-header";
    let header = json!({"version":1,"server":"https://example.org/bugs","ids":[7,2]});
    assert_conforms(schema, &header);
    for key in ["version", "server", "ids"] {
        let mut partial = header.clone();
        partial.as_object_mut().unwrap().remove(key);
        assert!(!schema_accepts(schema, &partial));
    }
    for (key, invalid) in [
        ("version", json!(2)),
        ("server", json!("")),
        ("ids", json!([])),
        ("ids", json!([7, 2, 7])),
        ("ids", json!([-1])),
    ] {
        let mut data = header.clone();
        data[key] = invalid;
        assert!(!schema_accepts(schema, &data), "accepted {data}");
    }
}

#[test]
fn collision_evidence_schema_covers_single_errors_and_batch_rows() {
    let evidence = json!({
        "fields":{"status":"available", "entries":[{
            "when":"2026-06-01T10:01:00Z","who":"a","field":"summary","removed":null,"added":"x"
        }]},
        "comments":{"status":"available","entries":[{
            "when":"2026-06-01T10:02:00Z","who":"b","id":7
        }]}
    });
    let accepts_both = |v: &Value| {
        let single =
            json!({"error":{"type":"collision","message":"stale","exit_code":14,"evidence":v}});
        let batch = json!({"resource":"bug","action":"updated","succeeded":[],
            "failed":[{"id":1,"error":"stale","error_type":"collision","exit_code":14,"evidence":v}]});
        (
            schema_accepts("error", &single),
            schema_accepts("batch-result", &batch),
        )
    };
    assert_eq!(accepts_both(&evidence), (true, true));
    assert_eq!(
        accepts_both(&json!({"fields":{"status":"empty"},
        "comments":{"status":"unavailable","reason":"missing"}})),
        (true, true)
    );
    for bad in [
        json!({}),
        json!({"status":"available","entries":[]}),
        json!({"status":"unavailable"}),
        json!({"status":"empty","entries":[]}),
        evidence["fields"].clone(),
    ] {
        assert_eq!(
            accepts_both(&json!({"fields":evidence["fields"], "comments":bad})),
            (false, false)
        );
    }
    assert_eq!(crate::output::SCHEMA_VERSION, "4.0.26");
}

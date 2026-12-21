#![expect(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::commands::runtime::input::from_json::JsonOneOrMany;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::BzrError;
use crate::types::{OutputFormat, ProgressFormat};

use super::JsonCreateBug;

fn sample_create_params() -> crate::types::bug::CreateBugParams {
    crate::types::bug::CreateBugParams {
        product: "P".into(),
        component: "C".into(),
        summary: "S".into(),
        version: "unspecified".into(),
        ..Default::default()
    }
}

/// Pair create params with an empty compound plan (no comment/attachments) for
/// the batch driver, whose signature now carries per-element plans.
fn plain(
    params: crate::types::bug::CreateBugParams,
) -> (
    crate::types::bug::CreateBugParams,
    crate::commands::bug::compound::CompoundPlan,
) {
    (
        params,
        crate::commands::bug::compound::CompoundPlan {
            comment: None,
            attachments: vec![],
            comment_tags: vec![],
        },
    )
}

#[tokio::test]
async fn batch_create_emits_batch_then_done() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&mock)
        .await;
    let prepared = vec![plain(sample_create_params()), plain(sample_create_params())];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_progress(Some(ProgressFormat::Ndjson))
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    super::create_batch_from_json(prepared, &ctx, &mut io.writers())
        .await
        .unwrap();
    assert_eq!(
        io.err_str().lines().collect::<Vec<_>>(),
        vec![
            "{\"event\":\"batch\",\"n\":1,\"total\":2,\"ok\":1,\"failed\":0}",
            "{\"event\":\"batch\",\"n\":2,\"total\":2,\"ok\":2,\"failed\":0}",
            "{\"event\":\"done\",\"fetched\":2}",
        ]
    );
}

#[tokio::test]
async fn batch_error_details_batch_create_partial_failure_emits_no_done() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    // First POST succeeds (single use); the second falls through to a 500.
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .up_to_n_times(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;
    let prepared = vec![plain(sample_create_params()), plain(sample_create_params())];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_progress(Some(ProgressFormat::Ndjson))
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    let res = super::create_batch_from_json(prepared, &ctx, &mut io.writers()).await;
    assert!(res.is_err(), "partial failure exits non-zero");
    let err = io.err_str();
    assert!(
        err.contains("\"event\":\"batch\""),
        "per-item events still emit"
    );
    assert!(
        !err.contains("\"event\":\"done\""),
        "no done on partial failure"
    );
    assert_eq!(res.unwrap_err().exit_code(), 11);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["failed"][0]["error_type"], "http");
    assert_eq!(data["failed"][0]["exit_code"], 5);
}

fn schema_value(name: &str) -> serde_json::Value {
    let (_, body) = crate::commands::schema::SCHEMAS
        .iter()
        .find(|(schema_name, _)| *schema_name == name)
        .unwrap_or_else(|| panic!("schema '{name}' is not registered"));
    serde_json::from_str(body).unwrap_or_else(|err| panic!("schema '{name}' is invalid: {err}"))
}

fn schema_object_properties(
    name: &str,
    def_name: &str,
) -> serde_json::Map<String, serde_json::Value> {
    let pointer = format!("/$defs/{def_name}/properties");
    schema_value(name)
        .pointer(&pointer)
        .and_then(serde_json::Value::as_object)
        .unwrap_or_else(|| panic!("schema '{name}' missing {pointer}"))
        .clone()
}

fn parser_fields_from_unknown_error<T>() -> BTreeSet<String>
where
    T: serde::de::DeserializeOwned,
{
    let err = match serde_json::from_value::<T>(serde_json::json!({
        "__bzr_unknown_field__": true,
    })) {
        Ok(_) => panic!("unknown sentinel field unexpectedly parsed"),
        Err(err) => err.to_string(),
    };
    let expected = err
        .split_once("expected ")
        .unwrap_or_else(|| panic!("serde error did not list expected fields: {err}"))
        .1;
    expected
        .split('`')
        .skip(1)
        .step_by(2)
        .map(ToString::to_string)
        .collect()
}

#[test]
fn bug_create_input_schema_matches_parser_keys() {
    let schema_keys: BTreeSet<String> =
        schema_object_properties("bug-create-input", "bugCreateInputObject")
            .keys()
            .cloned()
            .collect();
    let parser_keys = parser_fields_from_unknown_error::<JsonCreateBug>();

    assert_eq!(schema_keys, parser_keys);
}

#[test]
fn bug_create_input_schema_examples_parse() {
    for (key, property_schema) in
        schema_object_properties("bug-create-input", "bugCreateInputObject")
    {
        let example = property_schema
            .get("examples")
            .and_then(serde_json::Value::as_array)
            .and_then(|examples| examples.first())
            .unwrap_or_else(|| panic!("bug-create-input property '{key}' missing example"))
            .clone();
        let mut object = serde_json::Map::new();
        object.insert(key.clone(), example);

        serde_json::from_value::<JsonCreateBug>(serde_json::Value::Object(object))
            .unwrap_or_else(|err| panic!("schema example for '{key}' did not parse: {err}"));
    }
}

#[test]
fn platform_input_rejects_removed_alias() {
    let canonical: JsonCreateBug = serde_json::from_value(serde_json::json!({
        "platform": "x86_64"
    }))
    .unwrap();
    assert_eq!(canonical.platform.as_deref(), Some("x86_64"));

    let error = serde_json::from_value::<JsonCreateBug>(serde_json::json!({
        "rep_platform": "PC"
    }))
    .unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn bug_create_input_schema_documents_array_form() {
    let schema = schema_value("bug-create-input");
    let one_of = schema
        .get("oneOf")
        .and_then(serde_json::Value::as_array)
        .unwrap_or_else(|| panic!("bug-create-input schema missing oneOf"));
    let array_branch = one_of
        .iter()
        .find(|branch| branch.get("type").and_then(serde_json::Value::as_str) == Some("array"))
        .unwrap_or_else(|| panic!("bug-create-input schema does not document array input"));

    assert_eq!(
        array_branch
            .get("minItems")
            .and_then(serde_json::Value::as_u64),
        Some(1)
    );
}

#[test]
fn missing_required_field_attributes_the_field() {
    let err = JsonCreateBug::default().into_params().unwrap_err();
    let d = err.structured_detail();
    assert_eq!(
        d.get("field").and_then(serde_json::Value::as_str),
        Some("product"),
        "missing-required error names the field: {d:?}"
    );
    assert!(
        !d.contains_key("value"),
        "value is absent for a missing field: {d:?}"
    );
}

#[test]
fn parse_one_or_many_rejects_non_object_scalar() {
    let err = crate::commands::runtime::input::from_json::parse_one_or_many::<JsonCreateBug>("42")
        .unwrap_err();
    assert!(matches!(err, BzrError::InputValidation { .. }));
}

#[test]
fn parse_one_or_many_rejects_malformed_json() {
    let err =
        crate::commands::runtime::input::from_json::parse_one_or_many::<JsonCreateBug>("{not json")
            .unwrap_err();
    match err {
        BzrError::InputValidation { message: msg, .. } => {
            assert!(msg.contains("invalid JSON"), "{msg}");
        }
        other => panic!("expected InputValidation, got {other:?}"),
    }
}

#[test]
fn parse_one_or_many_preserves_object_and_array_shapes() {
    assert!(matches!(
        crate::commands::runtime::input::from_json::parse_one_or_many::<JsonCreateBug>(
            r#"{"product":"P"}"#
        )
        .unwrap(),
        JsonOneOrMany::One(_)
    ));
    match crate::commands::runtime::input::from_json::parse_one_or_many::<JsonCreateBug>(
        r#"[{"product":"P"},{"product":"Q"}]"#,
    )
    .unwrap()
    {
        JsonOneOrMany::Many(v) => assert_eq!(v.len(), 2),
        JsonOneOrMany::One(_) => panic!("array should parse as Many"),
    }
    // A 1-element array stays Many, so output shape follows input shape.
    assert!(matches!(
        crate::commands::runtime::input::from_json::parse_one_or_many::<JsonCreateBug>(
            r#"[{"product":"P"}]"#
        )
        .unwrap(),
        JsonOneOrMany::Many(_)
    ));
}

#[test]
fn json_groups_omitted_preserves_absence() {
    let input: JsonCreateBug = serde_json::from_value(serde_json::json!({
        "product": "P", "component": "C", "summary": "S"
    }))
    .unwrap();

    let params = input.into_params().unwrap();
    let json = serde_json::to_value(params).unwrap();
    assert!(json.get("groups").is_none());
}

#[test]
fn json_groups_empty_array_preserves_presence() {
    let input: JsonCreateBug = serde_json::from_value(serde_json::json!({"groups": []})).unwrap();

    assert_eq!(input.groups.into_option(), Some(vec![]));
}

#[test]
fn json_groups_non_empty_array_preserves_values() {
    let input: JsonCreateBug =
        serde_json::from_value(serde_json::json!({"groups": ["security"]})).unwrap();

    assert_eq!(input.groups.into_option(), Some(vec!["security".into()]));
}

#[test]
fn json_groups_rejects_null() {
    let err =
        serde_json::from_value::<JsonCreateBug>(serde_json::json!({"groups": null})).unwrap_err();

    assert!(err.to_string().contains("null"), "error was: {err}");
}

#[test]
fn json_groups_non_empty_cli_override_replaces_json_groups() {
    let json: JsonCreateBug =
        serde_json::from_value(serde_json::json!({"groups": ["json-group"]})).unwrap();
    let mut args = from_json_args("input.json");
    args.create_fields.groups = vec!["cli-group".into()];

    let merged = super::overlay_cli(json, &args, &crate::types::bug::ExtraBugFields::new(), None);

    assert_eq!(merged.groups.into_option(), Some(vec!["cli-group".into()]));
}

#[test]
fn comment_tags_require_a_description() {
    let mut input: JsonCreateBug = serde_json::from_value(serde_json::json!({
        "product": "P", "component": "C", "summary": "S", "comment_tags": ["triaged"]
    }))
    .unwrap();

    let err = input.take_plan().unwrap_err();
    assert!(matches!(
        err,
        BzrError::InputValidation { message: ref m, .. } if m.contains("--comment-tag")
    ));
}

#[test]
fn comment_tags_land_in_the_compound_plan_with_description() {
    let mut input: JsonCreateBug = serde_json::from_value(serde_json::json!({
        "product": "P", "component": "C", "summary": "S", "description": "d",
        "comment_tags": ["triaged", "needs-review"]
    }))
    .unwrap();

    let plan = input.take_plan().unwrap();
    assert_eq!(plan.comment_tags, vec!["triaged", "needs-review"]);
    // take_plan leaves the scalar description intact for into_params.
    let params = input.into_params().unwrap();
    assert_eq!(params.description.as_deref(), Some("d"));
}

#[test]
fn comment_tags_non_empty_cli_flag_replaces_json() {
    let json: JsonCreateBug = serde_json::from_value(serde_json::json!({
        "description": "d", "comment_tags": ["json-tag"]
    }))
    .unwrap();
    let mut args = from_json_args("input.json");
    args.comment_tag = vec!["cli-tag".into()];

    let merged = super::overlay_cli(json, &args, &crate::types::bug::ExtraBugFields::new(), None);

    assert_eq!(merged.comment_tags, vec!["cli-tag".to_string()]);
}

// ── Compound --from-json (comment / attachments) ─────────────────────

#[test]
fn compound_keys_default_to_absent_and_yield_empty_plan() {
    let mut entry: JsonCreateBug = serde_json::from_value(serde_json::json!({
        "product": "P", "component": "C", "summary": "S"
    }))
    .unwrap();
    let plan = entry.take_plan().unwrap();
    assert!(plan.is_empty());
}

#[test]
fn compound_empty_comment_body_is_rejected() {
    let mut entry: JsonCreateBug = serde_json::from_value(serde_json::json!({
        "product": "P", "component": "C", "summary": "S",
        "comment": {"body": "   "}
    }))
    .unwrap();
    let err = entry.take_plan().unwrap_err();
    assert_eq!(err.exit_code(), 7);
    assert!(matches!(err, BzrError::InputValidation { .. }));
}

#[test]
fn compound_comment_unknown_key_is_rejected() {
    let err = serde_json::from_value::<JsonCreateBug>(serde_json::json!({
        "product": "P", "component": "C", "summary": "S",
        "comment": {"body": "x", "bogus": true}
    }))
    .unwrap_err();
    assert!(err.to_string().contains("bogus"), "error was: {err}");
}

#[tokio::test]
async fn batch_error_details_array_sub_step_failure_suppresses_done_event() {
    // ADR-0011: `done` must be suppressed on ANY partial failure, including a
    // sub-step failure (bug created, comment POST fails) — a different code path
    // from a create failure. Reject the comment after the bug was created.
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 20})))
        .up_to_n_times(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 21})))
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/21/comment"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;
    let prepared = vec![
        plain(sample_create_params()),
        (
            sample_create_params(),
            crate::commands::bug::compound::CompoundPlan {
                comment: Some(crate::types::comment::AddCommentParams {
                    text: "note".into(),
                    is_private: false,
                }),
                attachments: vec![],
                comment_tags: vec![],
            },
        ),
    ];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_progress(Some(ProgressFormat::Ndjson))
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    let res = super::create_batch_from_json(prepared, &ctx, &mut io.writers()).await;
    assert!(res.is_err(), "sub-step failure exits non-zero");
    let stderr = io.err_str();
    assert!(
        stderr.contains("\"event\":\"batch\""),
        "per-item batch events still emit: {stderr}"
    );
    assert!(
        !stderr.contains("\"event\":\"done\""),
        "no done event on a sub-step partial failure: {stderr}"
    );
    assert_eq!(res.unwrap_err().exit_code(), 11);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["failed"][0]["error_type"], "http");
    assert_eq!(data["failed"][0]["exit_code"], 5);
}

#[tokio::test]
async fn array_one_good_one_failing_comment_exits_11() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 10})))
        .up_to_n_times(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 11})))
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/11/comment"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;
    let prepared = vec![
        plain(sample_create_params()),
        (
            sample_create_params(),
            crate::commands::bug::compound::CompoundPlan {
                comment: Some(crate::types::comment::AddCommentParams {
                    text: "note".into(),
                    is_private: false,
                }),
                attachments: vec![],
                comment_tags: vec![],
            },
        ),
    ];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    let err = super::create_batch_from_json(prepared, &ctx, &mut io.writers())
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 11);
    assert!(io.err_str().contains("11"), "stderr: {}", io.err_str());
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    let created: Vec<u64> = data["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(created, vec![10, 11]);
    assert_eq!(data["failed"][0]["index"], 1);
    assert_eq!(data["failed"][0]["bug_id"], 11);
    assert_eq!(data["failed"][0]["step"], "comment");
}

fn from_json_args(path: &str) -> crate::cli::CreateArgs {
    crate::cli::CreateArgs {
        from_json: Some(path.to_string()),
        template: None,
        product: None,
        component: None,
        summary: None,
        version: None,
        description: None,
        description_file: None,
        priority: None,
        severity: None,
        assignee: None,
        op_sys: None,
        platform: None,
        blocks: vec![],
        depends_on: vec![],
        with_comment: None,
        with_comment_file: None,
        with_comment_private: false,
        with_attachment: vec![],
        attachment_description: vec![],
        comment_tag: vec![],
        create_fields: crate::cli::CreateFieldArgs::default(),
    }
}

#[tokio::test]
async fn array_with_bad_attachment_file_creates_nothing() {
    let (mock, tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    // Any create POST is a failure: phase-1 validation must abort first.
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 1})))
        .expect(0)
        .mount(&mock)
        .await;
    let payload = serde_json::json!([
        {"product": "P", "component": "C", "summary": "good"},
        {"product": "P", "component": "C", "summary": "bad",
         "attachments": [{"file": "/no/such/bzr-missing-attachment.log"}]}
    ])
    .to_string();
    let json_path = tmp.path().join("batch.json");
    std::fs::write(&json_path, payload).unwrap();
    let args = from_json_args(json_path.to_str().unwrap());
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    let err = super::handle(&args, json_path.to_str().unwrap(), &ctx, &mut io.writers())
        .await
        .unwrap_err();
    // Unreadable attachment file surfaces as an I/O error (exit 6), consistent
    // with `attachment upload`; the key guarantee is that it aborts in phase 1
    // (the create POST `.expect(0)` mock verifies no bug was filed).
    assert_eq!(err.exit_code(), 6);
}

#[test]
fn write_batch_create_table_escapes_per_item_error() {
    use crate::output::resources::bug::{BatchCreateResult, CreateFailure};
    use crate::test_helpers::CapturedIo;

    let result = BatchCreateResult::new(
        vec![1],
        vec![CreateFailure::create(0, "boom\u{1b}\u{202e}tail")],
    );
    let mut io = CapturedIo::new();

    super::write_batch_create(&result, OutputFormat::Table, &mut io.writers());

    assert_eq!(io.out_str(), "Created bugs: #1\n");
    assert_eq!(
        io.err_str(),
        "Failed to create bug (item 0): boom\\u{1b}\\u{202e}tail\n"
    );
}

#[test]
fn write_batch_create_table_distinguishes_failed_steps_from_failed_creates() {
    use crate::output::resources::bug::{BatchCreateResult, CreateFailure};
    use crate::test_helpers::CapturedIo;

    let result = BatchCreateResult::new(
        vec![123],
        vec![
            CreateFailure::create(0, "invalid component"),
            CreateFailure::sub_step(1, 123, "comment", None, "denied"),
            CreateFailure::sub_step(
                1,
                123,
                "attachment",
                Some("a\n\u{202e}.log".into()),
                "bad\u{1b}file",
            ),
        ],
    );
    let mut io = CapturedIo::new();

    super::write_batch_create(&result, OutputFormat::Table, &mut io.writers());

    assert_eq!(io.out_str(), "Created bugs: #123\n");
    assert_eq!(
        io.err_str(),
        "Failed to create bug (item 0): invalid component\n\
         Bug #123 (item 1) was created, but its comment step failed: denied\n\
         Bug #123 (item 1) was created, but its attachment step failed \
         (file a\\n\\u{202e}.log): bad\\u{1b}file\n"
    );
}

#[tokio::test]
async fn no_input_json_create_requires_acknowledgement_above_ten() {
    for (count, yes, dry_run, allowed) in [
        (10_u64, false, false, true),
        (11, false, false, false),
        (11, true, false, true),
        (11, false, true, true),
    ] {
        let (mock, _tmp, config) = crate::test_helpers::setup_isolated_env().await;
        let expected = if allowed && !dry_run { count } else { 0 };
        Mock::given(method("POST"))
            .and(path("/rest/bug"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id":1})))
            .expect(expected)
            .mount(&mock)
            .await;
        let prepared = (0..count).map(|_| plain(sample_create_params())).collect();
        let ctx = CommandContext::new(None, OutputFormat::Json, None)
            .with_no_input(true)
            .with_assume_yes(yes)
            .with_dry_run(dry_run)
            .with_config_path_override(Some(config));
        let mut io = crate::test_helpers::CapturedIo::new();
        let result = super::create_batch_from_json(prepared, &ctx, &mut io.writers()).await;
        assert_eq!(result.is_ok(), allowed, "{result:?}");
        if let Err(error) = result {
            assert_eq!(error.exit_code(), 7);
            assert!(error.to_string().contains("--yes"));
        }
    }
}

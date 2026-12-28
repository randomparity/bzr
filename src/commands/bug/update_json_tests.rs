#![expect(clippy::panic, clippy::unwrap_used)]

use std::collections::BTreeSet;

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::commands::runtime::input::from_json::JsonOneOrMany;
use crate::commands::runtime::invocation::CommandContext;
use crate::types::{OutputFormat, ProgressFormat};

use super::super::update::BugUpdateDraft;
use super::JsonUpdateRequest;

fn sample_update_request(id: u64) -> JsonUpdateRequest {
    JsonUpdateRequest {
        id,
        expect_unchanged_since: None,
        params: crate::types::bug::UpdateBugParams::default(),
    }
}

#[tokio::test]
async fn batch_update_emits_batch_then_done() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    for id in [1u64, 2] {
        Mock::given(method("PUT"))
            .and(path(format!("/rest/bug/{id}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"bugs": [{"id": id, "changes": {}}]})),
            )
            .mount(&mock)
            .await;
    }
    let requests = vec![sample_update_request(1), sample_update_request(2)];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_progress(Some(ProgressFormat::Ndjson))
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    super::update_many_from_json(&requests, None, &ctx, &mut io.writers())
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
async fn batch_error_details_batch_update_partial_failure_emits_no_done() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": [{"id": 1, "changes": {}}]})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/2"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;
    let requests = vec![sample_update_request(1), sample_update_request(2)];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_progress(Some(ProgressFormat::Ndjson))
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    let res = super::update_many_from_json(&requests, None, &ctx, &mut io.writers()).await;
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
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["failed"][0]["error_type"], "http");
    assert_eq!(data["failed"][0]["exit_code"], 5);
}

fn sample_update_request_with_comment_tags(id: u64, tags: &[&str]) -> JsonUpdateRequest {
    JsonUpdateRequest {
        id,
        expect_unchanged_since: None,
        params: crate::types::bug::UpdateBugParams {
            comment: Some(crate::types::bug::CommentUpdate {
                body: "tagged comment".into(),
                is_private: false,
            }),
            comment_tags: tags.iter().map(|t| (*t).to_string()).collect(),
            ..Default::default()
        },
    }
}

/// Regression: the array `--from-json` batch loop builds its own `Bug.update`
/// requests (see `update_many_from_json`) rather than routing through
/// `execute::update_batch`, so it must independently apply `comment_tags` via
/// the same follow-up tag call or the array form would silently skip tagging
/// while the CLI-flag and single-object JSON forms both apply it.
#[tokio::test]
async fn batch_update_array_form_applies_comment_tags() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": [{"id": 1, "changes": {}}]})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { "1": { "comments": [{
                "id": 500, "bug_id": 1, "text": "tagged comment",
                "creator": "user@test.com", "creation_time": "2025-01-01T00:00:00Z",
                "is_private": false, "count": 0
            }]}}
        })))
        .mount(&mock)
        .await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/comment/500/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!(["triaged"])))
        .expect(1)
        .mount(&mock)
        .await;
    let requests = vec![sample_update_request_with_comment_tags(1, &["triaged"])];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();

    let result = super::update_many_from_json(&requests, None, &ctx, &mut io.writers()).await;

    assert!(result.is_ok(), "array update should succeed: {result:?}");
}

#[tokio::test]
async fn batch_error_details_batch_update_array_form_tag_failure_marks_the_comment_tags_step() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": [{"id": 1, "changes": {}}]})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1/comment"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": {"1": {"comments": []}}})),
        )
        .mount(&mock)
        .await;
    let requests = vec![sample_update_request_with_comment_tags(1, &["triaged"])];
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();

    let result = super::update_many_from_json(&requests, None, &ctx, &mut io.writers()).await;

    assert!(result.is_err(), "tag-only failure still fails the batch");
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["failed"][0]["id"], 1);
    assert_eq!(data["failed"][0]["step"], "comment_tags");
    assert_eq!(
        data["updates"],
        serde_json::json!([{"id":1,"outcome":"confirmed","receipt":null}])
    );
    assert_eq!(data["failed"][0]["error_type"], "not_found");
    assert_eq!(data["failed"][0]["exit_code"], 2);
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
fn bug_update_input_schema_matches_parser_keys() {
    let schema_keys: BTreeSet<String> =
        schema_object_properties("bug-update-input", "bugUpdateInputObject")
            .keys()
            .cloned()
            .collect();
    let parser_keys = parser_fields_from_unknown_error::<BugUpdateDraft>();

    assert_eq!(schema_keys, parser_keys);
}

#[test]
fn bug_update_input_schema_examples_parse() {
    for (key, property_schema) in
        schema_object_properties("bug-update-input", "bugUpdateInputObject")
    {
        let example = property_schema
            .get("examples")
            .and_then(serde_json::Value::as_array)
            .and_then(|examples| examples.first())
            .unwrap_or_else(|| panic!("bug-update-input property '{key}' missing example"))
            .clone();
        let mut object = serde_json::Map::new();
        object.insert(key.clone(), example);

        serde_json::from_value::<BugUpdateDraft>(serde_json::Value::Object(object))
            .unwrap_or_else(|err| panic!("schema example for '{key}' did not parse: {err}"));
    }
}

#[test]
fn bug_update_input_schema_array_items_require_id() {
    let schema = schema_value("bug-update-input");
    let required = schema
        .pointer("/$defs/bugUpdateInputArrayItem/allOf/1/required")
        .and_then(serde_json::Value::as_array)
        .unwrap_or_else(|| panic!("bug-update-input array item schema missing required list"));

    assert!(required.iter().any(|field| field.as_str() == Some("id")));
}

#[test]
fn parse_json_updates_object_and_array_shapes() {
    assert!(matches!(
        crate::commands::runtime::input::from_json::parse_one_or_many::<BugUpdateDraft>(
            r#"{"id":1,"status":"ASSIGNED"}"#
        )
        .unwrap(),
        JsonOneOrMany::One(_)
    ));

    match crate::commands::runtime::input::from_json::parse_one_or_many::<BugUpdateDraft>(
        r#"[{"id":1,"status":"ASSIGNED"},{"id":2,"priority":"high"}]"#,
    )
    .unwrap()
    {
        JsonOneOrMany::Many(v) => assert_eq!(v.len(), 2),
        JsonOneOrMany::One(_) => panic!("array should parse as Many"),
    }

    assert!(matches!(
        crate::commands::runtime::input::from_json::parse_one_or_many::<BugUpdateDraft>(
            r#"[{"id":1,"status":"ASSIGNED"}]"#
        )
        .unwrap(),
        JsonOneOrMany::Many(_)
    ));
}

// ── cli_comment_uses_stdin (→ false and || → &&) ─────────────────────────────
//
// Mutant line 39: replace return with `false` — both tests would then pass a
// false value through, but the assertion checks for `true`, so they fail.
// Mutant line 40: replace `||` with `&&` — comment-only or comment_file-only
// cases would then return false; the tests below each use only ONE source.

#[test]
fn cli_comment_uses_stdin_returns_true_for_comment_dash() {
    let args = crate::cli::UpdateArgs {
        ids: vec![1],
        comment: Some("-".into()),
        ..Default::default()
    };
    assert!(
        super::cli_comment_uses_stdin(&args),
        "comment = \"-\" must make cli_comment_uses_stdin return true"
    );
}

#[test]
fn cli_comment_uses_stdin_returns_true_for_comment_file_dash() {
    let args = crate::cli::UpdateArgs {
        ids: vec![1],
        comment_file: Some(std::path::PathBuf::from("-")),
        ..Default::default()
    };
    assert!(
        super::cli_comment_uses_stdin(&args),
        "comment_file = \"-\" must make cli_comment_uses_stdin return true"
    );
}

#[test]
fn cli_comment_uses_stdin_returns_false_when_no_stdin_source() {
    let args = crate::cli::UpdateArgs {
        ids: vec![1],
        comment: Some("inline body".into()),
        ..Default::default()
    };
    assert!(
        !super::cli_comment_uses_stdin(&args),
        "non-stdin comment must not trigger stdin detection"
    );
}

#[test]
fn body_inputs_update_json_uses_exact_file_dash() {
    for (file, stdin) in [("-", true), ("-/", false), ("-/.", false), ("./-", false)] {
        let args = crate::cli::UpdateArgs {
            comment_file: Some(file.into()),
            ..Default::default()
        };
        let entry = BugUpdateDraft {
            comment_file: Some(file.into()),
            ..Default::default()
        };
        assert_eq!(super::cli_comment_uses_stdin(&args), stdin, "{file}");
        assert_eq!(
            super::reject_cli_stdin_comment_source(&args, super::JsonUpdateInputSource::FileArray)
                .is_err(),
            stdin,
            "{file}"
        );
        assert_eq!(
            super::reject_json_comment_file_stdin(&entry, &crate::cli::UpdateArgs::default())
                .is_err(),
            stdin,
            "{file}"
        );
        super::reject_json_comment_file_stdin(&entry, &args).unwrap();
    }
}

// ── reject_cli_stdin_comment_source (→ Ok(())) ──────────────────────────────
//
// Mutant line 48: replace function body with Ok(()) — the first test must fail
// because it expects Err.

#[test]
fn reject_cli_stdin_comment_source_rejects_stdin_json_with_stdin_comment() {
    // from_json arg is "-" (stdin) and comment also uses stdin:
    // the function must return Err regardless of is_array.
    let args = crate::cli::UpdateArgs {
        ids: vec![1],
        comment: Some("-".into()),
        ..Default::default()
    };
    let result = super::reject_cli_stdin_comment_source(&args, super::JsonUpdateInputSource::Stdin);
    assert!(
        result.is_err(),
        "stdin JSON + stdin comment must be rejected: got {result:?}"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("--from-json -"),
        "error must mention --from-json -, got: {msg}"
    );
}

#[test]
fn reject_cli_stdin_comment_source_rejects_array_json_with_stdin_comment() {
    // from_json arg is a file path but is_array=true and comment uses stdin:
    // arrays cannot consume stdin for a single comment body.
    let args = crate::cli::UpdateArgs {
        ids: vec![1],
        comment: Some("-".into()),
        ..Default::default()
    };
    let result =
        super::reject_cli_stdin_comment_source(&args, super::JsonUpdateInputSource::FileArray);
    assert!(
        result.is_err(),
        "array JSON + stdin comment must be rejected: got {result:?}"
    );
}

#[test]
fn reject_cli_stdin_comment_source_allows_file_json_with_stdin_comment_single() {
    // from_json arg is a regular file and is_array=false: single-object JSON
    // can safely combine with stdin comment (the file is read first).
    let args = crate::cli::UpdateArgs {
        ids: vec![1],
        comment: Some("-".into()),
        ..Default::default()
    };
    let result =
        super::reject_cli_stdin_comment_source(&args, super::JsonUpdateInputSource::FileObject);
    assert!(
        result.is_ok(),
        "file JSON + stdin comment (single) must be allowed: got {result:?}"
    );
}

#[test]
fn reject_cli_stdin_comment_source_allows_no_stdin_comment() {
    // Neither comment source uses stdin: any from_json arg is fine.
    let args = crate::cli::UpdateArgs {
        ids: vec![1],
        comment: Some("normal body".into()),
        ..Default::default()
    };
    assert!(
        super::reject_cli_stdin_comment_source(&args, super::JsonUpdateInputSource::Stdin).is_ok()
    );
    assert!(
        super::reject_cli_stdin_comment_source(&args, super::JsonUpdateInputSource::FileArray)
            .is_ok()
    );
}

#[tokio::test]
async fn batch_error_details_json_preflight_collision_prevents_writes() {
    let (mock, tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "last_change_time": "2026-06-19T12:00:00Z"}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;
    let mut guarded = sample_update_request(1);
    guarded.expect_unchanged_since = Some("2026-06-19T10:00:00Z".into());
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(config_path));
    let mut io = crate::test_helpers::CapturedIo::new();
    let path = tmp.path().join("guarded.jsonl");
    let error = super::update_many_from_json(
        &[guarded, sample_update_request(2)],
        Some(&path),
        &ctx,
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.exit_code(), 11);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["succeeded"], serde_json::json!([]));
    assert_eq!(data["failed"][0]["id"], 1);
    assert!(!path.exists());
    assert_eq!(data["failed"][0]["error_type"], "collision");
    assert_eq!(data["failed"][0]["exit_code"], 14);
    assert!(data.get("updates").is_none());
}

#[tokio::test]
async fn receipt_json_array_preserves_order_across_rejection_and_ambiguous_error() {
    use serde_json::json;
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
        for (id, status) in [(3, 200), (2, 500), (1, 400)] {
            Mock::given(method("PUT"))
                .and(path(format!("/rest/bug/{id}")))
                .respond_with(ResponseTemplate::new(status).set_body_json(json!({"bugs":[
                    {"id":id,"changes":{},"last_change_time":"2026-03-02T11:10:09Z"}
                ]})))
                .expect(1)
                .mount(&mock)
                .await;
        }
        let ctx = CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path))
            .with_progress(Some(ProgressFormat::Ndjson));
        let requests = [3, 2, 1].map(sample_update_request);
        let mut io = crate::test_helpers::CapturedIo::new();
        let error = super::update_many_from_json(&requests, None, &ctx, &mut io.writers())
            .await
            .unwrap_err();
        assert_eq!(error.exit_code(), 11);
        let data = if format == OutputFormat::Ndjson {
            assert_eq!(io.out_str().lines().count(), 1);
            serde_json::from_str(io.out_str()).unwrap()
        } else {
            crate::test_helpers::json_envelope_data(io.out_str())
        };
        assert_eq!(
            data["updates"],
            json!([
                {"id":3,"outcome":"confirmed","receipt":{
                    "changes":{},"last_change_time":"2026-03-02T11:10:09Z"
                }},
                {"id":2,"outcome":"unknown","receipt":null},
                {"id":1,"outcome":"failed","receipt":null},
            ])
        );
        assert_eq!(data["succeeded"], json!([3]));
        assert_eq!(data["failed"].as_array().unwrap().len(), 2);
        assert!(!data["failed"].to_string().contains("2026-03-02T11:10:09Z"));
        assert!(!io.err_str().contains("2026-03-02T11:10:09Z"));
        assert_eq!(io.err_str().lines().count(), 3);
    }
}

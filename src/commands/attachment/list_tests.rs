#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::{AttachmentAction, ProjectionArgs};
use crate::test_helpers::setup_isolated_env;
use crate::types::OutputFormat;

async fn mount_one_attachment(mock: &wiremock::MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { "42": [{
                "id": 100, "bug_id": 42, "file_name": "patch.diff", "summary": "Fix patch",
                "content_type": "text/x-diff", "creator": "dev@test.com",
                "creation_time": "2025-01-01T00:00:00Z",
                "last_change_time": "2025-01-01T00:00:00Z",
                "is_obsolete": false, "is_patch": true, "size": 1024
            }]}
        })))
        .mount(mock)
        .await;
}

fn list_with(projection: ProjectionArgs) -> AttachmentAction {
    AttachmentAction::List {
        bug_ids: vec![42],
        permissive: false,
        projection,
    }
}

#[tokio::test]
async fn attachment_list_returns_attachments() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "42": [{
                    "id": 100,
                    "bug_id": 42,
                    "file_name": "patch.diff",
                    "summary": "Fix patch",
                    "content_type": "text/x-diff",
                    "creator": "dev@test.com",
                    "creation_time": "2025-01-01T00:00:00Z",
                    "last_change_time": "2025-01-01T00:00:00Z",
                    "is_obsolete": false,
                    "is_patch": true,
                    "size": 1024
                }]
            }
        })))
        .mount(&mock)
        .await;

    let action = AttachmentAction::List {
        bug_ids: vec![42],
        permissive: false,
        projection: ProjectionArgs::default(),
    };
    let mut __io_a1 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io_a1.writers(),
    )
    .await;
    let output = __io_a1.out_str().to_string();
    assert!(result.is_ok());
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["id"], 100);
    assert_eq!(parsed[0]["file_name"], "patch.diff");
    assert_eq!(parsed[0]["creator"], "dev@test.com");
}

#[tokio::test]
async fn attachment_list_api_error_propagates() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/999/attachment"))
        .respond_with(ResponseTemplate::new(500).set_body_string("Internal Server Error"))
        .mount(&mock)
        .await;

    let action = AttachmentAction::List {
        bug_ids: vec![999],
        permissive: false,
        projection: ProjectionArgs::default(),
    };
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn attachment_list_json_fields_projects_to_named_keys() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_one_attachment(&mock).await;

    let action = list_with(ProjectionArgs {
        fields: Some("file_name,size".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    let parsed = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed[0]["file_name"], "patch.diff");
    assert_eq!(parsed[0]["size"], 1024);
    assert_eq!(parsed[0].as_object().unwrap().len(), 2);
}

#[tokio::test]
async fn attachment_list_ndjson_fields_projects_each_line() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_one_attachment(&mock).await;

    let action = list_with(ProjectionArgs {
        fields: Some("file_name".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Ndjson,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    assert_eq!(io.out_str().trim(), r#"{"file_name":"patch.diff"}"#);
}

#[tokio::test]
async fn attachment_list_json_unknown_field_exits_7() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = list_with(ProjectionArgs {
        fields: Some("filename_x".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert_eq!(result.unwrap_err().exit_code(), 7);
    assert!(io.out_str().is_empty());
}

#[tokio::test]
async fn attachment_list_table_fields_is_noop_with_warning() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_one_attachment(&mock).await;

    let action = list_with(ProjectionArgs {
        fields: Some("file_name".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    assert!(io.out_str().contains("patch.diff"));
    assert!(io
        .err_str()
        .contains("--fields/--exclude-fields only affect"));
}

// ── Issue #1446: several bugs in one call ────────────────────────────────

/// Answer bug `bug` with one attachment per entry of `owners`, whose `bug_id`
/// is that entry.
async fn mount_bug(mock: &wiremock::MockServer, bug: u64, owners: &[Option<u64>]) {
    let records: Vec<_> = owners
        .iter()
        .map(|owner| serde_json::json!({"id": bug * 10, "bug_id": owner, "file_name": "a.txt"}))
        .collect();
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/{bug}/attachment")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": {bug.to_string(): records}})),
        )
        .mount(mock)
        .await;
}

async fn mount_fault(mock: &wiremock::MockServer, bug: u64, code: i64) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/{bug}/attachment")))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            serde_json::json!({"error": true, "code": code, "message": "unreadable bug"}),
        ))
        .mount(mock)
        .await;
}

/// Bugs 42 and 43 each have one attachment, 44 has none, 45 omits `bug_id`,
/// 46 answers with bug 47's record, 97 has no entry, 98 and 99 fault, and 96
/// fails with a plain HTTP error.
async fn mount_all(mock: &wiremock::MockServer) {
    mount_bug(mock, 42, &[Some(42)]).await;
    mount_bug(mock, 43, &[Some(43)]).await;
    mount_bug(mock, 44, &[]).await;
    mount_bug(mock, 45, &[None]).await;
    mount_bug(mock, 46, &[Some(47)]).await;
    mount_fault(mock, 98, 101).await;
    mount_fault(mock, 99, 102).await;
    for (bug, answer) in [
        (
            97,
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": {}})),
        ),
        (96, ResponseTemplate::new(500).set_body_string("broken")),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/{bug}/attachment")))
            .respond_with(answer)
            .mount(mock)
            .await;
    }
}

struct Run {
    result: crate::error::Result<()>,
    out: String,
    err: String,
}

impl Run {
    fn exit(&self) -> i32 {
        self.result
            .as_ref()
            .map_or_else(crate::error::BzrError::exit_code, |()| 0)
    }

    fn records(&self) -> serde_json::Value {
        assert_eq!(self.exit(), 0, "{}", self.err);
        crate::test_helpers::json_envelope_data(&self.out)
    }
}

async fn run(
    (bug_ids, permissive): (&[u64], bool),
    (fields, exclude_fields): (Option<&str>, Option<&str>),
    format: OutputFormat,
) -> Run {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_all(&mock).await;
    let action = AttachmentAction::List {
        bug_ids: bug_ids.to_vec(),
        permissive,
        projection: ProjectionArgs {
            fields: fields.map(str::to_string),
            exclude_fields: exclude_fields.map(str::to_string),
        },
    };
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path)),
        &mut io.writers(),
    )
    .await;
    Run {
        result,
        out: io.out_str().to_string(),
        err: io.err_str().to_string(),
    }
}

const ALL_FIELDS: (Option<&str>, Option<&str>) = (None, None);

fn bug_ids_of(records: &serde_json::Value) -> Vec<Option<u64>> {
    let records = records.as_array().unwrap();
    records.iter().map(|r| r["bug_id"].as_u64()).collect()
}

#[tokio::test]
async fn multi_id_keeps_order_and_duplicates_and_fills_bug_id() {
    let ids = [43, 45, 44, 42, 43];
    let json = run((&ids, false), ALL_FIELDS, OutputFormat::Json).await;
    let expected = [Some(43), Some(45), Some(42), Some(43)];
    assert_eq!(bug_ids_of(&json.records()), expected);
    assert!(json.err.is_empty(), "{}", json.err);

    let ndjson = run((&ids, false), ALL_FIELDS, OutputFormat::Ndjson).await;
    let lines: Vec<serde_json::Value> = ndjson
        .out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(bug_ids_of(&lines.into()), expected);
}

#[tokio::test]
async fn multi_id_table_groups_by_bug() {
    let table = run((&[42, 44, 43], false), ALL_FIELDS, OutputFormat::Table).await;
    assert_eq!(table.exit(), 0);
    let first = table.out.find("Bug #42").unwrap();
    let empty = table.out.find("Bug #44\n\nNo attachments.").unwrap();
    let last = table.out.find("Bug #43").unwrap();
    assert!(first < empty && empty < last, "{}", table.out);
    assert_eq!(table.out.matches("Attachment #").count(), 2);

    let single = run((&[42], false), ALL_FIELDS, OutputFormat::Table).await;
    assert!(!single.out.contains("Bug #"), "{}", single.out);
}

#[tokio::test]
async fn multi_id_projection_keeps_bug_id_and_says_so_once() {
    for projection in [(Some("id"), None), (None, Some("bug_id"))] {
        let json = run((&[42, 45], false), projection, OutputFormat::Json).await;
        assert_eq!(bug_ids_of(&json.records()), [Some(42), Some(45)]);
        assert_eq!(
            json.err.matches("keeping bug_id").count(),
            1,
            "{}",
            json.err
        );
    }
    let narrow = run((&[42, 43], false), (Some("id"), None), OutputFormat::Json).await;
    assert_eq!(
        narrow.records()[0],
        serde_json::json!({"id": 420, "bug_id": 42})
    );
}

#[tokio::test]
async fn single_id_output_keeps_its_projection_and_null_bug_id() {
    let projected = run((&[42], false), (Some("id"), None), OutputFormat::Json).await;
    assert_eq!(projected.records(), serde_json::json!([{"id": 420}]));
    assert!(projected.err.is_empty(), "{}", projected.err);

    let absent = run((&[45], false), ALL_FIELDS, OutputFormat::Json).await;
    assert_eq!(bug_ids_of(&absent.records()), [None]);
    let empty = run((&[44], false), ALL_FIELDS, OutputFormat::Json).await;
    assert_eq!(empty.records(), serde_json::json!([]));
}

#[tokio::test]
async fn permissive_skips_and_counts_unreadable_bugs() {
    let json = run((&[98, 42, 97, 99], true), ALL_FIELDS, OutputFormat::Json).await;
    assert_eq!(bug_ids_of(&json.records()), [Some(42)]);
    for bug in [97, 98, 99] {
        assert!(json.err.contains(&format!("bug {bug}: ")), "{}", json.err);
    }
    assert!(json.err.ends_with("3 of 4 bugs could not be read\n"));

    for (format, stdout) in [
        (OutputFormat::Ndjson, ""),
        (OutputFormat::Table, "No attachments.\n"),
    ] {
        let skipped = run((&[98, 99], true), ALL_FIELDS, format).await;
        assert_eq!((skipped.exit(), skipped.out.as_str()), (0, stdout));
        assert!(skipped.err.contains("2 of 2 bugs could not be read"));
    }
    let skipped = run((&[98, 99], true), ALL_FIELDS, OutputFormat::Json).await;
    assert_eq!(skipped.records(), serde_json::json!([]));
}

#[tokio::test]
async fn failures_abort_with_their_exit_code_and_no_json() {
    for (bug_ids, permissive, exit) in [
        (&[42, 98][..], false, 4),
        (&[42, 97], false, 2),
        (&[42, 46], false, 10),
        (&[42, 46], true, 10),
        (&[42, 96], true, 5),
        (&[97], false, 2),
        (&[46], false, 10),
        (&[42], true, 7),
    ] {
        let failed = run((bug_ids, permissive), ALL_FIELDS, OutputFormat::Json).await;
        assert_eq!(failed.exit(), exit, "{bug_ids:?} permissive={permissive}");
        assert!(failed.out.is_empty(), "{}", failed.out);
    }
}

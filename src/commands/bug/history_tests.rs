#![expect(clippy::unwrap_used)]

use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::flatten_history;
use crate::cli::{BugAction, HistoryArgs, ProjectionArgs};
use crate::test_helpers::setup_isolated_env;
use crate::types::{Comment, FieldChange, HistoryEntry, OutputFormat};

fn entry(who: &str, when: &str, changes: Vec<(&str, &str, &str)>) -> HistoryEntry {
    HistoryEntry {
        who: who.to_string(),
        when: when.to_string(),
        changes: changes
            .into_iter()
            .map(|(field, removed, added)| FieldChange {
                field_name: field.to_string(),
                removed: Some(removed.to_string()),
                added: Some(added.to_string()),
                attachment_id: None,
            })
            .collect(),
    }
}

fn comment(id: u64, creator: &str, creation_time: &str) -> Comment {
    Comment {
        id,
        bug_id: Some(1),
        text: Some(String::new()),
        creator: Some(creator.to_string()),
        creation_time: Some(creation_time.to_string()),
        count: Some(id),
        is_private: Some(false),
        attachment_id: None,
        tags: vec![],
    }
}

fn history_args(ids: &[u64]) -> HistoryArgs {
    HistoryArgs {
        ids: ids.to_vec(),
        since: None,
        field: Vec::new(),
        permissive: false,
        projection: ProjectionArgs::default(),
    }
}

#[test]
fn flatten_expands_multi_field_entry_to_one_record_per_field() {
    let entries = vec![entry(
        "alice@example.com",
        "2026-06-01T14:22:01Z",
        vec![("status", "NEW", "ASSIGNED"), ("assigned_to", "", "alice")],
    )];

    let records = flatten_history(&entries, &[]);

    assert_eq!(records.len(), 2, "two changes → two records");
    for r in &records {
        assert_eq!(r.who, "alice@example.com");
        assert_eq!(r.when, "2026-06-01T14:22:01Z");
        assert_eq!(r.comment_id, None);
    }
    assert_eq!(records[0].field, "status");
    assert_eq!(records[0].old_value.as_deref(), Some("NEW"));
    assert_eq!(records[0].new_value.as_deref(), Some("ASSIGNED"));
    assert_eq!(records[1].field, "assigned_to");
    assert_eq!(records[1].old_value.as_deref(), Some(""));
    assert_eq!(records[1].new_value.as_deref(), Some("alice"));
}

#[test]
fn flatten_preserves_missing_delta_values_as_unknown() {
    let entries = vec![HistoryEntry {
        who: "alice@example.com".into(),
        when: "2026-06-01T14:22:01Z".into(),
        changes: vec![FieldChange {
            field_name: "status".into(),
            removed: None,
            added: None,
            attachment_id: None,
        }],
    }];

    let records = flatten_history(&entries, &[]);

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].old_value, None);
    assert_eq!(records[0].new_value, None);
}

#[test]
fn flatten_correlates_comment_id_on_who_and_when_match() {
    let entries = vec![entry(
        "alice@example.com",
        "2026-06-01T14:22:01Z",
        vec![("status", "NEW", "ASSIGNED")],
    )];
    let comments = vec![comment(7, "alice@example.com", "2026-06-01T14:22:01Z")];

    let records = flatten_history(&entries, &comments);

    assert_eq!(records[0].comment_id, Some(7));
}

#[test]
fn flatten_correlates_across_timestamp_forms() {
    // History uses the `Z` form; the comment uses the naive form. Both reduce to
    // the same canonical key, so they still correlate.
    let entries = vec![entry(
        "alice@example.com",
        "2026-06-01T14:22:01Z",
        vec![("status", "NEW", "ASSIGNED")],
    )];
    let comments = vec![comment(7, "alice@example.com", "2026-06-01T14:22:01")];

    let records = flatten_history(&entries, &comments);

    assert_eq!(records[0].comment_id, Some(7));
}

#[test]
fn flatten_no_correlation_when_who_differs() {
    let entries = vec![entry(
        "alice@example.com",
        "2026-06-01T14:22:01Z",
        vec![("status", "NEW", "ASSIGNED")],
    )];
    let comments = vec![comment(7, "bob@example.com", "2026-06-01T14:22:01Z")];

    let records = flatten_history(&entries, &comments);

    assert_eq!(records[0].comment_id, None, "different author → no match");
}

#[test]
fn flatten_no_correlation_when_when_differs() {
    let entries = vec![entry(
        "alice@example.com",
        "2026-06-01T14:22:01Z",
        vec![("status", "NEW", "ASSIGNED")],
    )];
    let comments = vec![comment(7, "alice@example.com", "2026-06-02T09:00:00Z")];

    let records = flatten_history(&entries, &comments);

    assert_eq!(records[0].comment_id, None, "different instant → no match");
}

#[test]
fn flatten_reports_no_comment_when_several_match() {
    let entries = vec![entry(
        "alice@example.com",
        "2026-06-01T14:22:01Z",
        vec![("status", "NEW", "ASSIGNED"), ("priority", "P2", "P1")],
    )];
    let same_second = |id| comment(id, "alice@example.com", "2026-06-01T14:22:01Z");

    for ids in [&[9, 4][..], &[4, 9], &[4, 9, 6]] {
        let comments: Vec<_> = ids.iter().copied().map(same_second).collect();
        let records = flatten_history(&entries, &comments);
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|r| r.comment_id.is_none()), "{ids:?}");
    }
}

#[test]
fn flatten_ambiguity_is_limited_to_one_author_and_second() {
    let entries = vec![
        entry(
            "alice@example.com",
            "2026-06-01T14:22:01Z",
            vec![("status", "NEW", "ASSIGNED")],
        ),
        entry(
            "alice@example.com",
            "2026-06-01T14:22:02Z",
            vec![("priority", "P2", "P1")],
        ),
    ];
    let comments = vec![
        comment(4, "alice@example.com", "2026-06-01T14:22:01Z"),
        comment(5, "alice@example.com", "2026-06-01T14:22:01Z"),
        comment(6, "bob@example.com", "2026-06-01T14:22:02Z"),
        comment(7, "alice@example.com", "2026-06-01T14:22:02Z"),
    ];

    let records = flatten_history(&entries, &comments);

    let ids: Vec<_> = records.iter().map(|r| r.comment_id).collect();
    assert_eq!(ids, [None, Some(7)]);
}

/// The collision recorded in #1487: comment 31 logged work in one request, and
/// another request in the same second changed two fields without a comment.
/// Bugzilla returns the same data for one combined request (ADR 0274).
#[test]
fn flatten_known_limit_lone_unrelated_same_second_comment_is_reported() {
    let entries = vec![entry(
        "triager@example.com",
        "2026-06-01T14:22:01Z",
        vec![("cf_subsystem", "", "tax"), ("cf_risk", "", "high")],
    )];
    let work_time = vec![comment(31, "triager@example.com", "2026-06-01T14:22:01Z")];

    let records = flatten_history(&entries, &work_time);

    let ids: Vec<_> = records.iter().map(|r| r.comment_id).collect();
    assert_eq!(ids, [Some(31), Some(31)]);
}

#[test]
fn flatten_skips_unkeyable_and_partial_comments() {
    let entries = vec![entry(
        "alice@example.com",
        "2026-06-01T14:22:01Z",
        vec![("status", "NEW", "ASSIGNED")],
    )];
    // creation_time bears a numeric offset → timestamp_compare_key returns None,
    // so this comment cannot be indexed and the record stays null.
    let comments = vec![comment(7, "alice@example.com", "2026-06-01T14:22:01+01:00")];

    let records = flatten_history(&entries, &comments);

    assert_eq!(records[0].comment_id, None);
}

#[test]
fn flatten_empty_entries_yield_no_records() {
    assert!(flatten_history(&[], &[]).is_empty());
}

#[tokio::test]
async fn bug_history_empty_prints_no_history_message() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42/history"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{ "id": 42, "history": [] }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let action = BugAction::History(history_args(&[42]));
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __io.writers(),
    )
    .await;
    let output = __io.out_str().to_string();
    assert!(result.is_ok(), "bug history should succeed: {result:?}");
    assert!(
        output.contains("No history for bug #42."),
        "expected empty-history message, got: {output}"
    );
}

/// Drive `bug history` end to end and return (stdout, stderr, ok).
async fn run_history(
    id: u64,
    format: OutputFormat,
    config_path: &std::path::Path,
) -> (String, String, bool) {
    let action = BugAction::History(history_args(&[id]));
    let mut io = crate::test_helpers::CapturedIo::new();
    let ok = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path.to_path_buf())),
        &mut io.writers(),
    )
    .await
    .is_ok();
    (io.out_str().to_string(), io.err_str().to_string(), ok)
}

fn history_mock() -> wiremock::Mock {
    Mock::given(method("GET"))
        .and(path("/rest/bug/7/history"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 7,
                "history": [{
                    "who": "alice@example.com",
                    "when": "2026-06-01T14:22:01Z",
                    "changes": [
                        {"field_name": "status", "removed": "NEW", "added": "ASSIGNED"},
                        {"field_name": "assigned_to", "removed": "", "added": "alice@example.com"}
                    ]
                }]
            }]
        })))
}

#[tokio::test]
async fn bug_history_json_expands_multi_field_entry_to_multiple_records() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    history_mock().expect(1).mount(&mock).await;
    // A comment at the same who+when correlates a comment_id onto both records.
    Mock::given(method("GET"))
        .and(path("/rest/bug/7/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { "7": { "comments": [{
                "id": 42, "bug_id": 7, "text": "moving along",
                "creator": "alice@example.com",
                "creation_time": "2026-06-01T14:22:01Z",
                "is_private": false, "count": 1
            }] } }
        })))
        .mount(&mock)
        .await;

    let (out, _err, ok) = run_history(7, OutputFormat::Json, &config_path).await;
    assert!(ok, "bug history --json should succeed");
    let data = crate::test_helpers::json_envelope_data(&out);
    let arr = data.as_array().unwrap();
    assert_eq!(arr.len(), 2, "two changed fields → two records: {out}");
    assert_eq!(arr[0]["field"], "status");
    assert_eq!(arr[0]["old_value"], "NEW");
    assert_eq!(arr[0]["new_value"], "ASSIGNED");
    assert_eq!(arr[1]["field"], "assigned_to");
    // when/who/comment_id shared across the expanded records.
    for rec in arr {
        assert_eq!(rec["when"], "2026-06-01T14:22:01Z");
        assert_eq!(rec["who"], "alice@example.com");
        assert_eq!(rec["comment_id"], 42);
    }
}

#[tokio::test]
async fn bug_history_ndjson_streams_one_record_per_line() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    history_mock().mount(&mock).await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/7/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { "7": { "comments": [] } }
        })))
        .mount(&mock)
        .await;

    let (out, _err, ok) = run_history(7, OutputFormat::Ndjson, &config_path).await;
    assert!(ok);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "one record per changed field: {out}");
    for line in lines {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        assert!(v["field"].is_string());
        // No comment at this instant → null, but the key is present.
        assert!(v.get("comment_id").is_some());
        assert!(v["comment_id"].is_null());
    }
}

#[tokio::test]
async fn bug_history_json_empty_emits_empty_array_not_prose() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/7/history"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{ "id": 7, "history": [] }]
        })))
        .mount(&mock)
        .await;
    // Empty history must NOT trigger the comment correlation fetch.
    Mock::given(method("GET"))
        .and(path("/rest/bug/7/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": { "7": { "comments": [] } }
        })))
        .expect(0)
        .mount(&mock)
        .await;

    let (out, _err, ok) = run_history(7, OutputFormat::Json, &config_path).await;
    assert!(ok);
    assert!(
        !out.contains("No history"),
        "JSON output must be machine-readable, not prose: {out}"
    );
    let data = crate::test_helpers::json_envelope_data(&out);
    assert_eq!(data, serde_json::json!([]));
}

#[tokio::test]
async fn bug_history_json_degrades_to_null_comment_id_when_comment_fetch_fails() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    history_mock().mount(&mock).await;
    // Comment fetch fails: correlation degrades to null, command still succeeds.
    Mock::given(method("GET"))
        .and(path("/rest/bug/7/comment"))
        .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
        .mount(&mock)
        .await;

    let (out, err, ok) = run_history(7, OutputFormat::Json, &config_path).await;
    assert!(
        ok,
        "history delta is the contract; comment failure is non-fatal"
    );
    let data = crate::test_helpers::json_envelope_data(&out);
    let arr = data.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    for rec in arr {
        assert!(rec["comment_id"].is_null());
    }
    assert!(
        err.contains("comment_id will be null"),
        "a warning should explain the degradation: {err}"
    );
}

#[tokio::test]
async fn bug_history_rejects_malformed_since_with_exit_code_7() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = BugAction::History(HistoryArgs {
        since: Some("yesterday".into()),
        ..history_args(&[42])
    });
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path)),
        &mut __cap_io.writers(),
    )
    .await;
    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7);
    let msg = err.to_string();
    assert!(msg.contains("--since"), "error should name the flag: {msg}");
    assert!(
        msg.contains("yesterday"),
        "error should echo the offending input: {msg}"
    );
}

// ── Several bugs and --field (ADR 0255) ──────────────────────────────

/// Serve `/rest/bug/{id}/history` with one change per `(field, new value)`,
/// all in one entry.
async fn mount_history(mock: &wiremock::MockServer, id: u64, changes: &[(&str, &str)]) {
    let changes: Vec<_> = changes
        .iter()
        .map(|(field, added)| json!({"field_name": field, "removed": "old", "added": added}))
        .collect();
    let history = if changes.is_empty() {
        json!([])
    } else {
        json!([{
            "who": "alice@example.com", "when": "2026-06-01T14:22:01Z", "changes": changes
        }])
    };
    let body = json!({"bugs": [{"id": id, "history": history}]});
    mount(mock, id, ResponseTemplate::new(200).set_body_json(body)).await;
}

async fn mount(mock: &wiremock::MockServer, id: u64, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/{id}/history")))
        .respond_with(response)
        .mount(mock)
        .await;
}

async fn mount_inaccessible(mock: &wiremock::MockServer, id: u64) {
    let body = json!({"error": true, "code": 102, "message": "not authorized"});
    mount(mock, id, ResponseTemplate::new(401).set_body_json(body)).await;
}

/// Answer every comment read with an empty thread for the requested bugs.
async fn mount_comments(mock: &wiremock::MockServer, ids: &[u64]) {
    for id in ids {
        mount_thread(mock, *id, &[]).await;
    }
}

/// Serve a thread whose comments match the entry that `mount_history` serves.
async fn mount_thread(mock: &wiremock::MockServer, id: u64, comment_ids: &[u64]) {
    let comments: Vec<_> = comment_ids
        .iter()
        .map(|comment_id| {
            json!({
                "id": comment_id, "bug_id": id, "text": "text", "is_private": false,
                "creator": "alice@example.com", "creation_time": "2026-06-01T14:22:01Z"
            })
        })
        .collect();
    let mut bugs = serde_json::Map::new();
    bugs.insert(id.to_string(), json!({ "comments": comments }));
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/{id}/comment")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "bugs": bugs })))
        .mount(mock)
        .await;
}

struct Run {
    out: String,
    err: String,
    exit: i32,
}

impl Run {
    fn records(&self) -> Vec<Value> {
        let data = crate::test_helpers::json_envelope_data(&self.out);
        data.as_array().unwrap().clone()
    }
}

async fn run(args: HistoryArgs, format: OutputFormat, config_path: &std::path::Path) -> Run {
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &BugAction::History(args),
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path.to_path_buf())),
        &mut io.writers(),
    )
    .await;
    Run {
        out: io.out_str().to_string(),
        err: io.err_str().to_string(),
        exit: result.map_or_else(|e| e.exit_code(), |()| 0),
    }
}

fn column(records: &[Value], key: &str) -> Vec<Value> {
    records.iter().map(|r| r[key].clone()).collect()
}

#[tokio::test]
async fn multi_history_json_keeps_order_duplicates_and_attribution() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 9, &[("status", "nine")]).await;
    mount_history(&mock, 7, &[("status", "seven"), ("priority", "P1")]).await;
    mount_comments(&mock, &[7, 9]).await;

    let run_json = run(history_args(&[9, 7, 9]), OutputFormat::Json, &config_path).await;
    assert_eq!(run_json.exit, 0, "{}", run_json.err);
    let records = run_json.records();
    assert_eq!(column(&records, "bug_id"), [9, 7, 7, 9]);
    assert_eq!(
        column(&records, "new_value"),
        ["nine", "seven", "P1", "nine"]
    );
    assert_eq!(run_json.err, "");

    let ndjson = run(history_args(&[9, 7]), OutputFormat::Ndjson, &config_path).await;
    let ids: Vec<Value> = ndjson
        .out
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["bug_id"].clone())
        .collect();
    assert_eq!(ids, [9, 7, 7]);
}

#[tokio::test]
async fn single_history_record_keys_are_unchanged() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_comments(&mock, &[7]).await;

    let run = run(history_args(&[7]), OutputFormat::Json, &config_path).await;
    let records = run.records();
    let mut keys: Vec<_> = records[0].as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "comment_id",
            "field",
            "new_value",
            "old_value",
            "when",
            "who"
        ]
    );
}

#[tokio::test]
async fn multi_history_table_groups_by_bug() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 9, &[("status", "nine")]).await;
    mount_history(&mock, 7, &[]).await;

    let multi = run(history_args(&[9, 7]), OutputFormat::Table, &config_path).await;
    let positions: Vec<_> = [
        "Bug #9\n",
        "+ nine",
        "\n\nBug #7\n",
        "No history for bug #7.",
    ]
    .iter()
    .map(|text| multi.out.find(text).unwrap())
    .collect();
    assert!(positions.is_sorted(), "{}", multi.out);

    let single = run(history_args(&[9]), OutputFormat::Table, &config_path).await;
    assert!(!single.out.contains("Bug #"), "{}", single.out);
}

#[tokio::test]
async fn history_field_filter_matches_any_name_and_keeps_server_names() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let changes = [
        ("status", "a"),
        ("severity", "b"),
        ("assigned_to", "c"),
        ("cf_Release", "d"),
        ("priority", "e"),
    ];
    mount_history(&mock, 7, &changes).await;
    // Bug 9 has nothing left after the filter, so its comments are not read.
    mount_history(&mock, 9, &[("priority", "f")]).await;
    mount_comments(&mock, &[7]).await;

    let args = |ids: &[u64], fields: &[&str]| HistoryArgs {
        field: fields.iter().map(ToString::to_string).collect(),
        ..history_args(ids)
    };
    let names = ["BUG_STATUS", "bug_severity", "assignee", "CF_release"];
    let filtered = run(args(&[7, 9], &names), OutputFormat::Json, &config_path).await;
    assert_eq!(
        column(&filtered.records(), "field"),
        ["status", "severity", "assigned_to", "cf_Release"]
    );
    assert_eq!(filtered.err, "", "an unexpected comment read would warn");

    let table = run(args(&[7], &["status"]), OutputFormat::Table, &config_path).await;
    assert!(table.out.contains("+ a") && !table.out.contains("+ b"));

    let empty = run(args(&[9], &["status"]), OutputFormat::Table, &config_path).await;
    assert_eq!(empty.out, "No history for bug #9.\n");

    let blank = run(
        args(&[7], &["status", " "]),
        OutputFormat::Json,
        &config_path,
    )
    .await;
    assert_eq!(blank.exit, 7);
}

#[tokio::test]
async fn permissive_history_skips_and_counts_unreadable_bugs() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_comments(&mock, &[7]).await;
    mount_inaccessible(&mock, 8).await;
    mount(
        &mock,
        9,
        ResponseTemplate::new(200).set_body_json(json!({"bugs": []})),
    )
    .await;
    let permissive = |ids: &[u64]| HistoryArgs {
        permissive: true,
        ..history_args(ids)
    };

    let some = run(permissive(&[8, 7, 9]), OutputFormat::Json, &config_path).await;
    assert_eq!(some.exit, 0, "{}", some.err);
    assert_eq!(column(&some.records(), "bug_id"), [7]);
    assert!(some.err.contains("bug 8: ") && some.err.contains("bug 9: "));
    assert!(some.err.ends_with("2 of 3 bugs could not be read\n"));

    for (format, expect_empty_array) in [
        (OutputFormat::Json, true),
        (OutputFormat::Ndjson, false),
        (OutputFormat::Table, false),
    ] {
        let none = run(permissive(&[8, 9]), format, &config_path).await;
        assert_eq!(none.exit, 0, "{}", none.err);
        assert!(none.err.contains("2 of 2 bugs could not be read"));
        if expect_empty_array {
            assert!(none.records().is_empty());
        } else {
            assert_eq!(none.out, "");
        }
    }

    let strict = run(history_args(&[7, 8]), OutputFormat::Json, &config_path).await;
    assert_eq!((strict.exit, strict.out.as_str()), (4, ""));
}

#[tokio::test]
async fn single_history_separates_a_missing_row_from_an_unchanged_bug() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let no_row = ResponseTemplate::new(200).set_body_json(json!({"bugs": []}));
    mount(&mock, 7, no_row).await;
    mount_history(&mock, 9, &[]).await;

    for format in [OutputFormat::Table, OutputFormat::Json] {
        let missing = run(history_args(&[7]), format, &config_path).await;
        assert_eq!((missing.exit, missing.out.as_str()), (2, ""));
        let unchanged = run(history_args(&[9]), format, &config_path).await;
        assert_eq!(unchanged.exit, 0, "{}", unchanged.err);
        assert!(!unchanged.out.is_empty());
    }
}

#[tokio::test]
async fn permissive_history_with_one_id_exits_7_before_any_request() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let args = HistoryArgs {
        permissive: true,
        ..history_args(&[7])
    };
    assert_eq!(run(args, OutputFormat::Json, &config_path).await.exit, 7);
    let requests = mock.received_requests().await.unwrap();
    assert!(requests.is_empty(), "{requests:?}");
}

#[tokio::test]
async fn permissive_history_still_aborts_on_session_and_integrity_errors() {
    let login_required = json!({"error": true, "code": 410, "message": "login required"});
    let wrong_bug = json!({"bugs": [{"id": 70, "history": []}]});
    for (response, exit) in [
        (ResponseTemplate::new(500).set_body_string("boom"), 5),
        (ResponseTemplate::new(400).set_body_json(login_required), 4),
        (ResponseTemplate::new(200).set_body_json(wrong_bug), 10),
    ] {
        let (mock, _tmp, config_path) = setup_isolated_env().await;
        mount_history(&mock, 7, &[("status", "seven")]).await;
        mount_comments(&mock, &[7]).await;
        mount(&mock, 8, response).await;
        let args = HistoryArgs {
            permissive: true,
            ..history_args(&[7, 8])
        };
        let run = run(args, OutputFormat::Json, &config_path).await;
        assert_eq!((run.exit, run.out.as_str()), (exit, ""), "{}", run.err);
    }
}

#[tokio::test]
async fn multi_history_comment_warning_names_the_bug() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_history(&mock, 9, &[("status", "nine")]).await;
    mount_comments(&mock, &[7]).await;

    let run = run(history_args(&[7, 9]), OutputFormat::Json, &config_path).await;
    assert_eq!(run.exit, 0);
    assert_eq!(column(&run.records(), "bug_id"), [7, 9]);
    assert_eq!(run.err.matches("comment_id will be null").count(), 1);
    assert!(run.err.starts_with("bug 9: warning: "), "{}", run.err);
}

#[tokio::test]
async fn history_comment_match_agrees_across_formats_and_bug_counts() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    let changes = [("status", "a"), ("priority", "b")];
    mount_history(&mock, 7, &changes).await;
    mount_history(&mock, 9, &changes).await;
    mount_thread(&mock, 7, &[42]).await;
    mount_thread(&mock, 9, &[43, 44]).await;

    for (ids, expected) in [
        (&[7][..], json!([42, 42])),
        (&[9], json!([null, null])),
        (&[7, 9], json!([42, 42, null, null])),
    ] {
        let array = run(history_args(ids), OutputFormat::Json, &config_path).await;
        let stream = run(history_args(ids), OutputFormat::Ndjson, &config_path).await;
        let lines: Vec<Value> = stream
            .out
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(array.records(), lines);
        assert_eq!(Value::from(column(&lines, "comment_id")), expected);
        assert_eq!((array.err.as_str(), stream.err.as_str()), ("", ""));
    }
}

// ── --fields / --exclude-fields (#1466) ──────────────────────────────

#[tokio::test]
async fn history_default_bytes() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_comments(&mock, &[7]).await;
    let version = crate::output::SCHEMA_VERSION;

    let json = run(history_args(&[7]), OutputFormat::Json, &config_path).await;
    let expected = format!(
        r#"{{
  "schema_version": "{version}",
  "data": [
    {{
      "when": "2026-06-01T14:22:01Z",
      "who": "alice@example.com",
      "field": "status",
      "old_value": "old",
      "new_value": "seven",
      "comment_id": null
    }}
  ]
}}
"#
    );
    assert_eq!((json.out, json.err.as_str()), (expected, ""));

    let line = r#""when":"2026-06-01T14:22:01Z","who":"alice@example.com","field":"status","old_value":"old","new_value":"seven","comment_id":null}"#;
    let one = run(history_args(&[7]), OutputFormat::Ndjson, &config_path).await;
    assert_eq!(one.out, format!("{{{line}\n"));
    let two = run(history_args(&[7, 7]), OutputFormat::Ndjson, &config_path).await;
    assert_eq!(two.out, format!("{{\"bug_id\":7,{line}\n").repeat(2));
}

fn select(fields: Option<&str>, exclude_fields: Option<&str>) -> ProjectionArgs {
    ProjectionArgs {
        fields: fields.map(Into::into),
        exclude_fields: exclude_fields.map(Into::into),
    }
}

fn selecting(ids: &[u64], fields: Option<&str>, exclude_fields: Option<&str>) -> HistoryArgs {
    HistoryArgs {
        projection: select(fields, exclude_fields),
        ..history_args(ids)
    }
}

#[tokio::test]
async fn history_projects_json_and_ndjson_after_the_field_filter() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven"), ("priority", "P1")]).await;
    mount_comments(&mock, &[7]).await;
    let args = || HistoryArgs {
        field: vec!["status".into()],
        ..selecting(&[7], Some("field,new_value,who"), Some("who"))
    };

    let json = run(args(), OutputFormat::Json, &config_path).await;
    assert_eq!((json.exit, json.err.as_str()), (0, ""));
    assert_eq!(
        json.records(),
        [json!({"field": "status", "new_value": "seven"})]
    );

    // Two changes, one of them filtered out: one line.
    let ndjson = run(args(), OutputFormat::Ndjson, &config_path).await;
    let line: Value = serde_json::from_str(&ndjson.out).unwrap();
    assert_eq!(line, json!({"field": "status", "new_value": "seven"}));
}

#[tokio::test]
async fn multi_history_keeps_bug_id_through_selection() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_history(&mock, 9, &[("status", "nine")]).await;
    mount_comments(&mock, &[7, 9]).await;
    let expected = [
        json!({"bug_id": 9, "new_value": "nine"}),
        json!({"bug_id": 7, "new_value": "seven"}),
    ];
    for (fields, exclude, notes) in [
        (Some("new_value"), None, 1),
        (Some("new_value,bug_id"), Some("bug_id"), 1),
        (None, Some("when,who,field,old_value,comment_id,bug_id"), 1),
        (Some("bug_id,new_value"), None, 0),
        (None, Some("when,who,field,old_value,comment_id"), 0),
    ] {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let args = selecting(&[9, 7], fields, exclude);
            let run = run(args, format, &config_path).await;
            assert_eq!(run.exit, 0, "{}", run.err);
            let records = if format == OutputFormat::Json {
                run.records()
            } else {
                let lines = run.out.lines();
                lines.map(|l| serde_json::from_str(l).unwrap()).collect()
            };
            assert_eq!(records, expected);
            let note = "keeping bug_id; it is what attributes each change to its bug";
            assert_eq!(run.err.matches(note).count(), notes, "{}", run.err);
        }
    }
}

#[tokio::test]
async fn single_history_bug_id_selection_is_sparse() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_comments(&mock, &[7]).await;
    let full = run(history_args(&[7]), OutputFormat::Json, &config_path).await;

    for (fields, exclude, expected) in [
        (Some("bug_id,field"), None, json!({"field": "status"})),
        (Some("bug_id"), None, json!({})),
        (None, Some("bug_id"), full.records()[0].clone()),
    ] {
        let args = selecting(&[7], fields, exclude);
        let run = run(args, OutputFormat::Json, &config_path).await;
        assert_eq!((run.exit, run.err.as_str()), (0, ""));
        assert_eq!(run.records(), [expected]);
    }
}

#[tokio::test]
async fn history_rejects_bad_selection_before_any_request() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    for (fields, exclude) in [
        (Some("status"), None),
        (None, Some("nope")),
        (Some("who"), Some("who")),
        // `bug_id` is not put back into a selection that names nothing else.
        (Some("bug_id"), Some("bug_id")),
    ] {
        for ids in [&[7][..], &[7, 9]] {
            for format in [OutputFormat::Json, OutputFormat::Ndjson] {
                let run = run(selecting(ids, fields, exclude), format, &config_path).await;
                assert_eq!((run.exit, run.out.as_str()), (7, ""), "{fields:?}");
            }
        }
    }
    let requests = mock.received_requests().await.unwrap();
    assert!(requests.is_empty(), "{requests:?}");
}

#[tokio::test]
async fn history_table_warns_and_ignores_selection() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_history(&mock, 9, &[]).await;
    let plain = run(history_args(&[7, 9]), OutputFormat::Table, &config_path).await;
    let args = selecting(&[7, 9], Some("who"), None);
    let selected = run(args, OutputFormat::Table, &config_path).await;

    assert_eq!((selected.exit, selected.out), (0, plain.out));
    assert_eq!(plain.err, "");
    assert_eq!(selected.err.lines().count(), 1, "{}", selected.err);
    assert!(selected.err.contains("ignoring for table output"));
}

#[tokio::test]
async fn permissive_and_empty_history_with_selection() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_history(&mock, 7, &[("status", "seven")]).await;
    mount_history(&mock, 9, &[]).await;
    mount_comments(&mock, &[7]).await;
    mount_inaccessible(&mock, 8).await;
    let args = |ids: &[u64], permissive| HistoryArgs {
        permissive,
        ..selecting(ids, Some("new_value"), None)
    };

    let some = run(args(&[8, 7, 9], true), OutputFormat::Json, &config_path).await;
    assert_eq!(some.exit, 0, "{}", some.err);
    assert_eq!(some.records(), [json!({"bug_id": 7, "new_value": "seven"})]);
    assert!(some.err.ends_with("1 of 3 bugs could not be read\n"));

    for (ids, permissive) in [(&[9][..], false), (&[9, 9], false), (&[8, 8], true)] {
        let json = run(args(ids, permissive), OutputFormat::Json, &config_path).await;
        assert_eq!(json.exit, 0, "{}", json.err);
        assert!(json.records().is_empty());
        let ndjson = run(args(ids, permissive), OutputFormat::Ndjson, &config_path).await;
        assert_eq!((ndjson.exit, ndjson.out.as_str()), (0, ""));
    }
}

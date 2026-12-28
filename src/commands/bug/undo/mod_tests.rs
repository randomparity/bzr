#![expect(clippy::unwrap_used)]

use std::path::Path;

use serde_json::{json, Value};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::test_helpers::{json_envelope_data, run_cli_at, setup_isolated_env};
use crate::types::OutputFormat;

const CLOCK: &str = "2026-05-03T03:04:05Z";
const LATER: &str = "2026-05-03T03:04:06Z";

pub(super) fn pair(removed: &str, added: &str) -> Value {
    json!({"removed":removed,"added":added})
}

pub(super) fn file(server: &str, changes: &[Value]) -> String {
    let ids: Vec<_> = (1..=changes.len()).collect();
    let mut data = format!("{}\n", json!({"version":1,"server":server,"ids":ids}));
    for (i, changes) in changes.iter().enumerate() {
        let row = json!({"id":i+1,"outcome":"confirmed",
            "receipt":{"last_change_time":CLOCK,"changes":changes}});
        data.push_str(&row.to_string());
        data.push('\n');
    }
    data
}

pub(super) async fn invoke(config: &Path, data: &str, args: &[&str]) -> (String, String, i32) {
    let receipt = config.with_extension("jsonl");
    std::fs::write(&receipt, data).unwrap();
    let line = [&["bug", "undo", receipt.to_str().unwrap()], args].concat();
    run_cli_at(config, OutputFormat::Json, &line).await
}

pub(super) async fn get(server: &MockServer, route: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/{route}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

pub(super) async fn current(server: &MockServer, id: u64, mut fields: Value) {
    fields["id"] = json!(id);
    if fields.get("last_change_time").is_none() {
        fields["last_change_time"] = json!(CLOCK);
    }
    get(server, &format!("bug/{id}"), json!({"bugs":[fields]})).await;
}

pub(super) async fn puts(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method == "PUT")
        .count()
}

#[tokio::test]
async fn undo_checks_skipped_rows_and_refuses_stale_batches() {
    let (server, _tmp, config) = setup_isolated_env().await;
    current(&server, 1, json!({"priority":"High"})).await;
    current(&server, 2, json!({"last_change_time":LATER})).await;
    get(
        &server,
        "bug/2/history",
        json!({"bugs":[{"id":2,"history":[{
            "who":"person","when":LATER,"changes":[{"field_name":"blocks","added":"1","removed":""}]
        }]}]}),
    )
    .await;
    get(
        &server,
        "bug/2/comment",
        json!({"bugs":{"2":{"comments":[]}}}),
    )
    .await;
    let data = file(
        &server.uri(),
        &[
            json!({"priority":pair("Low","High")}),
            json!({"depends_on":pair("","1")}),
        ],
    );
    for args in [&["--dry-run"][..], &["--api", "hybrid"]] {
        let (out, _, exit) = invoke(&config, &data, args).await;
        assert_eq!(exit, 11, "{out}");
        let report = json_envelope_data(&out);
        assert_eq!(report["rows"][0]["status"], "unattempted");
        assert_eq!(report["rows"][1]["status"], "refused");
        assert!(out.contains("person") && out.contains("blocks") && out.contains("depends_on"));
    }
    assert_eq!(puts(&server).await, 0);
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.url.path().ends_with("/comment"))
            .count(),
        2
    );
    assert!(!requests
        .iter()
        .any(|r| r.url.path().ends_with("xmlrpc.cgi")));
}

#[tokio::test]
async fn undo_validates_identity_before_connection() {
    let (server, _tmp, config) = setup_isolated_env().await;
    let original = file(&server.uri(), &[json!({})]);
    for data in [
        original.trim_end().into(),
        original.replace("confirmed", "unknown"),
        original.replace("confirmed", "failed"),
        original.replace("\"version\":1", "\"version\":1,\"version\":1"),
        original.replace(&server.uri(), &format!("{}/elsewhere", server.uri())),
        format!("{original}{{}}\n"),
    ] {
        assert_eq!(invoke(&config, &data, &[]).await.2, 7);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn undo_previews_and_inverts_exact_scalars_with_explicit_omissions() {
    let (server, _tmp, config) = setup_isolated_env().await;
    current(
        &server,
        1,
        json!({"summary":"A, B","whiteboard":"text","url":"new",
        "priority":"High","severity":"major","platform":"PC","op_sys":"Linux"}),
    )
    .await;
    let data = file(
        &format!("{}/", server.uri()),
        &[json!({
            "summary":pair("Before, later","A, B"),"whiteboard":pair("","text"),
            "url":pair("","new"),"priority":pair("Normal","High"),
            "severity":pair("normal","major"),"platform":pair("All","PC"),
            "op_sys":pair("All","Linux"),"alias":pair("","added")
        })],
    );
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .and(body_json(json!({
            "summary":"Before, later","whiteboard":"","url":"","priority":"Normal",
            "severity":"normal","platform":"All","op_sys":"All"
        })))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    let (preview, _, exit) = invoke(&config, &data, &["--dry-run"]).await;
    assert_eq!(exit, 0, "{preview}");
    let report = json_envelope_data(&preview);
    assert_eq!(report["rows"][0]["status"], "preview");
    assert_eq!(report["rows"][0]["fields"].as_array().unwrap().len(), 7);
    assert!(report["rows"][0]["skipped"].get("alias").is_some());
    assert_eq!(puts(&server).await, 0);
    let (out, _, exit) = invoke(&config, &data, &[]).await;
    assert_eq!(exit, 0, "{out}");
    assert_eq!(json_envelope_data(&out)["rows"][0]["status"], "confirmed");
}

#[tokio::test]
async fn undo_stops_on_an_uncertain_or_failed_write_without_replay() {
    for (status, expected, api_error) in [
        (400, "failed", false),
        (503, "unknown", false),
        (202, "unknown", false),
        (307, "unknown", false),
        (308, "unknown", false),
        (307, "unknown", true),
        (308, "unknown", true),
    ] {
        let (server, _tmp, config) = setup_isolated_env().await;
        let mut changes = Vec::new();
        for id in 1..=3 {
            current(&server, id, json!({"priority":"High"})).await;
            changes.push(json!({"priority":pair("Low","High")}));
        }
        Mock::given(method("PUT"))
            .and(path("/rest/bug/1"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let mut response = ResponseTemplate::new(status).insert_header("location", "/rest/bug/3");
        if api_error {
            response = response.set_body_json(json!({"error":true, "code":115,"message":"denied"}));
        }
        Mock::given(method("PUT"))
            .and(path("/rest/bug/2"))
            .respond_with(response)
            .mount(&server)
            .await;
        let (out, _, exit) =
            invoke(&config, &file(&server.uri(), &changes), &["--retry", "1"]).await;
        assert_eq!(exit, 11, "{status}: {out}");
        let report = json_envelope_data(&out);
        for (i, want) in ["confirmed", expected, "unattempted"].iter().enumerate() {
            assert_eq!(report["rows"][i]["status"], *want, "{out}");
        }
        if api_error {
            assert!(out.contains("denied"));
        }
        assert_eq!(puts(&server).await, 2);
    }
}

#[tokio::test]
async fn undo_demands_complete_unambiguous_success_for_each_read() {
    let (server, _tmp, config) = setup_isolated_env().await;
    let cases = [
        (
            200,
            json!({"bugs":[{"id":1,"last_change_time":CLOCK}],"error":true,"code":42,"message":"refused"}),
        ),
        (202, json!({"bugs":[{"id":2,"last_change_time":CLOCK}]})),
        (206, json!({"bugs":[{"id":3,"last_change_time":CLOCK}]})),
        (
            200,
            json!({"bugs":[{"id":4,"last_change_time":CLOCK}],"faults":[{}]}),
        ),
        (200, json!({"bugs":[{"id":6,"last_change_time":CLOCK}]})),
        (200, json!({"bugs":[{"id":6}]})),
        (200, json!({"bugs":[{"id":7,"last_change_time":CLOCK},{}]})),
        (307, json!({})),
    ];
    for (index, (code, body)) in cases.iter().enumerate() {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/{}", index + 1)))
            .respond_with(
                ResponseTemplate::new(*code)
                    .set_body_json(body)
                    .insert_header("location", "/other"),
            )
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/rest/bug/9"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"bugs":[{"id":0,"id":9,"last_change_time":"2026-05-03T03:04:05Z"}]}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let (out, _, code) = invoke(&config, &file(&server.uri(), &vec![json!({}); 9]), &[]).await;
    assert_eq!(code, 11);
    let data = json_envelope_data(&out);
    assert_eq!(data["rows"][0]["failure"]["error_type"], "api", "{out}");
    for row in data["rows"].as_array().unwrap() {
        assert_eq!(row["status"], "refused", "{row}");
    }
    assert_eq!(puts(&server).await, 0);
    assert!(!server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|r| r.url.path() == "/other"));
}

#[tokio::test]
async fn undo_requires_large_batch_acknowledgement_and_rest() {
    let (server, _tmp, config) = setup_isolated_env().await;
    let data = file(&server.uri(), &vec![json!({}); 11]);
    assert_eq!(invoke(&config, &data, &["--no-input"]).await.2, 7);
    assert_eq!(
        invoke(&config, &data, &["--api", "xmlrpc", "--dry-run"])
            .await
            .2,
        7
    );
    for id in 1..=11 {
        current(&server, id, json!({})).await;
    }
    for args in [["--no-input", "--dry-run"], ["--no-input", "--yes"]] {
        assert_eq!(invoke(&config, &data, &args).await.2, 0);
    }
    assert_eq!(puts(&server).await, 0);
}

#[tokio::test]
async fn undo_reports_private_data_as_escaped_names_and_masks_values() {
    let (server, _tmp, config) = setup_isolated_env().await;
    current(&server, 1, json!({})).await;
    let receipt = config.with_extension("jsonl");
    let data = file(
        &server.uri(),
        &[json!({"bad\u{1b}[m":pair("hidden","private")})],
    );
    std::fs::write(&receipt, data).unwrap();
    let (out, _, code) = run_cli_at(
        &config,
        OutputFormat::Table,
        &["bug", "undo", receipt.to_str().unwrap(), "--dry-run"],
    )
    .await;
    assert_eq!(code, 0);
    assert!(out.contains("bad") && out.contains("comments") && out.contains("mail"));
    assert!(!out.contains('\u{1b}') && !out.contains("hidden") && !out.contains("private"));
}

#[tokio::test]
async fn undo_never_retries_a_lost_response() {
    let (server, _tmp, config) = setup_isolated_env().await;
    current(&server, 1, json!({"summary":"now"})).await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(3)))
        .expect(1)
        .mount(&server)
        .await;
    let data = file(&server.uri(), &[json!({"summary":pair("old","now")})]);
    let (out, _, exit) = invoke(&config, &data, &["--timeout", "1", "--retry", "2"]).await;
    assert_eq!(exit, 11);
    assert_eq!(json_envelope_data(&out)["rows"][0]["status"], "unknown");
}

#[tokio::test]
async fn undo_login_proof_timeout_keeps_the_query_private() {
    let (server, _tmp, config) = setup_isolated_env().await;
    current(&server, 1, json!({"assigned_to":"new"})).await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(wiremock::matchers::query_param(
            "names",
            "former@example.org",
        ))
        .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(3)))
        .mount(&server)
        .await;
    let receipt = config.with_extension("jsonl");
    let data = file(
        &server.uri(),
        &[json!({"assigned_to":pair("former@example.org","new")})],
    );
    std::fs::write(&receipt, data).unwrap();
    for format in [OutputFormat::Json, OutputFormat::Table] {
        let (out, err, exit) = run_cli_at(
            &config,
            format,
            &[
                "bug",
                "undo",
                receipt.to_str().unwrap(),
                "--timeout",
                "1",
                "--retry",
                "0",
            ],
        )
        .await;
        assert_eq!(exit, 11);
        if format == OutputFormat::Json {
            let failure = &json_envelope_data(&out)["rows"][0]["failure"];
            assert_eq!(failure["error_type"], "http", "{out}");
            assert!(!failure["error"].as_str().unwrap().is_empty());
        } else {
            assert!(err.contains("#1"));
        }
        assert!(
            !out.contains("former") && !err.contains("former"),
            "{out} {err}"
        );
    }
    assert_eq!(puts(&server).await, 0);
}

#[tokio::test]
async fn undo_treats_redirects_as_uncertain_without_changing_ordinary_receipts() {
    let (server, _tmp, config) = setup_isolated_env().await;
    current(&server, 1, json!({"summary":"now"})).await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .respond_with(
            ResponseTemplate::new(307)
                .set_body_json(json!({"error": true, "code":115, "message":"denied"})),
        )
        .mount(&server)
        .await;
    let receipt = config.with_extension("update");
    let (_, _, exit) = run_cli_at(
        &config,
        OutputFormat::Json,
        &[
            "bug",
            "update",
            "1",
            "--summary",
            "old",
            "--receipt-file",
            receipt.to_str().unwrap(),
        ],
    )
    .await;
    assert_eq!(exit, 4);
    let saved = std::fs::read_to_string(receipt).unwrap();
    let row: Value = serde_json::from_str(saved.lines().nth(1).unwrap()).unwrap();
    assert_eq!(row["outcome"], "failed");

    let data = file(&server.uri(), &[json!({"summary":pair("old", "now")})]);
    let (out, _, exit) = invoke(&config, &data, &[]).await;
    assert_eq!(exit, 11);
    assert_eq!(json_envelope_data(&out)["rows"][0]["status"], "unknown");
    assert_eq!(puts(&server).await, 2);
}

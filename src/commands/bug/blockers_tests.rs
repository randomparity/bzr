#![expect(clippy::unwrap_used)]

use serde_json::{json, Value};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::handle;
use crate::cli::BlockersArgs;
use crate::client::{BugzillaClient, BugzillaClientConfig};
use crate::test_helpers::{json_envelope_data, CapturedIo};
use crate::types::{ApiMode, AuthMethod, OutputFormat};

fn client(server: &MockServer, key: Option<&str>, email: Option<&str>) -> BugzillaClient {
    BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: key,
        token: None,
        auth_method: key.map(|_| AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: email,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap()
}

async fn mount(server: &MockServer, id: u64, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path("/rest/bug/"))
        .and(query_param("ids", id.to_string()))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

async fn bug(server: &MockServer, id: u64, deps: &[u64], resolution: &str) {
    mount(
        server,
        id,
        ResponseTemplate::new(200).set_body_json(json!({
            "bugs": [{"id": id, "blocks": [], "depends_on": deps, "resolution": resolution,
                      "summary": "title\u{1b}[0m", "status":"CUSTOM"}]
        })),
    )
    .await;
}

async fn fault(server: &MockServer, id: u64, code: u16) {
    mount(
        server,
        id,
        ResponseTemplate::new(404).set_body_json(json!({
            "error":true,"code":code
        })),
    )
    .await;
}

fn args(depth: u8, max_bugs: u8) -> BlockersArgs {
    BlockersArgs {
        id: 1,
        depth,
        max_bugs,
    }
}

async fn report(client: &BugzillaClient, args: &BlockersArgs) -> Value {
    let mut io = CapturedIo::new();
    handle(client, args, OutputFormat::Json, &mut io.writers())
        .await
        .unwrap();
    json_envelope_data(io.out_str())
}

fn assert_unknown_children(blocker: &Value) {
    assert_eq!(blocker.get("has_open_blockers"), Some(&Value::Null));
}

#[tokio::test]
async fn shortest_paths_distinguish_joins_from_cycles_and_resolved_stops() {
    let server = MockServer::start().await;
    bug(&server, 1, &[3, 2, 2], "FIXED").await;
    bug(&server, 2, &[4, 5], "").await;
    bug(&server, 3, &[4], "").await;
    bug(&server, 4, &[], "").await;
    bug(&server, 5, &[6], "FIXED").await;
    let data = report(&client(&server, None, None), &args(2, 5)).await;
    assert_eq!(data["complete"], true);
    assert_eq!(data["issues"], json!([]));
    let rows = data["blockers"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["path"], json!([1, 2]));
    assert_eq!(rows[1]["path"], json!([1, 3]));
    assert_eq!(rows[2]["path"], json!([1, 2, 4]));
    assert_eq!(rows[0]["has_open_blockers"], true);
    assert_eq!(rows[1]["has_open_blockers"], true);
    assert_eq!(rows[2]["has_open_blockers"], false);
}

#[tokio::test]
async fn self_and_cross_branch_cycles_are_witnessed_even_at_the_limit() {
    let server = MockServer::start().await;
    bug(&server, 1, &[1, 2, 3], "").await;
    bug(&server, 2, &[3], "").await;
    bug(&server, 3, &[2], "").await;
    let data = report(&client(&server, None, None), &args(1, 3)).await;
    assert_eq!(data["complete"], false);
    assert_eq!(data["issues"][0]["path"], json!([1, 1]));
    assert_eq!(data["issues"][1]["path"], json!([1, 2, 3, 2]));
    assert!(data["issues"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["kind"] == "cycle"));
    assert_eq!(data["blockers"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn limits_leave_unread_children_unknown_and_count_failed_reads() {
    for (bounds, kind) in [(args(1, 4), "depth_limit"), (args(2, 3), "bug_limit")] {
        let server = MockServer::start().await;
        bug(&server, 1, &[2, 3], "").await;
        fault(&server, 2, 101).await;
        bug(&server, 3, &[4, 5], "").await;
        let data = report(&client(&server, None, None), &bounds).await;
        assert_eq!(data["complete"], false);
        assert_eq!(data["issues"][0]["kind"], "not_found");
        assert_eq!(data["issues"][1]["kind"], kind);
        assert_eq!(data["issues"][1]["path"], json!([1, 3, 4]));
        assert_unknown_children(&data["blockers"][0]);
    }
}

#[tokio::test]
async fn missing_or_null_resolution_does_not_establish_readiness() {
    let server = MockServer::start().await;
    bug(&server, 1, &[2], "").await;
    bug(&server, 2, &[3, 4], "").await;
    for row in [
        json!({"id":3,"blocks":[],"depends_on":[5]}),
        json!({"id":4,"blocks":[],"depends_on":[],"resolution":null}),
    ] {
        mount(
            &server,
            row["id"].as_u64().unwrap(),
            ResponseTemplate::new(200).set_body_json(json!({"bugs":[row]})),
        )
        .await;
    }
    let data = report(&client(&server, None, None), &args(5, 100)).await;
    assert_eq!(data["complete"], false);
    assert_eq!(data["issues"][0]["kind"], "undetermined");
    assert_eq!(data["issues"][1]["kind"], "undetermined");
    assert_unknown_children(&data["blockers"][0]);
}

#[tokio::test]
async fn every_credentialed_denial_needs_a_fresh_proof() {
    for (key, email, valid, kind) in [
        (None, None, None, "inaccessible"),
        (Some("key"), None, None, "undetermined"),
        (
            Some("key"),
            Some("a@example.test"),
            Some(false),
            "undetermined",
        ),
        (
            Some("key"),
            Some("a@example.test"),
            Some(true),
            "inaccessible",
        ),
    ] {
        let server = MockServer::start().await;
        bug(&server, 1, &[2], "").await;
        bug(&server, 2, &[3, 4], "").await;
        fault(&server, 3, 102).await;
        fault(&server, 4, 102).await;
        if let Some(result) = valid {
            Mock::given(path("/rest/valid_login"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({"result":result})))
                .expect(2)
                .mount(&server)
                .await;
        }
        let data = report(&client(&server, key, email), &args(5, 100)).await;
        assert_eq!(data["complete"], false);
        assert_unknown_children(&data["blockers"][0]);
        for index in 0..2 {
            assert_eq!(data["issues"][index]["kind"], kind);
            assert_eq!(data["issues"][index]["path"], json!([1, 2, index + 3]));
        }
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            if valid.is_some() { 6 } else { 4 }
        );
    }
}

#[tokio::test]
async fn failed_reads_abort_before_output() {
    for response in [
        ResponseTemplate::new(500),
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[{"id":2}]})),
    ] {
        let server = MockServer::start().await;
        bug(&server, 1, &[2], "").await;
        mount(&server, 2, response).await;
        let mut io = CapturedIo::new();
        assert!(handle(
            &client(&server, None, None),
            &args(5, 100),
            OutputFormat::Json,
            &mut io.writers()
        )
        .await
        .is_err());
        assert!(io.out_str().is_empty());
    }
    for invalid in [0, u64::MAX] {
        let server = MockServer::start().await;
        bug(&server, 1, &[invalid], "").await;
        let mut io = CapturedIo::new();
        assert!(handle(
            &client(&server, None, None),
            &args(5, 100),
            OutputFormat::Json,
            &mut io.writers()
        )
        .await
        .is_err());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn table_escapes_and_ndjson_preserves_partial_evidence() {
    for format in [OutputFormat::Table, OutputFormat::Ndjson] {
        let server = MockServer::start().await;
        bug(&server, 1, &[2], "").await;
        bug(&server, 2, &[3], "").await;
        let mut io = CapturedIo::new();
        handle(
            &client(&server, None, None),
            &args(1, 5),
            format,
            &mut io.writers(),
        )
        .await
        .unwrap();
        let output = io.out_str();
        assert!(output.contains("depth_limit"));
        assert!(!output.contains('\u{1b}'));
        if format == OutputFormat::Table {
            assert!(output.contains("unknown"));
            assert!(output.contains("incomplete"));
        } else {
            assert_eq!(output.lines().count(), 1);
            let data: Value = serde_json::from_str(output).unwrap();
            assert_eq!(data["complete"], false);
            assert_eq!(data["blockers"][0]["summary"], "title\u{1b}[0m");
        }
    }
}

#[tokio::test]
async fn resolved_only_and_partially_known_children() {
    let server = MockServer::start().await;
    bug(&server, 1, &[2, 3], "").await;
    bug(&server, 2, &[4], "").await;
    bug(&server, 3, &[2, 5], "").await;
    bug(&server, 4, &[], "FIXED").await;
    let data = report(&client(&server, None, None), &args(2, 4)).await;
    assert_eq!(data["complete"], false);
    assert_eq!(data["blockers"][0]["has_open_blockers"], false);
    assert_eq!(data["blockers"][1]["has_open_blockers"], true);
}

#[tokio::test]
async fn failed_root_proof_exposes_status_without_response_body() {
    let server = MockServer::start().await;
    fault(&server, 1, 102).await;
    Mock::given(path("/rest/valid_login"))
        .respond_with(ResponseTemplate::new(503).set_body_string("private"))
        .expect(1)
        .mount(&server)
        .await;
    let reader = client(&server, Some("key"), Some("a@example.test"));
    let data = report(&reader, &args(1, 1)).await;
    assert_eq!(data["complete"], false);
    assert_eq!(data["issues"][0]["path"], json!([1]));
    assert_eq!(data["issues"][0]["kind"], "undetermined");
    assert!(data["issues"][0]["detail"]
        .as_str()
        .unwrap()
        .contains("503"));
    assert!(!data.to_string().contains("private"));
}

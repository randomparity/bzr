#![expect(clippy::unwrap_used)]

use clap::Parser;
use serde_json::{json, Value};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::cli::Cli;
use crate::test_helpers::{json_envelope_data, run_cli_at, setup_isolated_env, write_config_to};
use crate::types::OutputFormat::{self, Json, Ndjson, Table};

const ME: &str = "Me@example.org";
const THEM: &str = "alice@example.org";
const IN: &str = "requestees.login_name";
const OUT: &str = "setters.login_name";
const DATE: &str = "2026-03-04T10:11:12Z";
const BEFORE: &str = "2026-03-01T10:11:12Z";

fn flag(id: u64, setter: &str, requestee: &str) -> Value {
    json!({"name":"review","id":id,"status":"?","setter":setter,
        "requestee":requestee,"modification_date":DATE})
}

async fn get(server: &MockServer, endpoint: &str, status: u16, body: Value) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/{endpoint}")))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(server)
        .await;
}

async fn page(server: &MockServer, field: &str, offset: &str, bugs: Value) {
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", field))
        .and(query_param("o1", "substring"))
        .and(query_param("v1", ME))
        .and(query_param("offset", offset))
        .and(query_param("limit", "100"))
        .and(query_param("order", "bug_id"))
        .and(query_param("include_fields", "id,flags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bugs":bugs})))
        .mount(server)
        .await;
}

async fn caller(server: &MockServer) {
    get(server, "whoami", 200, json!({"id":11,"name":ME})).await;
}

async fn run(config: &std::path::Path, format: OutputFormat, args: &[&str]) -> (String, i32) {
    let mut argv = vec!["bug", "requests"];
    argv.extend_from_slice(args);
    let (out, err, code) = run_cli_at(config, format, &argv).await;
    assert!(!err.contains("test-key"));
    (out, code)
}

#[test]
fn rejects_unknown_direction() {
    let err = Cli::try_parse_from(["bzr", "bug", "requests", "--direction", "sideways"])
        .err()
        .unwrap();
    assert_eq!(err.kind(), clap::error::ErrorKind::InvalidValue);
}

#[tokio::test]
async fn blank_login_fails_before_connecting() {
    let (_tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    assert_eq!(run(&config, Json, &["--user", "  "]).await.1, 7);
}

#[tokio::test]
async fn current_incoming_is_exact_and_sorted_across_clamped_pages_and_targets() {
    let (s, _tmp, c) = setup_isolated_env().await;
    caller(&s).await;
    let mut closed = flag(2, THEM, ME);
    closed["status"] = json!("+");
    page(
        &s,
        IN,
        "0",
        json!([{"id":7,"flags":[flag(1,THEM,"me@example.org"),
        closed,flag(3,THEM,"notMe@example.org"),flag(4,ME,THEM)]}]),
    )
    .await;
    page(&s, IN, "1", json!([{"id":8,"flags":[]}])).await;
    page(&s, IN, "2", json!([])).await;
    get(&s, "bug/7/attachment", 200, json!({"bugs":{"7":[]}})).await;
    let mut early = flag(5, "alice", ME);
    early["modification_date"] = json!(BEFORE);
    Mock::given(path("/rest/bug/8/attachment"))
        .and(query_param("include_fields", "id,bug_id,flags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"bugs":{"8":[{"bug_id":8,"id":18,"flags":[early,flag(6,ME,THEM)]}]}}),
        ))
        .mount(&s)
        .await;
    let (out, code) = run(&c, Json, &[]).await;
    assert_eq!(code, 0);
    assert_eq!(
        json_envelope_data(&out),
        json!([
            {"direction":"incoming","other_party":"alice","flag":"review","bug_id":8,
                "attachment_id":18,"modification_date":BEFORE},
            {"direction":"incoming","other_party":THEM,"flag":"review","bug_id":7,
                "attachment_id":null,"modification_date":DATE}
        ])
    );
}

fn anonymous(tmp: &tempfile::TempDir, path: &std::path::Path) {
    let text = std::fs::read_to_string(path).unwrap();
    write_config_to(tmp, &text.replace("api_key = \"test-key\"", ""));
}

#[tokio::test]
async fn named_public_both_keeps_self_and_untargeted_per_direction() {
    let (s, tmp, c) = setup_isolated_env().await;
    anonymous(&tmp, &c);
    assert_ne!(run(&c, Json, &[]).await.1, 0);
    let mut unassigned = flag(2, ME, THEM);
    unassigned.as_object_mut().unwrap().remove("requestee");
    let own = flag(1, ME, ME);
    for (role, flags) in [
        (IN, json!([own, unassigned])),
        (OUT, json!([unassigned, own])),
    ] {
        page(&s, role, "0", json!([{"id":7,"flags":flags}])).await;
        page(&s, role, "1", json!([])).await;
    }
    Mock::given(path("/rest/bug/7/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bugs":{"7":[]}})))
        .expect(1)
        .mount(&s)
        .await;
    let (out, code) = run(&c, Ndjson, &["--user", ME, "--direction", "both"]).await;
    assert_eq!(code, 0);
    let rows: Vec<Value> = out
        .lines()
        .map(|v| serde_json::from_str(v).unwrap())
        .collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["direction"], "incoming");
    assert_eq!(rows[1]["direction"], "outgoing");
    assert_eq!(rows[1]["other_party"], ME);
    assert_eq!(rows[2]["direction"], "outgoing");
    assert_eq!(rows[2].get("other_party"), Some(&Value::Null));
}

#[tokio::test]
async fn outgoing_login_filter_is_independent_of_authenticated_viewer() {
    let (s, _tmp, c) = setup_isolated_env().await;
    get(&s, "whoami", 200, json!({"id":1,"login":THEM})).await;
    let mut f = flag(1, ME, "a\u{1b}@example.org");
    f["name"] = json!("rev\u{1b}iew");
    page(&s, OUT, "0", json!([{"id":7,"flags":[f,flag(2,THEM,ME)]}])).await;
    page(&s, OUT, "1", json!([])).await;
    get(&s, "bug/7/attachment", 200, json!({"bugs":{"7":[]}})).await;
    let (out, code) = run(&c, Table, &["--user", ME, "--direction", "outgoing"]).await;
    assert_eq!(code, 0);
    assert!(
        out.contains("outgoing") && out.contains("rev") && !out.contains('\u{1b}'),
        "{out}"
    );
}

#[tokio::test]
async fn older_server_requires_current_method_proof() {
    for (verified, code) in [(true, 0), (false, 9)] {
        let (s, tmp, c) = setup_isolated_env().await;
        let text = std::fs::read_to_string(&c).unwrap();
        write_config_to(
            &tmp,
            &text.replace(
                "[servers.test]",
                &format!("[servers.test]\nemail = \"{ME}\""),
            ),
        );
        get(&s, "whoami", 404, json!({"error":true,"code":32614})).await;
        Mock::given(path("/rest/valid_login"))
            .and(query_param("login", ME))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"result":verified})))
            .mount(&s)
            .await;
        page(&s, IN, "0", json!([])).await;
        let (out, actual) = run(&c, Json, &[]).await;
        assert_eq!(actual, code);
        if verified {
            assert_eq!(json_envelope_data(&out), json!([]));
            assert!(run(&c, Ndjson, &[]).await.0.is_empty());
            assert!(run(&c, Table, &[]).await.0.contains("visible"));
        } else {
            assert!(out.is_empty());
        }
    }
}

#[tokio::test]
async fn no_success_on_failed_identity_or_partial_search() {
    for (endpoint, status, body) in [
        ("whoami", 200, json!({"id":0,"name":ME})),
        ("whoami", 403, json!({"error":true,"code":102})),
        ("whoami", 200, json!({"id":1})),
        ("whoami", 200, json!({"id":1,"name":ME,"login":THEM})),
        ("bug", 206, json!({"bugs":[]})),
        ("bug", 404, json!({})),
        ("bug", 200, json!({"bugs":[],"error":true,"code":12})),
        ("bug", 200, json!({"bugs":[],"faults":[{}]})),
        ("bug", 200, json!({})),
        ("bug", 200, json!({"bugs":[{"id":7}]})),
        ("bug", 200, json!({"bugs":[{"id":7,"flags":[]}]})),
    ] {
        let (s, _tmp, c) = setup_isolated_env().await;
        get(&s, endpoint, status, body.clone()).await;
        caller(&s).await;
        get(&s, "bug", 200, json!({"bugs":[]})).await;
        let (out, code) = run(&c, Json, &[]).await;
        assert!(code != 0 && out.is_empty(), "{endpoint} {status} {body}");
    }
}

#[tokio::test]
async fn refuses_inconsistent_overlaps() {
    let (s, _tmp, c) = setup_isolated_env().await;
    caller(&s).await;
    for (role, flags) in [
        (IN, json!([flag(1, THEM, ME)])),
        (OUT, json!([flag(1, THEM, ME), flag(2, ME, THEM)])),
    ] {
        page(&s, role, "0", json!([{"id":7,"flags":flags}])).await;
        page(&s, role, "1", json!([])).await;
    }
    get(&s, "bug/7/attachment", 200, json!({"bugs":{"7":[]}})).await;
    assert_ne!(run(&c, Json, &["--direction", "both"]).await.1, 0);
}

#[tokio::test]
async fn no_rows_before_last_attachment_read_is_complete() {
    for (status, body) in [
        (206, json!({"bugs":{"7":[]}})),
        (403, json!({"error":true,"message":"denied","code":102})),
        (200, json!({"bugs":{}})),
        (200, json!({"bugs":{"7":[]},"faults":[{}]})),
        (200, json!({"bugs":{"7":[{"id":1,"bug_id":7}]}})),
        (200, json!({"bugs":{"7":[{"id":1,"bug_id":6,"flags":[]}]}})),
        (
            200,
            json!({"bugs":{"7":[{"id":1,"bug_id":7,"flags":[]},{"id":1,"bug_id":7,"flags":[]}]}}),
        ),
    ] {
        let (s, _tmp, c) = setup_isolated_env().await;
        caller(&s).await;
        page(&s, IN, "0", json!([{"id":7,"flags":[flag(1,THEM,ME)]}])).await;
        page(&s, IN, "1", json!([])).await;
        get(&s, "bug/7/attachment", status, body.clone()).await;
        let (out, code) = run(&c, Ndjson, &[]).await;
        assert!(code != 0 && out.is_empty(), "{status} {body}");
    }
}

#[tokio::test]
async fn refuses_malformed_or_anonymized_flags() {
    for (key, value) in [
        ("id", json!(0)),
        ("setter", json!("")),
        ("setter", json!("alice@")),
        ("setter", json!("@example.org")),
        ("requestee", json!("Me")),
        ("requestee", json!("Me@")),
        ("requestee", json!("Me@@example.org")),
        ("requestee", json!("@example.org")),
        ("requestee", Value::Null),
        ("name", json!("")),
        ("status", json!("pending")),
        ("modification_date", json!("2026-02-30T00:00:00Z")),
        ("modification_date", json!("2026-02-28T12:34:60Z")),
        ("modification_date", Value::Null),
    ] {
        let (s, tmp, c) = setup_isolated_env().await;
        anonymous(&tmp, &c);
        let mut f = flag(1, THEM, ME);
        f[key] = value;
        page(&s, IN, "0", json!([{"id":7,"flags":[f]}])).await;
        page(&s, IN, "1", json!([])).await;
        get(&s, "bug/7/attachment", 200, json!({"bugs":{"7":[]}})).await;
        let (out, code) = run(&c, Json, &["--user", ME]).await;
        assert!(code != 0 && out.is_empty(), "{key}");
    }
}

#[tokio::test]
async fn public_local_part_cannot_identify_a_requestee() {
    let (s, tmp, c) = setup_isolated_env().await;
    anonymous(&tmp, &c);
    Mock::given(path("/rest/bug"))
        .and(query_param("offset", "0"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"bugs":[{"id":7,"flags":[flag(1,"alice","Me")]}]})),
        )
        .mount(&s)
        .await;
    get(&s, "bug", 200, json!({"bugs":[]})).await;
    get(&s, "bug/7/attachment", 200, json!({"bugs":{"7":[]}})).await;
    assert_ne!(run(&c, Json, &["--user", "Me"]).await.1, 0);
}

#[tokio::test]
async fn identity_with_faults_cannot_prove_a_complete_read() {
    let (s, _tmp, c) = setup_isolated_env().await;
    get(&s, "whoami", 200, json!({"id":11,"name":ME,"faults":[{}]})).await;
    page(&s, IN, "0", json!([])).await;
    assert_ne!(run(&c, Json, &[]).await.1, 0);
}

#[tokio::test]
async fn malformed_search_metadata_cannot_establish_an_empty_queue() {
    let (s, _tmp, c) = setup_isolated_env().await;
    caller(&s).await;
    Mock::given(path("/rest/bug"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(b"{\"bugs\":[],\"extra\":\"\xff\"}".to_vec()),
        )
        .mount(&s)
        .await;
    let (out, code) = run(&c, Json, &[]).await;
    assert_eq!(code, 10);
    assert!(out.is_empty());
}

#[tokio::test]
async fn partial_proof_stops_before_search() {
    for (status, proof) in [
        (200, json!({})),
        (206, json!({"result":true})),
        (200, json!({"result":1,"faults":[{}]})),
        (200, json!({"result":"true"})),
    ] {
        let (s, tmp, c) = setup_isolated_env().await;
        let text = std::fs::read_to_string(&c).unwrap();
        write_config_to(
            &tmp,
            &text.replace(
                "[servers.test]",
                &format!("[servers.test]\nemail = \"{ME}\""),
            ),
        );
        get(&s, "whoami", 404, json!({})).await;
        let missing = proof.get("result").is_none();
        get(&s, "valid_login", status, proof).await;
        Mock::given(path("/rest/bug"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bugs":[]})))
            .expect(0)
            .mount(&s)
            .await;
        let (out, code) = run(&c, Json, &[]).await;
        assert!(code != 0 && out.is_empty());
        if missing {
            assert_eq!(code, 9);
        }
    }
}

#[tokio::test]
async fn padded_login_stops_before_search() {
    for native in [true, false] {
        let (s, tmp, c) = setup_isolated_env().await;
        let padded = format!("{ME} ");
        if native {
            get(&s, "whoami", 200, json!({"id":11,"name":padded})).await;
        } else {
            let text = std::fs::read_to_string(&c).unwrap();
            write_config_to(
                &tmp,
                &text.replace(
                    "[servers.test]",
                    &format!("[servers.test]\nemail = \"{padded}\""),
                ),
            );
            get(&s, "whoami", 404, json!({})).await;
            get(&s, "valid_login", 200, json!({"result":true})).await;
        }
        get(&s, "bug", 200, json!({"bugs":[]})).await;
        let (out, code) = run(&c, Json, &[]).await;
        assert!(code != 0 && out.is_empty());
    }
}

#[tokio::test]
async fn attachment_cannot_belong_to_two_bugs() {
    let (s, _tmp, c) = setup_isolated_env().await;
    caller(&s).await;
    page(
        &s,
        IN,
        "0",
        json!([{"id":7,"flags":[]},{"id":8,"flags":[]}]),
    )
    .await;
    page(&s, IN, "2", json!([])).await;
    for bug in [7, 8] {
        get(
            &s,
            &format!("bug/{bug}/attachment"),
            200,
            json!({"bugs":{bug.to_string():[{"id":18,"bug_id":bug,"flags":[flag(bug,THEM,ME)]}]}}),
        )
        .await;
    }
    let (out, code) = run(&c, Ndjson, &[]).await;
    assert!(code != 0 && out.is_empty());
}

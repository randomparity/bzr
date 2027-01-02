#![expect(clippy::unwrap_used)]

use std::path::Path;

use clap::Parser;
use serde_json::{json, Value};
use wiremock::matchers::{body_string_contains, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::test_helpers::{json_envelope_data, setup_isolated_env, update_config_at, CapturedIo};
use crate::types::{OutputFormat, SavedQuery};

const TIME: &str = "2026-02-28T12:34:56Z";

fn row(id: u64) -> Value {
    json!({"id":id, "last_change_time":TIME})
}

fn save(config: &Path, query: SavedQuery) {
    update_config_at(config, |cfg| {
        cfg.queries.insert("q".into(), query);
        Ok(())
    })
    .unwrap();
}

fn product() -> SavedQuery {
    SavedQuery {
        product: vec!["P".into()],
        ..Default::default()
    }
}

async fn invoke(
    config: &Path,
    file: &Path,
    action: &str,
    api: &str,
    format: OutputFormat,
) -> Result<String, crate::error::DispatchError> {
    let cli = crate::cli::Cli::try_parse_from([
        "bzr",
        "--config",
        config.to_str().unwrap(),
        "--api",
        api,
        "query",
        action,
        "q",
        file.to_str().unwrap(),
    ]);
    assert!(
        cli.is_ok(),
        "expected query {action} NAME FILE: {:?}",
        cli.as_ref().err()
    );
    let mut io = CapturedIo::new();
    let result = crate::dispatch(&cli.unwrap(), format, &mut io.writers()).await;
    if result.is_err() {
        assert!(io.out_str().is_empty());
    }
    result.map(|()| io.out_str().to_owned())
}

async fn page(mock: &MockServer, offset: &str, body: Value) {
    Mock::given(path("/rest/bug"))
        .and(method("GET"))
        .and(query_param("offset", offset))
        .and(query_param("limit", "100"))
        .and(query_param("order", "bug_id"))
        .and(query_param("include_fields", "id,last_change_time"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn query_snapshot_pages() {
    let (mock, tmp, cfg) = setup_isolated_env().await;
    let query = SavedQuery {
        fields: Some("status".into()),
        exclude_fields: Some("last_change_time".into()),
        limit: Some(1),
        order: Some("summary".into()),
        raw_params: [
            "limit",
            "offset",
            "order",
            "exclude_fields",
            "include_fields",
            "custom",
        ]
        .map(|k| (k.into(), "12".into()))
        .to_vec(),
        ..product()
    };
    save(&cfg, query.clone());
    page(&mock, "0", json!({"bugs":[row(1),row(7)]})).await;
    page(&mock, "2", json!({"bugs":[row(9)]})).await;
    page(&mock, "3", json!({"bugs":[]})).await;
    let file = tmp.path().join("saved.json");
    let out = invoke(&cfg, &file, "snapshot", "xmlrpc", OutputFormat::Json)
        .await
        .unwrap();
    assert_eq!(json_envelope_data(&out), json!({"count":3}));
    for req in mock.received_requests().await.unwrap() {
        let params: Vec<_> = req.url.query_pairs().collect();
        assert!(params.iter().any(|(k, v)| k == "custom" && v == "12"));
        assert!(params.iter().any(|(k, v)| k == "product" && v == "P"));
        assert!(params.iter().all(|(k, _)| k != "exclude_fields"));
        for key in ["offset", "limit", "order", "include_fields"] {
            assert_eq!(params.iter().filter(|(k, _)| k == key).count(), 1);
        }
    }
    let data: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert!(data["captured_at"].as_u64().unwrap() > 0);
    assert_eq!(
        data,
        json!({"version":1,"complete":true,"name":"q","server":mock.uri(),
        "query":query,"captured_at":data["captured_at"],"count":3,"bugs":[row(1),row(7),row(9)]})
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(file).unwrap().permissions().mode() & 0o077,
            0
        );
    }
}

#[tokio::test]
async fn query_snapshot_file_no_overwrite_and_empty() {
    let (mock, tmp, cfg) = setup_isolated_env().await;
    save(&cfg, product());
    Mock::given(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bugs":[]})))
        .mount(&mock)
        .await;
    let file = tmp.path().join("base");
    let out = invoke(&cfg, &file, "snapshot", "rest", OutputFormat::Table)
        .await
        .unwrap();
    assert_eq!(out, "0\n");
    std::fs::write(&file, "keep").unwrap();
    for dest in [&file, &file.join("child")] {
        let error = invoke(&cfg, dest, "snapshot", "rest", OutputFormat::Json)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("snapshot"), "{error}");
    }
    assert_eq!(std::fs::read_to_string(file).unwrap(), "keep");
}

#[tokio::test]
async fn query_snapshot_file_rejects_auth() {
    let (mock, tmp, cfg) = setup_isolated_env().await;
    for query in [
        SavedQuery {
            raw_params: vec![("Bugzilla_Token".into(), "secret".into())],
            ..product()
        },
        SavedQuery {
            source_url: Some("https://name:secret@host/buglist.cgi".into()),
            ..product()
        },
        SavedQuery {
            source_url: Some("https://https//name:secret@host/buglist.cgi?product=P".into()),
            ..product()
        },
        SavedQuery {
            source_url: Some("https://host/buglist.cgi?api_key=secret".into()),
            ..product()
        },
    ] {
        save(&cfg, query);
        let error = invoke(
            &cfg,
            &tmp.path().join("base"),
            "snapshot",
            "rest",
            OutputFormat::Json,
        )
        .await
        .unwrap_err();
        assert_eq!(error.exit_code(), 7, "{error}");
        assert!(!error.to_string().contains("secret"));
    }
    save(&cfg, product());
    let config = std::fs::read_to_string(&cfg).unwrap();
    let file = tmp.path().join("base");
    for suffix in ["?token=secret", "#secret"] {
        std::fs::write(
            &cfg,
            config.replace(&mock.uri(), &format!("{}{suffix}", mock.uri())),
        )
        .unwrap();
        let error = invoke(&cfg, &file, "snapshot", "rest", OutputFormat::Json)
            .await
            .unwrap_err();
        assert_eq!(error.exit_code(), 7, "{error}");
        assert!(!error.to_string().contains("secret"));
        assert!(!file.exists());
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn query_snapshot_file_validates_endpoint_before_discovery() {
    let (mock, tmp, cfg) = setup_isolated_env().await;
    std::fs::write(
        &cfg,
        format!(
            r#"
default_server = "test"
[servers.test]
url = "{}?token=secret"
[queries.q]
product = ["P"]
"#,
            mock.uri()
        ),
    )
    .unwrap();
    let file = tmp.path().join("base");
    let cli = crate::cli::Cli::try_parse_from([
        "bzr",
        "--config",
        cfg.to_str().unwrap(),
        "query",
        "snapshot",
        "q",
        file.to_str().unwrap(),
    ])
    .unwrap();
    let mut io = CapturedIo::new();
    let error = crate::dispatch(&cli, OutputFormat::Json, &mut io.writers())
        .await
        .unwrap_err();
    assert!(mock.received_requests().await.unwrap().is_empty());
    assert_eq!(error.exit_code(), 7, "{error}");
    assert!(!error.to_string().contains("secret"));
    assert!(io.out_str().is_empty());
    assert!(!file.exists());
}

#[tokio::test]
async fn query_snapshot_transport_rejects_bad_tail() {
    for body in [
        json!({}),
        json!({"bugs":(4..=104).map(row).collect::<Vec<_>>()}),
        json!({"bugs":[],"faults":[{"faultCode":102}]}),
        json!({"bugs":[row(3)]}),
        json!({"bugs":[row(2)]}),
        json!({"bugs":[{"id":5}]}),
        json!({"bugs":[[5,TIME]]}),
        json!({"bugs":[{"id":5,"last_change_time":"2026-02-31T00:00:00Z"}]}),
        json!({"bugs":[{"id":5,"last_change_time":"2026-02-28T12:34:60Z"}]}),
        json!({"bugs":[],"error":true,"message":"denied","code":102}),
        json!({"bugs":[row(8)],"error":true,"message":"denied","code":102}),
    ] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        save(&cfg, product());
        page(&mock, "0", json!({"bugs":[row(3)]})).await;
        page(&mock, "1", body.clone()).await;
        let file = tmp.path().join("base");
        let error = invoke(&cfg, &file, "snapshot", "rest", OutputFormat::Json)
            .await
            .unwrap_err();
        assert_eq!(mock.received_requests().await.unwrap().len(), 2, "{error}");
        if body.get("error").is_some() {
            assert!(error.to_string().contains("102"), "{error}");
        }
        assert!(!file.exists());
    }
}

fn xml(rows: &str) -> String {
    format!(
        "<methodResponse><params><param><value><struct>\
        <member><name>bugs</name><value><array><data>{rows}</data></array></value></member>\
        </struct></value></param></params></methodResponse>"
    )
}

async fn rpc(mock: &MockServer, offset: &str, reply: String) {
    Mock::given(path("/xmlrpc.cgi"))
        .and(body_string_contains("Bug.search"))
        .and(body_string_contains(format!(
            "<name>offset</name><value><int>{offset}</int>"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_string(reply))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn query_snapshot_transport_xmlrpc_and_hybrid() {
    let row = "<value><struct><member><name>id</name><value><int>3</int></value></member>\
        <member><name>last_change_time</name><value><dateTime.iso8601>20260228T12:34:56\
        </dateTime.iso8601></value></member></struct></value>";
    for mode in ["xmlrpc", "hybrid"] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        save(&cfg, product());
        if mode == "hybrid" {
            page(&mock, "0", json!({"bugs":[]})).await;
        }
        rpc(&mock, "0", xml(row)).await;
        rpc(&mock, "1", xml("")).await;
        let file = tmp.path().join("base");
        let out = invoke(&cfg, &file, "snapshot", mode, OutputFormat::Ndjson)
            .await
            .unwrap();
        assert_eq!(out, "{\"count\":1}\n");
        assert!(std::fs::read_to_string(file).unwrap().contains(TIME));
    }
}

#[tokio::test]
async fn query_snapshot_transport_requires_complete_xml() {
    for reply in [
        xml("").replace("bugs", "other"),
        xml("").replace("</params>", ""),
    ] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        save(&cfg, product());
        rpc(&mock, "0", reply).await;
        let file = tmp.path().join("base");
        let error = invoke(&cfg, &file, "snapshot", "xmlrpc", OutputFormat::Json)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("XML-RPC"), "{error}");
        assert!(!file.exists());
    }
}

#[tokio::test]
async fn query_snapshot_transport_timeout_is_not_empty() {
    let (mock, tmp, cfg) = setup_isolated_env().await;
    save(&cfg, product());
    page(&mock, "0", json!({"bugs":[]})).await;
    Mock::given(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xml(""))
                .set_delay(std::time::Duration::from_secs(10)),
        )
        .mount(&mock)
        .await;
    let file = tmp.path().join("base");
    let error = invoke(&cfg, &file, "snapshot", "hybrid", OutputFormat::Json)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("fallback timed out"), "{error}");
    assert!(!file.exists());
}

#[tokio::test]
async fn query_snapshot_transport_keeps_rest() {
    for query in [
        product(),
        SavedQuery {
            quicksearch: Some("needle".into()),
            ..Default::default()
        },
    ] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        save(&cfg, query);
        page(&mock, "0", json!({"bugs":[row(1)]})).await;
        page(&mock, "1", json!({"bugs":[]})).await;
        invoke(
            &cfg,
            &tmp.path().join("base"),
            "snapshot",
            "hybrid",
            OutputFormat::Table,
        )
        .await
        .unwrap();
        assert_eq!(mock.received_requests().await.unwrap().len(), 2);
    }
}

fn baseline(mock: &MockServer, bugs: &[Value]) -> Value {
    json!({"version":1,"complete":true,"name":"q","server":mock.uri(),
        "query":product(),"captured_at":10,"count":bugs.len(),"bugs":bugs})
}

#[tokio::test]
async fn query_compare_results() {
    let after = "2025-07-04T00:00:00Z";
    let expected =
        json!({"entered":[4],"left":[1],"changed":[{"id":2,"before":TIME,"after":after}]});
    for format in [
        OutputFormat::Json,
        OutputFormat::Ndjson,
        OutputFormat::Table,
    ] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        save(&cfg, product());
        let file = tmp.path().join("base");
        let text = baseline(&mock, &[row(1), row(2), row(3)]).to_string();
        std::fs::write(&file, &text).unwrap();
        page(
            &mock,
            "0",
            json!({"bugs":[{"id":2,"last_change_time":after}]}),
        )
        .await;
        page(&mock, "1", json!({"bugs":[row(3),row(4)]})).await;
        page(&mock, "3", json!({"bugs":[]})).await;
        let out = invoke(&cfg, &file, "compare", "rest", format)
            .await
            .unwrap();
        match format {
            OutputFormat::Json => assert_eq!(json_envelope_data(&out), expected),
            OutputFormat::Ndjson => {
                assert_eq!(out.lines().count(), 1);
                assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), expected);
            }
            OutputFormat::Table => assert_eq!(
                out,
                format!("Entered 4\nLeft 1\nChanged 2  {TIME} -> {after}\n")
            ),
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[tokio::test]
async fn query_compare_empty_and_unchanged() {
    let leap = json!({"id":5,"last_change_time":"2016-12-31T23:59:60Z"});
    for bugs in [vec![], vec![row(5)], vec![leap]] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        save(&cfg, product());
        let file = tmp.path().join("base");
        std::fs::write(&file, baseline(&mock, &bugs).to_string()).unwrap();
        page(&mock, "0", json!({"bugs":bugs})).await;
        if !bugs.is_empty() {
            page(&mock, "1", json!({"bugs":[]})).await;
        }
        let out = invoke(&cfg, &file, "compare", "rest", OutputFormat::Table)
            .await
            .unwrap();
        assert_eq!(out, "No changes.\n");
    }
}

#[tokio::test]
async fn query_compare_rejects_incomplete_and_unrelated() {
    let (mock, tmp, cfg) = setup_isolated_env().await;
    save(&cfg, product());
    let file = tmp.path().join("base");
    let base = baseline(&mock, &[row(1)]);
    let text = base.to_string();
    let mut bad = vec![
        text[..text.len() - 1].into(),
        text.replace(TIME, "2026-02-28T12:34:60Z"),
        text.replace(TIME, "2026-02-27T23:59:60Z"),
        text.replace("\"id\":1", "\"id\":2,\"id\":1"),
        text.replace("\"version\":1", "\"version\":0,\"version\":1"),
        text.replace("\"product\":", "\"product\":[],\"product\":"),
        json!([1, true, mock.uri(), "q", product(), 10, 1, [row(1)]]).to_string(),
        baseline(&mock, &[json!([1, TIME])]).to_string(),
        baseline(&mock, &[json!({"id":1})]).to_string(),
        baseline(
            &mock,
            &[json!({"id":1,"last_change_time":"2026-02-29T01:02:03Z"})],
        )
        .to_string(),
        baseline(&mock, &[json!({"id":1,"last_change_time":TIME,"extra":0})]).to_string(),
        baseline(&mock, &[row(1), row(1)]).to_string(),
        baseline(&mock, &[row(3), row(2)]).to_string(),
        baseline(&mock, &[row(0)]).to_string(),
    ];
    for (key, val) in [
        ("count", json!(0)),
        ("complete", json!(false)),
        ("version", json!(2)),
        ("server", json!("https://wrong.example")),
        ("name", json!("other")),
        ("query", json!({"kind":"list","product":["P"],"limit":1})),
        ("extra", json!(0)),
    ] {
        let mut edited = base.clone();
        edited[key] = val;
        bad.push(edited.to_string());
    }
    for key in base.as_object().unwrap().keys() {
        let mut edited = base.clone();
        edited.as_object_mut().unwrap().remove(key);
        bad.push(edited.to_string());
    }
    for case in bad {
        std::fs::write(&file, &case).unwrap();
        let err = invoke(&cfg, &file, "compare", "rest", OutputFormat::Json)
            .await
            .unwrap_err();
        assert_eq!(err.exit_code(), 7, "{case}: {err}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), case);
    }
    std::fs::File::create(&file)
        .unwrap()
        .set_len(128 * 1024 * 1024 + 1)
        .unwrap();
    for path in [&file, tmp.path()] {
        let err = invoke(&cfg, path, "compare", "rest", OutputFormat::Table)
            .await
            .unwrap_err();
        assert_eq!(err.exit_code(), 7, "{err}");
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn query_compare_rejects_incomplete_live_response() {
    for mode in ["rest", "xmlrpc"] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        save(&cfg, product());
        let file = tmp.path().join("base");
        std::fs::write(&file, baseline(&mock, &[row(1)]).to_string()).unwrap();
        if mode == "rest" {
            page(&mock, "0", json!({"bugs":[],"faults":[{}]})).await;
        } else {
            rpc(&mock, "0", xml("").replace("</methodResponse>", "")).await;
        }
        invoke(&cfg, &file, "compare", mode, OutputFormat::Json)
            .await
            .unwrap_err();
    }
}

async fn explain(
    mock: &MockServer,
    cfg: &Path,
    rows: &[Value],
    mode: &str,
    format: OutputFormat,
) -> Result<String, crate::error::DispatchError> {
    save(cfg, product());
    let file = cfg.with_extension("snapshot");
    let text = baseline(mock, rows).to_string();
    std::fs::write(&file, &text).unwrap();
    let cli = crate::cli::Cli::try_parse_from([
        "bzr",
        "--config",
        cfg.to_str().unwrap(),
        "--api",
        mode,
        "--retry",
        "2",
        "query",
        "compare",
        "q",
        file.to_str().unwrap(),
        "--explain-left",
    ]);
    assert!(
        cli.is_ok(),
        "expected --explain-left: {:?}",
        cli.as_ref().err()
    );
    let mut io = CapturedIo::new();
    let result = crate::dispatch(&cli.unwrap(), format, &mut io.writers()).await;
    assert_eq!(std::fs::read_to_string(file).unwrap(), text);
    if result.is_err() {
        assert!(io.out_str().is_empty());
    }
    result.map(|()| io.out_str().to_owned())
}

async fn state(mock: &MockServer, id: u64, response: ResponseTemplate) {
    Mock::given(path("/rest/bug/"))
        .and(query_param("ids", id.to_string()))
        .respond_with(response)
        .expect(1)
        .mount(mock)
        .await;
}

fn visible(id: u64) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({"bugs":[{
        "id":id,"blocks":[],"depends_on":[],"summary":"omit me",
        "status":"NEW","resolution":"","product":"P\u{1b}","version":"v",
        "target_milestone":"Next"
    }]}))
}

async fn history(mock: &MockServer, id: u64, since: &str, response: ResponseTemplate) {
    Mock::given(path(format!("/rest/bug/{id}/history")))
        .and(query_param("new_since", since))
        .respond_with(response)
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn query_departure_uses_each_timestamp_and_escapes_only_table() {
    let later = "2026-03-01T00:00:00Z";
    let entry = |time: &str| {
        json!({"who":"a\nb","when":time,"changes":[
            {"field_name":"target_milestone","removed":"old -> Q1",
             "added":"Next\u{202e}","attachment_id":9}
        ]})
    };
    for format in [
        OutputFormat::Json,
        OutputFormat::Ndjson,
        OutputFormat::Table,
    ] {
        let (mock, _tmp, cfg) = setup_isolated_env().await;
        page(&mock, "0", json!({"bugs":[row(4)]})).await;
        page(&mock, "1", json!({"bugs":[]})).await;
        for (id, time) in [(1, TIME), (3, later)] {
            state(&mock, id, visible(id)).await;
            let response =
                json!({"bugs":[{"id":id,"alias":[],"history":[entry(TIME),entry(later)]}]});
            history(
                &mock,
                id,
                time,
                ResponseTemplate::new(200).set_body_json(response),
            )
            .await;
        }
        let old = [row(1), json!({"id":3,"last_change_time":later})];
        let out = explain(&mock, &cfg, &old, "hybrid", format).await.unwrap();
        assert!(!out.contains("omit me"));
        let data = match format {
            OutputFormat::Json => json_envelope_data(&out),
            OutputFormat::Ndjson => {
                assert_eq!(out.lines().count(), 1);
                serde_json::from_str(&out).unwrap()
            }
            OutputFormat::Table => {
                for text in [
                    "Left 1",
                    "NEW",
                    "Next",
                    "target_milestone",
                    "Removed: old -> Q1\n      Added: Next",
                    "a\\nb",
                    "9",
                    later,
                    "unset or unavailable",
                    "No recorded changes",
                ] {
                    assert!(out.contains(text), "{out}");
                }
                assert!(!out.contains(['\u{1b}', '\u{202e}']));
                continue;
            }
        };
        assert_eq!(data["entered"], json!([4]));
        assert_eq!(data["left"], json!([1, 3]));
        assert_eq!(data["departure_limit_reached"], false);
        let first = &data["departures"][0];
        assert_eq!(first["id"], 1);
        assert_eq!(
            first["current"],
            json!({"status":"NEW","resolution":null,
            "product":"P\u{1b}","version":["v"],"target_milestone":"Next"})
        );
        assert_eq!(first["history"]["recorded"], json!([entry(later)]));
        assert_eq!(data["departures"][1]["history"]["recorded"], json!([]));
    }
}

fn fault(code: u16) -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(json!({
        "error":true,"code":code,"message":"private"
    }))
}

#[tokio::test]
async fn current_proof_status_keeps_comparison_successful() {
    let (mock, _tmp, cfg) = setup_isolated_env().await;
    update_config_at(&cfg, |c| {
        c.servers.get_mut("test").unwrap().email = Some("a@example.invalid".into());
        Ok(())
    })
    .unwrap();
    page(&mock, "0", json!({"bugs":[]})).await;
    state(&mock, 1, fault(102)).await;
    Mock::given(path("/rest/valid_login"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&mock)
        .await;
    let out = explain(&mock, &cfg, &[row(1)], "rest", OutputFormat::Json)
        .await
        .unwrap();
    assert_eq!(
        json_envelope_data(&out)["departures"],
        json!([{"id":1,"outcome":"undetermined","error":"http"}])
    );
    assert_eq!(mock.received_requests().await.unwrap().len(), 3);
}

#[tokio::test]
async fn query_departure_denial_needs_current_proof() {
    for (proof, outcome) in [
        (json!({"result":true}), "inaccessible"),
        (json!({"result":1}), "inaccessible"),
        (json!([true]), "undetermined"),
        (json!({"result":false}), "undetermined"),
        (Value::Null, "inaccessible"),
    ] {
        let out = explain_denial(&proof, OutputFormat::Json).await;
        let data = json_envelope_data(&out);
        assert_eq!(data["departures"][0]["outcome"], outcome, "{out}");
    }
}

#[tokio::test]
async fn query_departure_denial_reports_only_current_access() {
    for proof in [Value::Null, json!({"result":true})] {
        let out = explain_denial(&proof, OutputFormat::Table).await;
        assert_eq!(out, "Left 1\n  Bugzilla denied access to this bug.\n");
    }
}

async fn explain_denial(proof: &Value, format: OutputFormat) -> String {
    let (mock, _tmp, cfg) = setup_isolated_env().await;
    update_config_at(&cfg, |c| {
        let s = c.servers.get_mut("test").unwrap();
        if proof.is_null() {
            s.api_key = None;
        } else {
            s.email = Some("a@example.invalid".into());
        }
        Ok(())
    })
    .unwrap();
    page(&mock, "0", json!({"bugs":[]})).await;
    state(&mock, 1, fault(102)).await;
    if !proof.is_null() {
        Mock::given(path("/rest/valid_login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(proof))
            .expect(1)
            .mount(&mock)
            .await;
    }
    let out = explain(&mock, &cfg, &[row(1)], "rest", format)
        .await
        .unwrap();
    assert!(!out.contains("private"));
    assert_eq!(
        mock.received_requests().await.unwrap().len(),
        if proof.is_null() { 2 } else { 3 }
    );
    out
}

#[tokio::test]
async fn query_departure_limits_calls_including_failures() {
    for count in [0_u64, 19, 20, 21] {
        let (mock, _tmp, cfg) = setup_isolated_env().await;
        page(&mock, "0", json!({"bugs":[]})).await;
        for id in 1..=count.min(20) {
            state(&mock, id, visible(id)).await;
            history(
                &mock,
                id,
                TIME,
                ResponseTemplate::new(503).set_body_string("private"),
            )
            .await;
        }
        let old: Vec<_> = (1..=count).map(row).collect();
        let out = explain(&mock, &cfg, &old, "rest", OutputFormat::Json)
            .await
            .unwrap();
        let data = json_envelope_data(&out);
        assert_eq!(data["departure_limit_reached"], count >= 20);
        let details = data["departures"].as_array().unwrap();
        assert_eq!(details.len(), old.len());
        for (i, detail) in details.iter().enumerate() {
            assert_eq!(detail["id"], i + 1);
            assert_eq!(
                detail["outcome"],
                if i >= 20 { "limited" } else { "failed" }
            );
        }
        assert!(!out.contains("private"));
        assert!(!out.contains("current"));
        assert_eq!(
            mock.received_requests().await.unwrap().len(),
            1 + 2 * old.len().min(20)
        );
    }
}

#[tokio::test]
async fn query_departure_mixed_failures_never_become_empty_history() {
    let (mock, _tmp, cfg) = setup_isolated_env().await;
    page(&mock, "0", json!({"bugs":[]})).await;
    state(&mock, 1, fault(101)).await;
    state(&mock, 2, fault(102)).await;
    state(&mock, 3, visible(9)).await;
    state(&mock, 4, ResponseTemplate::new(503)).await;
    let replies = [
        json!({"bugs":[]}),
        json!({"bugs":[{"id":42,"history":[]}]}),
        json!({"bugs":[{"id":7,"history":[]},{"id":8,"history":[]}]}),
        json!({"bugs":[{"id":8,"history":[]}],"error":true,"message":"private"}),
        json!({"bugs":[{"id":9,"history":[{"who":"a","when":"bad","changes":[]}]}]}),
        json!({"bugs":[{"id":10,"history":[["a",TIME,[]]]}]}),
        json!({"bugs":[{"id":11,"history":[]}],"faults":[{}]}),
        json!({"bugs":[{"id":12}]}),
    ];
    for (id, reply) in (5..).zip(replies) {
        state(&mock, id, visible(id)).await;
        history(
            &mock,
            id,
            TIME,
            ResponseTemplate::new(200).set_body_json(reply),
        )
        .await;
    }
    state(&mock, 13, visible(13)).await;
    history(
        &mock,
        13,
        TIME,
        ResponseTemplate::new(302).insert_header("Location", "/private"),
    )
    .await;
    state(&mock, 14, visible(14)).await;
    history(
        &mock,
        14,
        TIME,
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[{"id":14,"history":[]}]})),
    )
    .await;
    let old: Vec<_> = (1..=14).chain([u64::MAX]).map(row).collect();
    let out = explain(&mock, &cfg, &old, "rest", OutputFormat::Json)
        .await
        .unwrap();
    let data = json_envelope_data(&out);
    let rows = data["departures"].as_array().unwrap();
    assert_eq!(rows[0]["outcome"], "not_found");
    assert_eq!(rows[1]["outcome"], "undetermined");
    for row in &rows[2..13] {
        assert_eq!(row["outcome"], "failed");
        assert!(row.get("current").is_none());
    }
    assert_eq!(rows[13]["history"]["recorded"], json!([]));
    assert_eq!(rows[14]["outcome"], "failed");
    assert!(!out.contains("private"));
    assert_eq!(mock.received_requests().await.unwrap().len(), 25);
}

#[tokio::test]
async fn query_departure_refuses_invalid_utf8() {
    let (mock, _tmp, cfg) = setup_isolated_env().await;
    page(&mock, "0", json!({"bugs":[]})).await;
    update_config_at(&cfg, |c| {
        c.servers.get_mut("test").unwrap().email = Some("a@example.invalid".into());
        Ok(())
    })
    .unwrap();
    let invalid = |body: &[u8]| ResponseTemplate::new(200).set_body_bytes(body.to_vec());
    state(
        &mock,
        1,
        invalid(b"{\"bugs\":[{\"id\":1,\"blocks\":[],\"depends_on\":[],\"status\":\"\xff\"}]}"),
    )
    .await;
    state(&mock, 2, visible(2)).await;
    history(
        &mock,
        2,
        TIME,
        invalid(
            b"{\"bugs\":[{\"id\":2,\"history\":[{\"who\":\"\xff\",\
        \"when\":\"2026-03-01T00:00:00Z\",\"changes\":[{\"field_name\":\"status\"}]}]}]}",
        ),
    )
    .await;
    state(&mock, 3, fault(102)).await;
    Mock::given(path("/rest/valid_login"))
        .respond_with(invalid(b"{\"result\":true,\"extra\":\"\xff\"}"))
        .expect(1)
        .mount(&mock)
        .await;
    let denied = b"{\"error\":true,\"code\":101,\"message\":\"\xff\"}";
    state(
        &mock,
        4,
        ResponseTemplate::new(404).set_body_bytes(denied.to_vec()),
    )
    .await;
    let out = explain(
        &mock,
        &cfg,
        &[row(1), row(2), row(3), row(4)],
        "rest",
        OutputFormat::Json,
    )
    .await
    .unwrap();
    let data = json_envelope_data(&out);
    let rows = &data["departures"];
    assert_eq!(rows[1]["outcome"], "failed", "{out}");
    assert_eq!(rows[1]["operation"], "history");
    assert_eq!(rows[0]["operation"], "state");
    assert_eq!(rows[2]["outcome"], "undetermined");
    assert_eq!(rows[3]["outcome"], "failed");
    assert!(!out.contains("current"));
    assert_eq!(mock.received_requests().await.unwrap().len(), 7);
}

#[tokio::test]
async fn query_departure_checks_utf8_in_ignored_history_aliases() {
    let (mock, _tmp, cfg) = setup_isolated_env().await;
    page(&mock, "0", json!({"bugs":[]})).await;
    state(&mock, 1, visible(1)).await;
    history(
        &mock,
        1,
        TIME,
        ResponseTemplate::new(200).set_body_bytes(
            b"{\"bugs\":[{\"id\":1,\"history\":[],\"alias\":[\"\xff\"]}]}".to_vec(),
        ),
    )
    .await;
    state(&mock, 2, visible(2)).await;
    history(
        &mock,
        2,
        TIME,
        ResponseTemplate::new(200)
            .set_body_json(json!({"bugs":[{"id":2,"history":[],"alias":["café"]}]})),
    )
    .await;

    let out = explain(&mock, &cfg, &[row(1), row(2)], "rest", OutputFormat::Json)
        .await
        .unwrap();
    let data = json_envelope_data(&out);
    assert_eq!(data["left"], json!([1, 2]));
    assert_eq!(
        data["departures"][0],
        json!({"id":1,"outcome":"failed","operation":"history","error":"data_integrity"})
    );
    assert_eq!(data["departures"][1]["outcome"], "visible");
    assert_eq!(data["departures"][1]["history"]["recorded"], json!([]));
}

async fn explain_xmlrpc(extra_member: &str) -> Value {
    let (mock, _tmp, cfg) = setup_isolated_env().await;
    rpc(&mock, "0", xml("")).await;
    let row_xml = format!(
        "<value><struct>{extra_member}
        <member><name>id</name><value><int>1</int></value></member>
        <member><name>status</name><value><string>NEW</string></value></member>
        <member><name>blocks</name><value><array><data/></array></value></member>
        <member><name>depends_on</name><value><array><data/></array></value></member>
        </struct></value>"
    );
    Mock::given(path("/xmlrpc.cgi"))
        .and(body_string_contains("Bug.get"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xml(&row_xml)))
        .expect(1)
        .mount(&mock)
        .await;
    let out = explain(&mock, &cfg, &[row(1)], "xmlrpc", OutputFormat::Json)
        .await
        .unwrap();
    assert_eq!(mock.received_requests().await.unwrap().len(), 2);
    json_envelope_data(&out)
}

#[tokio::test]
async fn query_departure_xmlrpc_shows_unsupported_history() {
    let data = explain_xmlrpc("").await;
    assert_eq!(data["departures"][0]["history"], "unsupported");
    assert_eq!(data["departures"][0]["current"]["status"], "NEW");
}

#[tokio::test]
async fn query_departure_xmlrpc_refuses_ambiguous_identity() {
    let duplicate = "<member><name>id</name><value><int>9</int></value></member>";
    let data = explain_xmlrpc(duplicate).await;
    assert_eq!(data["left"], json!([1]));
    let detail = &data["departures"][0];
    assert_eq!(detail["outcome"], "failed");
    assert_eq!(detail["operation"], "state");
    assert!(detail.get("current").is_none());
}

#[tokio::test]
async fn query_departure_only_after_complete_scan_and_opt_in() {
    for explain_left in [false, true] {
        let (mock, tmp, cfg) = setup_isolated_env().await;
        if explain_left {
            page(&mock, "0", json!({"bugs":[{}]})).await;
            explain(&mock, &cfg, &[row(1)], "rest", OutputFormat::Json)
                .await
                .unwrap_err();
        } else {
            page(&mock, "0", json!({"bugs":[]})).await;
            save(&cfg, product());
            let file = tmp.path().join("old");
            std::fs::write(&file, baseline(&mock, &[row(1)]).to_string()).unwrap();
            invoke(&cfg, &file, "compare", "rest", OutputFormat::Json)
                .await
                .unwrap();
        }
        assert_eq!(mock.received_requests().await.unwrap().len(), 1);
    }
}

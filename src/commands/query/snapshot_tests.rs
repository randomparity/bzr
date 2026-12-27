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

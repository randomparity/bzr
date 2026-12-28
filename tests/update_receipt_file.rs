#![expect(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use bzr::test_helpers::setup_isolated_env;
use serde_json::{json, Value};
use tokio::process::Command;
use tokio::sync::Notify;
use tokio::time::timeout;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn command(config: &Path, args: &[&str], file: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bzr"));
    cmd.env_clear();
    for name in ["PATH", "TMPDIR", "SystemRoot"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    cmd.env("HOME", config.parent().unwrap())
        .current_dir(config.parent().unwrap())
        .arg("--config")
        .arg(config)
        .args(["--retry", "0", "--yes", "bug"])
        .args(args)
        .arg("--receipt-file")
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd
}

async fn run(config: &Path, args: &[&str], file: &Path, exit: i32) -> Output {
    let output = timeout(
        Duration::from_secs(20),
        command(config, args, file).output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    output
}

fn rows(file: &Path) -> Vec<Value> {
    let contents = fs::read_to_string(file).unwrap();
    assert!(contents.ends_with('\n'));
    assert!(!contents.contains('\u{202e}'));
    contents
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

async fn put(server: &MockServer, id: u64, response: ResponseTemplate) {
    Mock::given(method("PUT"))
        .and(path(format!("/rest/bug/{id}")))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

fn receipt() -> Value {
    json!({"changes":{"summary":{"added":"café\nnew, text\u{202e}","removed":"old"}},
        "last_change_time":"2026-02-03T04:05:06Z"})
}

async fn confirmed(server: &MockServer) {
    let mut response = receipt();
    response["id"] = json!(7);
    put(
        server,
        7,
        ResponseTemplate::new(200).set_body_json(json!({"bugs":[response]})),
    )
    .await;
}

#[tokio::test]
async fn receipt_file_single_and_verbs_report_accepted_writes() {
    for args in [
        &["update", "7", "--summary", "new"][..],
        &["resolve", "7"],
        &["close", "7"],
        &["reopen", "7"],
        &["dup", "7", "8"],
    ] {
        let (server, dir, config) = setup_isolated_env().await;
        let file = dir.path().join("result.jsonl");
        Mock::given(method("GET"))
            .and(path("/rest/field/bug/bug%5Fstatus"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"fields":[{
                "name":"bug_status", "values":[{"name":"RESOLVED"},{"name":"VERIFIED"},
                {"name":"CONFIRMED"}]}]})))
            .mount(&server)
            .await;
        confirmed(&server).await;
        let output = run(&config, args, &file, 0).await;
        let data: Value = serde_json::from_slice(&output.stdout).unwrap();
        let lines = rows(&file);
        assert_eq!(
            lines,
            vec![
                json!({"version":1,"server":server.uri(),"ids":[7]}),
                json!({"id":7,"outcome":"confirmed","receipt":receipt()})
            ]
        );
        assert_eq!(data["data"]["updates"], json!(lines[1..]));
    }
}

#[tokio::test]
async fn receipt_file_json_array_keeps_mixed_outcomes_in_order() {
    let (server, dir, config) = setup_isolated_env().await;
    let file = dir.path().join("result.jsonl");
    fs::write(
        config.parent().unwrap().join("input.json"),
        json!([{"id":7,"summary":"new"},{"id":2,"summary":"b"},
            {"id":3,"summary":"c"},{"id":4,"summary":"d"}])
        .to_string(),
    )
    .unwrap();
    confirmed(&server).await;
    put(
        &server,
        2,
        ResponseTemplate::new(400).set_body_string("refused"),
    )
    .await;
    put(
        &server,
        3,
        ResponseTemplate::new(500).set_body_string("error"),
    )
    .await;
    put(&server, 4, ResponseTemplate::new(204)).await;
    let output = run(&config, &["update", "--from-json", "input.json"], &file, 11).await;
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    let lines = rows(&file);
    assert_eq!(
        lines,
        vec![
            json!({"version":1,"server":server.uri(),"ids":[7,2,3,4]}),
            json!({"id":7,"outcome":"confirmed","receipt":receipt()}),
            json!({"id":2,"outcome":"failed","receipt":null}),
            json!({"id":3,"outcome":"unknown","receipt":null}),
            json!({"id":4,"outcome":"confirmed","receipt":null})
        ]
    );
    assert_eq!(data["data"]["updates"], json!(lines[1..]));
}

#[tokio::test]
async fn receipt_file_json_object_failure_matches_stderr() {
    let (server, dir, config) = setup_isolated_env().await;
    fs::write(
        config.parent().unwrap().join("input.json"),
        r#"{"id":7,"summary":"new"}"#,
    )
    .unwrap();
    let file = dir.path().join("result.jsonl");
    put(
        &server,
        7,
        ResponseTemplate::new(403).set_body_string("private denial"),
    )
    .await;
    let output = run(&config, &["update", "--from-json", "input.json"], &file, 5).await;
    let error: Value = serde_json::from_slice(&output.stderr).unwrap();
    let lines = rows(&file);
    assert_eq!(lines[1], json!({"id":7,"outcome":"failed","receipt":null}));
    assert_eq!(error["error"]["updates"], json!(lines[1..]));
}

#[tokio::test]
async fn receipt_file_rejects_dash_and_existing_path_before_put() {
    let (server, dir, config) = setup_isolated_env().await;
    let file = dir.path().join("existing");
    fs::write(&file, "preserve").unwrap();
    let args = ["update", "7", "--summary", "new"];
    run(&config, &args, &file, 6).await;
    run(&config, &args, Path::new("-"), 7).await;
    assert_eq!(fs::read_to_string(file).unwrap(), "preserve");
    assert!(!server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|r| r.method.as_str() == "PUT"));
}

#[tokio::test]
async fn receipt_file_never_creates_a_dry_run_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("unused");
    let config = dir.path().join("missing");
    run(&config, &["resolve", "7", "--dry-run"], &file, 0).await;
    fs::write(
        dir.path().join("input.json"),
        r#"[{"id":7,"summary":"new"}]"#,
    )
    .unwrap();
    run(
        &config,
        &["update", "--from-json", "input.json", "--dry-run"],
        &file,
        0,
    )
    .await;
    assert!(!file.exists());
}

async fn interrupted(args: &[&str], verb: &str, pending: &str, ids: &[u64]) {
    let (server, dir, config) = setup_isolated_env().await;
    confirmed(&server).await;
    let entered = Arc::new(Notify::new());
    let signal = entered.clone();
    Mock::given(method(verb))
        .and(path(pending))
        .respond_with(move |_: &wiremock::Request| {
            signal.notify_one();
            ResponseTemplate::new(200).set_delay(Duration::from_secs(60))
        })
        .expect(1)
        .mount(&server)
        .await;
    let file = dir.path().join("interrupted.jsonl");
    let mut child = command(&config, args, &file).spawn().unwrap();
    let reached = timeout(Duration::from_secs(20), entered.notified())
        .await
        .is_ok();
    let prefix = fs::read(&file);
    if child.try_wait().unwrap().is_none() {
        child.kill().await.unwrap();
    }
    let output = child.wait_with_output().await.unwrap();
    assert!(reached, "request never reached: {output:?}");
    assert!(output.stdout.is_empty());
    assert_eq!(prefix.unwrap(), fs::read(&file).unwrap());
    assert_eq!(
        rows(&file),
        vec![
            json!({"version":1,"server":server.uri(),"ids":ids}),
            json!({"id":7,"outcome":"confirmed","receipt":receipt()})
        ]
    );
}

#[tokio::test]
async fn receipt_file_survives_kill_during_second_put() {
    interrupted(
        &["update", "7", "9", "--summary", "new"],
        "PUT",
        "/rest/bug/9",
        &[7, 9],
    )
    .await;
}

#[tokio::test]
async fn receipt_file_survives_kill_before_tagging_finishes() {
    interrupted(
        &["update", "7", "--comment", "body", "--comment-tag", "read"],
        "GET",
        "/rest/bug/7/comment",
        &[7],
    )
    .await;
}

#[tokio::test]
async fn receipt_file_table_output_keeps_a_confirmed_update_after_tag_failure() {
    let (server, dir, config) = setup_isolated_env().await;
    confirmed(&server).await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/7/comment"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&server)
        .await;
    let file = dir.path().join("result.jsonl");
    let output = run(
        &config,
        &[
            "update",
            "7",
            "--comment",
            "body",
            "--comment-tag",
            "read",
            "--output",
            "table",
        ],
        &file,
        11,
    )
    .await;
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("Updated bug #7"));
    assert_eq!(
        rows(&file)[1],
        json!({"id":7,"outcome":"confirmed","receipt":receipt()})
    );
}

#![expect(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub(super) async fn process(config: &Path, args: &[&str], input: Option<&[u8]>) -> Output {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"));
    command.env_clear();
    for name in ["PATH", "TMPDIR", "GH_HOST", "GH_REPO"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("HOME", config.parent().unwrap())
        .current_dir(config.parent().unwrap())
        .env("RUST_LOG", "off")
        .arg("--config")
        .arg(config)
        .arg("--json")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .env_remove("BZR_SERVER");
    let mut child = command.spawn().unwrap();
    let mut writer = child.stdin.take();
    if let Some(input) = input {
        writer.as_mut().unwrap().write_all(input).await.unwrap();
        drop(writer.take());
    }
    // None deliberately keeps the pipe open: validation/literal inputs must not read it.
    let finished = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    if finished.is_err() {
        child.kill().await.unwrap();
        child.wait().await.unwrap();
    }
    assert!(finished.is_ok(), "command blocked reading stdin: {args:?}");
    drop(writer);
    child.wait_with_output().await.unwrap()
}

fn data(output: &Output) -> Value {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["data"].clone()
}

fn error(output: &Output, code: i32) -> Value {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    serde_json::from_slice::<Value>(&output.stderr).unwrap()["error"].clone()
}

async fn source(mock: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/bug/100"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bugs": [{
            "id":100,"product":"P","component":["C"],"summary":"S","version":["v"]
        }]})))
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/100/comment"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"bugs":{"100":{
                "comments":[{"id":1,"count":0,"text":"inherited"}]
            }}})),
        )
        .mount(mock)
        .await;
}

#[tokio::test]
async fn body_inputs_process_comment_sources_and_private_preview() {
    let (mock, tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    let file = tmp.path().join("comment.txt");
    std::fs::write(&file, "note").unwrap();
    std::fs::write(config.parent().unwrap().join("-"), "note").unwrap();
    for (flag, value, input) in [
        ("--with-comment", "-", None),
        ("--with-comment-file", file.to_str().unwrap(), None),
        ("--with-comment-file", "./-", None),
        ("--with-comment-file", "-", Some(b"note".as_slice())),
    ] {
        let output = process(
            &config,
            &[
                "bug",
                "create",
                "--product",
                "P",
                "--component",
                "C",
                "--summary",
                "S",
                "--description",
                "D",
                flag,
                value,
                "--with-comment-private",
                "--no-input",
                "--dry-run",
            ],
            input,
        )
        .await;
        let preview = data(&output);
        assert_eq!(
            preview["changes"]["comment"],
            if flag == "--with-comment" {
                "-"
            } else {
                "note"
            }
        );
        assert_eq!(preview["changes"]["comment_private"], true);
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn body_inputs_process_conflicts_reject_before_reading() {
    let (mock, _tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    for flags in [
        vec!["--description", "-", "--with-comment-file", "-"],
        vec!["--description-file", "-", "--with-comment-file", "-"],
        vec![
            "--description",
            "D",
            "--field-json",
            "-",
            "--with-comment-file",
            "-",
        ],
        vec!["--from-json", "-", "--description", "-"],
        vec!["--from-json", "-", "--description-file", "-"],
        vec!["--with-comment-file", "-"],
        vec!["--field-json", "-"],
    ] {
        let mut args = vec![
            "bug",
            "create",
            "--product",
            "P",
            "--component",
            "C",
            "--summary",
            "S",
        ];
        args.extend(flags);
        let detail = error(&process(&config, &args, None).await, 7);
        assert!(detail["message"].as_str().unwrap().contains("stdin"));
        assert!(detail["message"]
            .as_str()
            .unwrap()
            .contains("--description"));
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn body_inputs_process_batch_description_is_uniform() {
    let (mock, tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    let batch = tmp.path().join("batch.json");
    let body = tmp.path().join("description.txt");
    std::fs::write(
        &batch,
        json!([
            {"product":"P","component":"C","summary":"a","description":"old"},
            {"product":"P","component":"C","summary":"b","description":"old"}
        ])
        .to_string(),
    )
    .unwrap();
    for text in ["replacement", ""] {
        std::fs::write(&body, text).unwrap();
        for (flag, value, input) in [
            ("--description", "-", Some(text.as_bytes())),
            ("--description-file", "-", Some(text.as_bytes())),
            ("--description-file", body.to_str().unwrap(), None),
        ] {
            let output = process(
                &config,
                &[
                    "bug",
                    "create",
                    "--from-json",
                    batch.to_str().unwrap(),
                    flag,
                    value,
                    "--dry-run",
                ],
                input,
            )
            .await;
            let preview = data(&output);
            for change in preview["changes"].as_array().unwrap() {
                assert_eq!(change["description"], text);
            }
        }
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn body_inputs_process_reserved_privacy_key() {
    let (mock, tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    for private in [false, true] {
        for extra in ["true", "false"] {
            let field = format!("comment_private={extra}");
            let mut args = vec![
                "bug",
                "create",
                "--product",
                "P",
                "--component",
                "C",
                "--summary",
                "S",
                "--description",
                "D",
                "--with-comment",
                "note",
                "--field",
                &field,
                "--dry-run",
            ];
            if private {
                args.push("--with-comment-private");
            }
            assert_eq!(
                error(&process(&config, &args, None).await, 7)["field"],
                "--field"
            );
            for array in [false, true] {
                let entry = json!({"product":"P","component":"C","summary":"S",
                    "description":"D","comment":{"body":"note","is_private":private}});
                let document = if array {
                    json!([entry.clone(), entry])
                } else {
                    entry
                };
                let file = tmp.path().join("input.json");
                std::fs::write(&file, document.to_string()).unwrap();
                let output = process(
                    &config,
                    &[
                        "bug",
                        "create",
                        "--from-json",
                        file.to_str().unwrap(),
                        "--field",
                        &field,
                        "--dry-run",
                    ],
                    None,
                )
                .await;
                assert_eq!(error(&output, 7)["field"], "--field");
            }
        }
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn body_inputs_process_clone_file_stdin_literal_and_empty() {
    let (mock, tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    source(&mock).await;
    let file = tmp.path().join("description.txt");
    for text in ["replacement", ""] {
        std::fs::write(&file, text).unwrap();
        std::fs::write(config.parent().unwrap().join("-"), text).unwrap();
        for (value, input) in [
            (file.to_str().unwrap(), None),
            ("./-", None),
            ("-", Some(text.as_bytes())),
        ] {
            let output = process(
                &config,
                &[
                    "bug",
                    "clone",
                    "100",
                    "--description-file",
                    value,
                    "--dry-run",
                ],
                input,
            )
            .await;
            assert_eq!(data(&output)["changes"]["description"], text);
        }
    }
    let literal = process(
        &config,
        &["bug", "clone", "100", "--description", "-", "--dry-run"],
        None,
    )
    .await;
    assert_eq!(data(&literal)["changes"]["description"], "-");
    let inherited = process(&config, &["bug", "clone", "100", "--dry-run"], None).await;
    assert_eq!(data(&inherited)["changes"]["description"], "inherited");
    assert!(mock
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|r| r.method.as_str() == "GET"));
}

#[tokio::test]
async fn body_inputs_process_bad_local_inputs_do_not_connect() {
    let (mock, tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    let invalid = tmp.path().join("invalid.txt");
    std::fs::write(&invalid, [0xff]).unwrap();
    for file in [
        tmp.path().join("missing"),
        invalid,
        tmp.path().to_path_buf(),
        std::path::PathBuf::from("-/"),
        std::path::PathBuf::from("-/."),
    ] {
        for command in ["create", "clone", "update"] {
            let mut args = if command == "create" {
                vec![
                    "bug",
                    "create",
                    "--product",
                    "P",
                    "--component",
                    "C",
                    "--summary",
                    "S",
                    "--description",
                    "D",
                    "--with-comment-file",
                ]
            } else if command == "clone" {
                vec!["bug", "clone", "100", "--description-file"]
            } else {
                vec!["bug", "update", "100", "--comment-file"]
            };
            let file_flag = format!("{}={}", args.pop().unwrap(), file.to_str().unwrap());
            args.push(&file_flag);
            error(&process(&config, &args, None).await, 7);
        }
    }
    for input in [b"".as_slice(), b" \n"] {
        let output = process(
            &config,
            &[
                "bug",
                "create",
                "--product",
                "P",
                "--component",
                "C",
                "--summary",
                "S",
                "--description",
                "D",
                "--with-comment-file",
                "-",
            ],
            Some(input),
        )
        .await;
        assert_eq!(error(&output, 7)["field"], "--with-comment-file");
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn body_inputs_process_private_comment_reaches_api() {
    let (mock, _tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id":50})))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/50/comment"))
        .and(body_partial_json(
            json!({"comment":"private note","is_private":true}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id":51})))
        .expect(1)
        .mount(&mock)
        .await;
    let output = process(
        &config,
        &[
            "bug",
            "create",
            "--product",
            "P",
            "--component",
            "C",
            "--summary",
            "S",
            "--description",
            "D",
            "--with-comment-file",
            "-",
            "--with-comment-private",
        ],
        Some(b"private note"),
    )
    .await;
    assert_eq!(data(&output)["id"], 50);
}

#[tokio::test]
async fn body_inputs_process_non_utf8_stdin() {
    let (mock, _tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    for args in [
        vec!["bug", "clone", "100", "--description-file", "-"],
        vec![
            "bug",
            "create",
            "--product",
            "P",
            "--component",
            "C",
            "--summary",
            "S",
            "--description",
            "D",
            "--with-comment-file",
            "-",
        ],
    ] {
        error(&process(&config, &args, Some(&[0xff])).await, 6);
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn body_inputs_process_public_preview_and_unreserved_field() {
    let (_mock, _tmp, config) = bzr::test_helpers::setup_isolated_env().await;
    let mut args = vec![
        "bug",
        "create",
        "--product",
        "P",
        "--component",
        "C",
        "--summary",
        "S",
        "--description",
        "D",
        "--dry-run",
    ];
    let mut public = args.clone();
    public.extend(["--with-comment", "note"]);
    let preview = data(&process(&config, &public, None).await);
    assert_eq!(preview["changes"]["comment"], "note");
    assert!(preview["changes"].get("comment_private").is_none());
    args.extend(["--field", "comment_private=true"]);
    assert_eq!(
        data(&process(&config, &args, None).await)["changes"]["comment_private"],
        "true"
    );
}

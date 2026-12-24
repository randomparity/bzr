#![expect(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::{json, Value};

use super::bug_input_sources::process;

/// Nothing listens here, and the configuration is empty, so any connection or
/// credential lookup fails the run.
const OFFLINE: [&str; 2] = ["--server-url", "http://127.0.0.1:1"];

fn empty_config() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::TempDir::new().unwrap();
    let config = tmp.path().join("config.toml");
    std::fs::write(&config, "").unwrap();
    (tmp, config)
}

/// Arguments, standard input, exit code, and text the error message contains.
type RejectedCall<'a> = (&'a [&'a str], Option<&'a [u8]>, i32, &'a str);

async fn run(config: &Path, args: &[&str], input: Option<&[u8]>) -> Output {
    let args: Vec<_> = OFFLINE.iter().chain(args).copied().collect();
    process(config, &args, input).await
}

fn error(output: &Output) -> Value {
    assert!(output.stdout.is_empty());
    serde_json::from_slice::<Value>(&output.stderr).unwrap()["error"].clone()
}

#[tokio::test]
async fn small_mutation_previews_read_every_comment_body_source() {
    let (tmp, config) = empty_config();
    let text = "  café\n\"ready\"  \n";
    let file = tmp.path().join("body.txt");
    std::fs::write(&file, text).unwrap();
    let file = file.to_str().unwrap();
    let piped = Some(text.as_bytes());

    for (source, input) in [
        (&["--body", text][..], None),
        (&["--body-file", file][..], None),
        (&["--body-file", "-"][..], piped),
        (&["--body", "-"][..], piped),
        (&[][..], piped),
    ] {
        let mut args = vec!["--dry-run", "comment", "add", "42"];
        args.extend(source);
        let output = run(&config, &args, input).await;
        assert_eq!(output.status.code(), Some(0), "{source:?}: {output:?}");
        let preview: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            preview["data"]["changes"],
            json!({"bug_id": 42, "comment": text, "is_private": false}),
            "{source:?}"
        );
    }
}

#[tokio::test]
async fn small_mutation_previews_reject_input_like_the_real_command() {
    let (tmp, config) = empty_config();
    let missing = tmp.path().join("missing.txt");
    let missing = missing.to_str().unwrap();
    let too_big = u64::MAX.to_string();

    let cases: [RejectedCall<'_>; 11] = [
        (&["bug", "tag", "1"], None, 7, "no bug tag changes"),
        (
            &["bug", "tag", &too_big, "--add", "t"],
            None,
            7,
            "XML-RPC signed integer range",
        ),
        (&["comment", "tag", "1"], None, 7, "no comment tag changes"),
        (
            &["group", "add-user", "--group", "g", "--user", "."],
            None,
            7,
            "user identifier",
        ),
        (
            &["group", "remove-user", "--group", "g", "--user", ""],
            None,
            7,
            "user identifier",
        ),
        (
            &["comment", "add", "1", "--body", " "],
            None,
            7,
            "empty comment",
        ),
        (
            &["comment", "add", "1", "--body-file", missing],
            None,
            7,
            "could not be read",
        ),
        (
            &["comment", "add", "1", "--body", "-"],
            Some(b"\xff"),
            6,
            "read --body from stdin",
        ),
        (
            &["--no-input", "comment", "add", "1"],
            None,
            7,
            "no comment body supplied",
        ),
        // One bug and one body per call: there is no batch form to preview.
        (
            &["comment", "add", "1", "2", "--body", "t"],
            None,
            2,
            "unexpected argument",
        ),
        (
            &["comment", "add", "1", "--body", "t", "--body-file", missing],
            None,
            2,
            "cannot be used with",
        ),
    ];
    for (args, input, code, message) in cases {
        let preview_args: Vec<_> = std::iter::once("--dry-run")
            .chain(args.iter().copied())
            .collect();
        let real = run(&config, args, input).await;
        let preview = run(&config, &preview_args, input).await;
        assert_eq!(real.status.code(), Some(code), "{args:?}: {real:?}");
        assert_eq!(preview.status.code(), Some(code), "{args:?}: {preview:?}");
        let reported = error(&preview)["message"].as_str().unwrap().to_string();
        assert!(reported.contains(message), "{args:?}: {reported}");
        assert_eq!(error(&real)["message"], reported.as_str(), "{args:?}");
    }
}

#![expect(clippy::unwrap_used)]

use std::path::Path;

use serde_json::{json, Value};

use super::bug_input_sources::process;

/// Arguments after `attachment`, standard input, exit code, and text the error
/// message contains.
type RejectedCall<'a> = (&'a [&'a str], Option<&'a [u8]>, i32, &'a str);

/// Runs a command with nothing listening on the server URL and an empty
/// configuration, so any connection or credential lookup fails the run.
/// Returns the exit code and the parsed standard output or standard error.
async fn run(config: &Path, args: &[&str], input: Option<&[u8]>) -> (i32, Value) {
    let args: Vec<_> = ["--server-url", "http://127.0.0.1:1"]
        .iter()
        .chain(args)
        .copied()
        .collect();
    let output = process(config, &args, input).await;
    let code = output.status.code().unwrap();
    let body = if code == 0 {
        &output.stdout
    } else {
        assert!(output.stdout.is_empty(), "{output:?}");
        &output.stderr
    };
    (code, serde_json::from_slice(body).unwrap())
}

#[tokio::test]
async fn attachment_preview_reads_every_comment_source() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config = tmp.path().join("config.toml");
    std::fs::write(&config, "").unwrap();
    let file = tmp.path().join("fix.patch");
    std::fs::write(&file, "diff").unwrap();
    let file = file.to_str().unwrap();
    let text = "  café\n\"ready\"  \n";
    let notes = tmp.path().join("notes.md");
    std::fs::write(&notes, text).unwrap();
    let notes = notes.to_str().unwrap();
    let piped = Some(text.as_bytes());

    for (source, input) in [
        (["--comment", text], None),
        (["--comment-file", notes], None),
        (["--comment", "-"], piped),
        (["--comment-file", "-"], piped),
    ] {
        let mut args = vec!["--dry-run", "attachment", "upload", "42", file];
        args.extend(source);
        let (code, preview) = run(&config, &args, input).await;
        assert_eq!(code, 0, "{source:?}: {preview}");
        let changes = &preview["data"]["changes"];
        assert_eq!(changes["comment"], text, "{source:?}");
        assert_eq!(changes["comment_private"], json!(false), "{source:?}");
    }
}

#[tokio::test]
async fn attachment_preview_rejects_input_like_the_real_command() {
    let tmp = tempfile::TempDir::new().unwrap();
    let config = tmp.path().join("config.toml");
    std::fs::write(&config, "").unwrap();
    let file = tmp.path().join("fix.patch");
    std::fs::write(&file, "diff").unwrap();
    let binary = tmp.path().join("binary.md");
    std::fs::write(&binary, b"\xff").unwrap();
    let missing = tmp.path().join("missing");
    let [file, binary, missing, dir] =
        [&file, &binary, &missing, tmp.path()].map(|path| path.to_str().unwrap());

    let cases: [RejectedCall<'_>; 14] = [
        (&["upload", "1", missing], None, 6, "failed to read"),
        (&["upload", "1", dir], None, 6, "failed to read"),
        (&["upload", "1", "1", file], None, 7, "more than once"),
        (
            &["upload", "1", file, "--flag", "x"],
            None,
            7,
            "invalid flag",
        ),
        (
            &["upload", "1", file, "--comment-private"],
            None,
            7,
            "--comment-private requires",
        ),
        (
            &["upload", "1", file, "--comment", " "],
            None,
            7,
            "empty comment",
        ),
        (
            &["upload", "1", file, "--comment-file", missing],
            None,
            7,
            "could not be read",
        ),
        (
            &["upload", "1", file, "--comment-file", binary],
            None,
            7,
            "could not be read",
        ),
        (
            &["upload", "1", file, "--comment", "-"],
            Some(b"\xff"),
            6,
            "from stdin",
        ),
        // The first failing check is the same one in both modes.
        (
            &["upload", "1", missing, "--flag", "x", "--comment", " "],
            None,
            7,
            "invalid flag",
        ),
        (
            &[
                "upload",
                "1",
                file,
                "--comment",
                "a",
                "--comment-file",
                file,
            ],
            None,
            2,
            "cannot be used with",
        ),
        (&["update", "7"], None, 7, "no attachment fields to update"),
        (&["update", "7", "--flag", "x"], None, 7, "invalid flag"),
        (&["update", "x", "--patch"], None, 2, "invalid value"),
    ];
    for (args, input, code, message) in cases {
        let real: Vec<_> = std::iter::once("attachment")
            .chain(args.iter().copied())
            .collect();
        let preview: Vec<_> = std::iter::once("--dry-run").chain(real.clone()).collect();
        let (real_code, real) = run(&config, &real, input).await;
        let (preview_code, preview) = run(&config, &preview, input).await;
        assert_eq!(real_code, code, "{args:?}: {real}");
        assert_eq!(preview_code, code, "{args:?}: {preview}");
        assert_eq!(preview["error"], real["error"], "{args:?}");
        let reported = preview["error"]["message"].as_str().unwrap();
        assert!(reported.contains(message), "{args:?}: {reported}");
    }
}

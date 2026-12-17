#![expect(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn fixture_git(root: &Path, arguments: &[&str]) -> std::process::Output {
    let config = root.join("empty-config");
    fs::write(&config, "").unwrap();
    let mut command = Command::new("git");
    command.env_clear();
    for name in [
        "PATH",
        "SystemRoot",
        "SYSTEMROOT",
        "TMPDIR",
        "TEMP",
        "TMP",
        "CONTAINER_HOST",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", &config);
    let output = command
        .current_dir(root)
        .args([
            "-c",
            "user.name=RuntimeFixture",
            "-c",
            "user.email=fixture",
            "-c",
            "commit.gpgsign=false",
        ])
        .arg("-c")
        .arg(format!(
            "core.hooksPath={}",
            root.join("empty-hooks").display()
        ))
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output
}

#[test]
fn test_runtime_prebuilt_collector_rejects_another_checkout_before_output() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    fs::create_dir(root.join("empty-hooks")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        concat!(
            "[package]\nname = \"runtime-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            "[lib]\npath = \"lib.rs\"\n",
        ),
    )
    .unwrap();
    fs::write(root.join("lib.rs"), "").unwrap();
    fs::write(
        root.join("rust-toolchain.toml"),
        include_str!("../../rust-toolchain.toml"),
    )
    .unwrap();
    fixture_git(root, &["init", "--quiet"]);
    fixture_git(
        root,
        &["commit", "--quiet", "--allow-empty", "-m", "fixture"],
    );
    let jsonl = root.join("existing.jsonl");
    fs::write(&jsonl, "preserve").unwrap();
    let markdown = root.join("absent.md");
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for (cwd, message) in [
        (workspace, "create fresh runtime output"),
        (root, "workspace that built this xtask"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .current_dir(cwd)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .args([
                "test-runtime",
                "collect",
                "--context",
                "fixture",
                "--runs",
                "1",
            ])
            .arg("--jsonl")
            .arg(&jsonl)
            .arg("--markdown")
            .arg(&markdown)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "{output:?}"
        );
        assert_eq!(fs::read_to_string(&jsonl).unwrap(), "preserve");
        assert!(!markdown.exists());
    }
}

#[test]
fn test_runtime_future_history_fails_before_output_even_when_output_exists() {
    let fixture = tempfile::tempdir().unwrap();
    let history = fixture.path().join("future.jsonl");
    let record = serde_json::json!({
        "schema_version": 1, "timestamp_ms": u64::MAX, "commit": "fixture",
        "context": {"label":"fixture", "os":"fixture", "arch":"fixture",
            "rustc":"fixture", "cargo":"fixture", "threads":1, "runs":1,
            "policy":"fixture", "steering_sha256":"fixture"},
        "build_seconds":0.0, "doctest_check_seconds":0.0, "failure":null,
        "targets":[{"id":"fixture:lib:fixture", "counts":{
            "passed":0, "failed":0, "ignored":0, "measured":0, "filtered":0},
            "seconds":[0.0], "median_seconds":0.0}], "doctests":[]
    });
    fs::write(&history, serde_json::to_string(&record).unwrap()).unwrap();
    let jsonl = fixture.path().join("existing.jsonl");
    // An output collision bounds the test if preflight regresses and would launch tests.
    fs::write(&jsonl, "preserve").unwrap();
    let markdown = fixture.path().join("absent.md");
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(workspace)
        .args([
            "test-runtime",
            "collect",
            "--context",
            "fixture",
            "--runs",
            "1",
        ])
        .arg("--history")
        .arg(&history)
        .arg("--jsonl")
        .arg(&jsonl)
        .arg("--markdown")
        .arg(&markdown)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("history must precede"),
        "{output:?}"
    );
    assert_eq!(fs::read_to_string(&jsonl).unwrap(), "preserve");
    assert!(!markdown.exists());
}

#[test]
fn test_runtime_collection_ignores_inherited_foreign_git_selection() {
    let fixture = tempfile::tempdir().unwrap();
    let foreign = fixture.path();
    fs::create_dir(foreign.join("empty-hooks")).unwrap();
    fixture_git(foreign, &["init", "--quiet"]);
    fixture_git(
        foreign,
        &["commit", "--quiet", "--allow-empty", "-m", "foreign"],
    );
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let expected = fixture_git(
        foreign,
        &["-C", workspace.to_str().unwrap(), "rev-parse", "HEAD"],
    );
    let jsonl = foreign.join("run.jsonl");
    let markdown = foreign.join("run.md");
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(workspace)
        .env("GIT_DIR", foreign.join(".git"))
        .env("GIT_COMMON_DIR", foreign.join(".git"))
        .env("GIT_WORK_TREE", foreign)
        .env("CARGO_TARGET_DIR", foreign.join("target"))
        .env("RUSTFLAGS", "--bzr-test-runtime-invalid-flag")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC")
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .args([
            "test-runtime",
            "collect",
            "--context",
            "fixture",
            "--runs",
            "1",
        ])
        .arg("--jsonl")
        .arg(&jsonl)
        .arg("--markdown")
        .arg(&markdown)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let record: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&jsonl).unwrap()).unwrap();
    assert_eq!(
        record["commit"],
        String::from_utf8(expected.stdout).unwrap().trim()
    );
    assert!(record["failure"].is_string());
    assert_eq!(record["targets"].as_array().unwrap().len(), 0);
    assert!(markdown.exists());
}

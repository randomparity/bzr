//! Binary proof with open pipes, PTYs and synthetic input only.
#![expect(clippy::unwrap_used)]

use std::io::{Read, Seek};
use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

struct CapturedChild {
    child: Child,
    stdout: std::fs::File,
    stderr: std::fs::File,
}

fn spawn(command: &mut Command) -> CapturedChild {
    let stdout = tempfile::tempfile().unwrap();
    let stderr = tempfile::tempfile().unwrap();
    let child = command
        .stdout(stdout.try_clone().unwrap())
        .stderr(stderr.try_clone().unwrap())
        .spawn()
        .unwrap();
    CapturedChild {
        child,
        stdout,
        stderr,
    }
}

fn read_capture(file: &mut std::fs::File) -> std::io::Result<Vec<u8>> {
    const LIMIT: u64 = 1024 * 1024;
    file.rewind()?;
    let mut output = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut output)?;
    if output.len() as u64 > LIMIT {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "synthetic child output exceeded the capture limit",
        ));
    }
    Ok(output)
}

async fn collect(process: &mut CapturedChild, deadline: Duration) -> std::io::Result<Output> {
    let result = tokio::time::timeout(deadline, process.child.wait())
        .await
        .unwrap_or_else(|_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "binary blocked on input",
            ))
        });
    if result.is_err() && process.child.try_wait()?.is_none() {
        process.child.kill().await?;
    }
    Ok(Output {
        status: result?,
        stdout: read_capture(&mut process.stdout)?,
        stderr: read_capture(&mut process.stderr)?,
    })
}

async fn finish(mut child: CapturedChild) -> Output {
    collect(&mut child, Duration::from_secs(15)).await.unwrap()
}

fn command(config: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bzr"));
    command
        .kill_on_drop(true)
        .arg("--config")
        .arg(config)
        .args(args)
        .env_remove("BZR_SERVER")
        .env_remove("BZR_NO_INPUT")
        .env_remove("BZR_KEYRING_TEST_SECRET")
        .env("RUST_LOG", "off")
        .env("NO_PROXY", "127.0.0.1,localhost");
    command
}

fn config_fixture(root: &Path) -> std::path::PathBuf {
    let config = root.join("config.toml");
    std::fs::write(
        &config,
        r#"default_server = "test"
[servers.test]
url = "http://127.0.0.1:1"
api_key = "synthetic"
api_mode = "rest"
[servers.login]
url = "http://127.0.0.1:1"
api_mode = "rest"
[servers.helper]
url = "http://127.0.0.1:1"
api_key_command = ["never-launch-q1332"]
"#,
    )
    .unwrap();
    config
}

fn missing_inputs() -> Vec<(Vec<&'static str>, i32, &'static str)> {
    vec![
        (
            vec![
                "bug",
                "create",
                "--product",
                "P",
                "--component",
                "C",
                "--summary",
                "S",
            ],
            7,
            "--description",
        ),
        (vec!["comment", "add", "1"], 7, "--body"),
        (
            vec![
                "--server",
                "login",
                "auth",
                "login",
                "--email",
                "a@example.test",
            ],
            7,
            "--password-env",
        ),
        (
            vec!["config", "set-keyring", "test"],
            if cfg!(feature = "keyring") { 7 } else { 12 },
            if cfg!(feature = "keyring") {
                "--api-key-env"
            } else {
                "--features keyring"
            },
        ),
        (
            vec![
                "--yes",
                "config",
                "set-server",
                "new",
                "--url",
                "https://127.0.0.1:1",
                "--tls-pin-now",
            ],
            7,
            "--tls-pin-sha256",
        ),
        (
            vec!["--server", "helper", "bug", "view", "1"],
            7,
            "--api-key-env",
        ),
        (
            vec![
                "bug", "update", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11",
                "--status", "NEW",
            ],
            7,
            "--yes",
        ),
    ]
}

fn assert_error(output: &Output, code: i32, hint: &str) {
    let error = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{error}");
    assert!(error.contains(hint), "missing {hint}: {error}");
    assert!(!error.contains("synthetic-never-print"), "{error}");
}

#[tokio::test]
async fn no_input_open_pipe_exits_without_eof_or_network() {
    let root = tempfile::tempdir().unwrap();
    let config = config_fixture(root.path());
    let before = std::fs::read(&config).unwrap();
    for (args, code, hint) in missing_inputs() {
        let mut command = command(&config, &args);
        command.arg("--no-input").stdin(Stdio::piped());
        let mut child = spawn(&mut command);
        let open_pipe = child.child.stdin.take().unwrap();
        let output = finish(child).await;
        drop(open_pipe);
        assert_error(&output, code, hint);
        assert_eq!(std::fs::read(&config).unwrap(), before);
    }
}

#[cfg(unix)]
fn terminal() -> (std::fs::File, std::fs::File) {
    use std::os::fd::FromRawFd;
    let (mut master, mut slave) = (0, 0);
    // SAFETY: outputs are valid writable descriptors; optional arguments may be null.
    assert_eq!(
        unsafe {
            libc::openpty(
                &raw mut master,
                &raw mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        0
    );
    // SAFETY: openpty returned newly owned descriptors.
    unsafe {
        (
            std::fs::File::from_raw_fd(master),
            std::fs::File::from_raw_fd(slave),
        )
    }
}

#[cfg(unix)]
#[tokio::test]
async fn no_input_pty_exits_without_prompts_or_editor() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let config = config_fixture(root.path());
    let editor = root.path().join("editor");
    std::fs::write(&editor, "#!/bin/sh\nprintf called > \"$0.called\"\n").unwrap();
    std::fs::set_permissions(&editor, std::fs::Permissions::from_mode(0o700)).unwrap();
    let (master, slave) = terminal();
    for (args, code, hint) in missing_inputs() {
        let mut command = command(&config, &args);
        command
            .arg("--no-input")
            .env("EDITOR", &editor)
            .stdin(slave.try_clone().unwrap());
        assert_error(&finish(spawn(&mut command)).await, code, hint);
        assert!(!editor.with_extension("called").exists());
    }
    drop(master);
}

#[tokio::test]
async fn no_input_environment_values_and_flag_precedence_reach_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let config = config_fixture(root.path());
    for value in ["1", "TRUE", "yes", "on", "0", "FALSE", "no", "off", ""] {
        let mut command = command(&config, &["schema", "bug"]);
        command.env("BZR_NO_INPUT", value).stdin(Stdio::null());
        assert!(
            finish(spawn(&mut command)).await.status.success(),
            "{value}"
        );
    }
    let mut invalid = command(&config, &["schema", "bug"]);
    invalid.env("BZR_NO_INPUT", "invalid").stdin(Stdio::null());
    assert_error(&finish(spawn(&mut invalid)).await, 7, "BZR_NO_INPUT");
    invalid.arg("--no-input");
    assert!(finish(spawn(&mut invalid)).await.status.success());
    let mut env = command(&config, &["comment", "add", "1"]);
    env.env("BZR_NO_INPUT", "YES").stdin(Stdio::piped());
    let mut child = spawn(&mut env);
    let pipe = child.child.stdin.take().unwrap();
    assert_error(&finish(child).await, 7, "--body");
    drop(pipe);
}

#[tokio::test]
async fn no_input_explicit_stdin_and_environment_login_reach_mock() {
    let (mock, root, config) = bzr::test_helpers::setup_isolated_env().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/comment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id":2})))
        .expect(1)
        .mount(&mock)
        .await;
    let mut comment = command(
        &config,
        &["--no-input", "comment", "add", "1", "--body-file", "-"],
    );
    comment.stdin(Stdio::piped());
    let mut child = spawn(&mut comment);
    child
        .child
        .stdin
        .take()
        .unwrap()
        .write_all(b"explicit body")
        .await
        .unwrap();
    let output = finish(child).await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let login_config = root.path().join("login.toml");
    std::fs::write(
        &login_config,
        format!(
            "default_server = \"login\"\n[servers.login]\nurl = {:?}\napi_mode = \"rest\"\n",
            mock.uri()
        ),
    )
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/rest/login"))
        .and(query_param("password", "synthetic-never-print"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"id":1,"token":"synthetic-token"})),
        )
        .expect(2)
        .mount(&mock)
        .await;
    for source in ["--password-env", "--password-stdin"] {
        let mut login = command(
            &login_config,
            &[
                "--no-input",
                "auth",
                "login",
                "--email",
                "a@example.test",
                source,
            ],
        );
        if source == "--password-env" {
            login
                .arg("Q1332_PASSWORD")
                .env("Q1332_PASSWORD", "synthetic-never-print")
                .stdin(Stdio::null());
        } else {
            login.stdin(Stdio::piped());
        }
        let mut child = spawn(&mut login);
        if let Some(mut pipe) = child.child.stdin.take() {
            pipe.write_all(b"synthetic-never-print\r\n").await.unwrap();
        }
        let output = finish(child).await;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stderr).contains("synthetic-never-print"));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn no_input_non_unicode_environment_reaches_dispatch() {
    use std::os::unix::ffi::OsStringExt;
    let root = tempfile::tempdir().unwrap();
    let config = config_fixture(root.path());
    let mut command = command(&config, &["schema", "bug"]);
    command
        .env("BZR_NO_INPUT", std::ffi::OsString::from_vec(vec![0xff]))
        .stdin(Stdio::null());
    assert_error(&finish(spawn(&mut command)).await, 7, "BZR_NO_INPUT");
    command.arg("--no-input");
    assert!(finish(spawn(&mut command)).await.status.success());
}

fn collection_fixture(mode: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .kill_on_drop(true)
        .args(["--exact", "no_input_collection_fixture", "--nocapture"])
        .env("BZR_Q1332_COLLECTION_ROLE", mode)
        .stdin(Stdio::piped());
    command
}

#[test]
fn no_input_collection_fixture() {
    use std::io::Write as _;
    let Some(mode) = std::env::var_os("BZR_Q1332_COLLECTION_ROLE") else {
        return;
    };
    if mode == "output" {
        let payload = vec![b'x'; 256 * 1024];
        std::io::stdout().write_all(&payload).unwrap();
        std::io::stderr().write_all(&payload).unwrap();
    } else {
        assert_eq!(mode, "blocked");
        std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
    }
}

#[tokio::test]
async fn no_input_collection_preserves_large_output() {
    let output = finish(spawn(&mut collection_fixture("output"))).await;
    assert!(output.status.success());
    assert!(output.stdout.len() >= 256 * 1024);
    assert!(output.stderr.len() >= 256 * 1024);
}

#[tokio::test]
async fn no_input_collection_timeout_kills_and_reaps_owned_child() {
    let mut child = spawn(&mut collection_fixture("blocked"));
    let pipe = child.child.stdin.take().unwrap();
    let result = collect(&mut child, Duration::from_millis(100)).await;
    let reaped = child.child.id().is_none();
    if !reaped {
        child.child.kill().await.unwrap();
    }
    drop(pipe);
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
    assert!(reaped, "deadline must kill and reap the owned child");
    assert!(child.child.try_wait().unwrap().is_some());
}

#[test]
fn no_input_collection_rejects_oversized_capture() {
    use std::io::Write as _;
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&vec![b'x'; 1024 * 1024]).unwrap();
    assert_eq!(read_capture(&mut file).unwrap().len(), 1024 * 1024);
    file.write_all(b"x").unwrap();
    assert_eq!(
        read_capture(&mut file).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
}

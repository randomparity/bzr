//! Binary proof with open pipes, PTYs and synthetic input only.
#![expect(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

struct OwnedChild(Option<Child>);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

async fn finish(child: Child) -> Output {
    let mut child = OwnedChild(Some(child));
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if child.0.as_mut().unwrap().try_wait().unwrap().is_some() {
            break;
        }
        assert!(Instant::now() < deadline, "binary blocked on input");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    child.0.take().unwrap().wait_with_output().unwrap()
}

fn command(config: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bzr"));
    command
        .arg("--config")
        .arg(config)
        .args(args)
        .env_remove("BZR_NO_INPUT")
        .env_remove("BZR_KEYRING_TEST_SECRET")
        .env("RUST_LOG", "off")
        .env("NO_PROXY", "127.0.0.1,localhost")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
        let mut child = command.spawn().unwrap();
        let open_pipe = child.stdin.take().unwrap();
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
        assert_error(&finish(command.spawn().unwrap()).await, code, hint);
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
            finish(command.spawn().unwrap()).await.status.success(),
            "{value}"
        );
    }
    let mut invalid = command(&config, &["schema", "bug"]);
    invalid.env("BZR_NO_INPUT", "invalid").stdin(Stdio::null());
    assert_error(&finish(invalid.spawn().unwrap()).await, 7, "BZR_NO_INPUT");
    invalid.arg("--no-input");
    assert!(finish(invalid.spawn().unwrap()).await.status.success());
    let mut env = command(&config, &["comment", "add", "1"]);
    env.env("BZR_NO_INPUT", "YES").stdin(Stdio::piped());
    let mut child = env.spawn().unwrap();
    let pipe = child.stdin.take().unwrap();
    assert_error(&finish(child).await, 7, "--body");
    drop(pipe);
}

#[tokio::test]
async fn no_input_explicit_stdin_and_environment_login_reach_mock() {
    use std::io::Write;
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
    let mut child = comment.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"explicit body")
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
        let mut child = login.spawn().unwrap();
        if let Some(mut pipe) = child.stdin.take() {
            pipe.write_all(b"synthetic-never-print\r\n").unwrap();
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
    assert_error(&finish(command.spawn().unwrap()).await, 7, "BZR_NO_INPUT");
    command.arg("--no-input");
    assert!(finish(command.spawn().unwrap()).await.status.success());
}

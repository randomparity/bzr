#![expect(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

static SUCCESSFUL_HELPER_BUILDS: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: tempfile::TempDir,
    standard: PathBuf,
    marker: PathBuf,
    helper: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let standard = root.path().join("bzr/config.toml");
        std::fs::create_dir(standard.parent().unwrap()).unwrap();
        let marker = root.path().join("calls");
        let helper = root.path().join(format!(
            "bzr-credential-fixture{}",
            std::env::consts::EXE_SUFFIX
        ));
        write_helper(&helper);
        Self {
            root,
            standard,
            marker,
            helper,
        }
    }

    fn config(&self, path: &Path, program: &Path, mode: &str, url: &str) {
        let argv = serde_json::json!([
            program,
            mode,
            self.marker,
            "two words",
            "--flag",
            "",
            "$literal"
        ]);
        fs::write(path, format!("default_server = 'work'\n[servers.work]\nurl = '{url}'\napi_key_command = {argv}\n")).unwrap();
    }

    fn cli(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bzr"));
        command
            .env_remove("BZR_CONFIG")
            .env("XDG_CONFIG_HOME", self.root.path());
        command
    }

    fn assert_refused(output: &Output, reason: &str) {
        assert_eq!(output.status.code(), Some(3));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(reason), "{stderr}");
        assert!(!stderr.contains("SYNTHETIC_PRIVATE_STDOUT"));
        assert!(!String::from_utf8_lossy(&output.stdout).contains("SYNTHETIC_PRIVATE_STDOUT"));
    }
}

fn write_helper(destination: &Path) {
    static BINARY: OnceLock<(Vec<u8>, fs::Permissions)> = OnceLock::new();

    let (bytes, permissions) = BINARY.get_or_init(|| {
        let build = tempfile::tempdir().unwrap();
        let executable = build.path().join(destination.file_name().unwrap());
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/credential_command_helper.rs");
        let status = Command::new("rustc")
            .args(["--edition=2021", "-D", "warnings"])
            .arg(source)
            .arg("-o")
            .arg(&executable)
            .status()
            .unwrap();
        assert!(status.success(), "compile credential test helper: {status}");
        let bytes = fs::read(&executable).unwrap();
        let permissions = fs::metadata(&executable).unwrap().permissions();
        let cleanup = build.close();
        assert!(
            cleanup.is_ok(),
            "remove credential test helper build directory for {}: {cleanup:?}",
            executable.display()
        );
        SUCCESSFUL_HELPER_BUILDS.fetch_add(1, Ordering::Relaxed);
        (bytes, permissions)
    });

    fs::write(destination, bytes).unwrap();
    fs::set_permissions(destination, permissions.clone()).unwrap();
}

#[test]
fn credential_fixtures_own_independent_executable_copies() {
    let first = Fixture::new();
    let second = Fixture::new();
    assert_eq!(SUCCESSFUL_HELPER_BUILDS.load(Ordering::Relaxed), 1);
    let first_root = first.root.path().to_owned();
    assert_ne!(first.helper, second.helper);
    fs::write(&first.helper, []).unwrap();
    drop(first);
    assert!(!first_root.try_exists().unwrap());

    let output = Command::new(&second.helper)
        .arg("ok")
        .arg(&second.marker)
        .args(["two words", "--flag", "", "$literal"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(fs::read_to_string(&second.marker).unwrap(), "run\n");
}

#[test]
fn credential_command_standard_and_alias_execute_but_copy_is_inert() {
    let fixture = Fixture::new();
    fixture.config(
        &fixture.standard,
        &fixture.helper,
        "fail",
        "http://127.0.0.1:1",
    );
    let alias = fixture.root.path().join("alias.toml");
    fs::hard_link(&fixture.standard, &alias).unwrap();
    let copy = fixture.root.path().join("copy.toml");
    fs::copy(&fixture.standard, &copy).unwrap();
    for redirected in [false, true] {
        let mut cmd = fixture.cli();
        if redirected {
            cmd.env("BZR_CONFIG", &copy);
        } else {
            cmd.arg("--config").arg(&copy);
        }
        Fixture::assert_refused(&cmd.arg("whoami").output().unwrap(), "standard bzr config");
    }
    assert!(fixture
        .cli()
        .arg("--config")
        .arg(&copy)
        .args(["config", "show"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!fixture.marker.exists());
    for path in [&fixture.standard, &alias] {
        let output = fixture
            .cli()
            .arg("--config")
            .arg(path)
            .arg("whoami")
            .output()
            .unwrap();
        Fixture::assert_refused(&output, "17");
    }
    assert_eq!(
        fs::read_to_string(&fixture.marker).unwrap().lines().count(),
        2
    );
}

#[cfg(windows)]
#[test]
fn credential_command_windows_lookup_and_process_exit_are_bounded() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let fixture = Fixture::new();
    let separator_paths = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![fixture.root.path().to_owned()];
    dirs.extend(std::env::split_paths(&separator_paths));
    let path = std::env::join_paths(dirs).unwrap();
    let program = Path::new("bzr-credential-fixture");
    fixture.config(&fixture.standard, program, "fail", "http://127.0.0.1:1");
    let output = fixture
        .cli()
        .env("PATH", &path)
        .arg("whoami")
        .output()
        .unwrap();
    Fixture::assert_refused(&output, "17");
    let output = fixture
        .cli()
        .current_dir(fixture.root.path())
        .env("PATH", ".")
        .arg("whoami")
        .output()
        .unwrap();
    Fixture::assert_refused(&output, "install the helper on PATH");
    assert_eq!(
        fs::read_to_string(&fixture.marker).unwrap().lines().count(),
        1
    );
    fixture.config(
        &fixture.standard,
        Path::new("bzr-credential-fixture.cmd"),
        "fail",
        "http://127.0.0.1:1",
    );
    let output = fixture
        .cli()
        .env("PATH", &path)
        .arg("whoami")
        .output()
        .unwrap();
    Fixture::assert_refused(&output, "native .exe");
    fixture.config(&fixture.standard, program, "hold", "http://127.0.0.1:1");
    let start = Instant::now();
    let mut child = fixture
        .cli()
        .env("PATH", path)
        .arg("whoami")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    while child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(55) {
        std::thread::sleep(Duration::from_millis(80));
    }
    let returned_in_time = child.try_wait().unwrap().is_some();
    if !returned_in_time {
        child.kill().unwrap();
    }
    fs::write(fixture.marker.with_extension("stop"), []).unwrap();
    let output = child.wait_with_output().unwrap();
    let cleanup = Instant::now();
    while let Err(error) = fs::remove_file(&fixture.helper) {
        assert!(
            cleanup.elapsed() < Duration::from_secs(5),
            "release fixture executable: {error}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(returned_in_time, "CLI waited for the descendant");
    Fixture::assert_refused(&output, "timed out");
}

#[tokio::test]
async fn credential_command_legacy_alias_preserves_detection_write_destination() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1, "name": "test@example.test", "real_name": "Fixture"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.3"})),
        )
        .mount(&server)
        .await;
    let root = tempfile::tempdir().unwrap();
    let standard = root.path().join("bzr/config.toml");
    fs::create_dir(standard.parent().unwrap()).unwrap();
    let alias = root.path().join("alias.toml");
    let initial = format!(
        "default_server='work'\n[servers.work]\nurl='{}'\napi_key='synthetic-key-950'\n",
        server.uri()
    );
    fs::write(&standard, &initial).unwrap();
    fs::hard_link(&standard, &alias).unwrap();
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"))
        .env("XDG_CONFIG_HOME", root.path())
        .env_remove("BZR_CONFIG")
        .arg("--config")
        .arg(&alias)
        .arg("whoami")
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read_to_string(standard).unwrap(), initial);
    assert!(fs::read_to_string(alias).unwrap().contains("api_mode"));
}

async fn authenticated_server() -> wiremock::MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .and(header("X-BUGZILLA-API-KEY", "synthetic-key-950"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1, "name": "test@example.test", "real_name": "Fixture"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.3"})),
        )
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn credential_command_authenticates_without_persisting_the_returned_key() {
    let server = authenticated_server().await;
    let fixture = Fixture::new();
    fixture.config(&fixture.standard, &fixture.helper, "ok", &server.uri());
    let alias = fixture.root.path().join("trusted-alias.toml");
    fs::hard_link(&fixture.standard, &alias).unwrap();
    let original = fs::read_to_string(&alias).unwrap();
    let output = tokio::process::Command::from(fixture.cli())
        .arg("--config")
        .arg(&alias)
        .arg("whoami")
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let updated = fs::read_to_string(&fixture.standard).unwrap();
    let saved: toml::Table = toml::from_str(&updated).unwrap();
    let discovery = &saved["servers"]["work"]["discovery"];
    assert_eq!(discovery["url"].as_str(), Some(server.uri().as_str()));
    assert_eq!(discovery["api_mode"].as_str(), Some("rest"));
    assert!(!updated.contains("synthetic-key-950"));
    assert_eq!(fs::read_to_string(alias).unwrap(), original);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("synthetic-key-950"));
    assert_eq!(
        fs::read_to_string(&fixture.marker).unwrap().lines().count(),
        1
    );
}
#[cfg(unix)]
#[tokio::test]
async fn credential_command_connected_writes_preserve_the_standard_symlink() {
    let server = authenticated_server().await;
    for (route, body) in [
        ("/rest/extensions", serde_json::json!({"extensions": {}})),
        (
            "/rest/field/bug",
            serde_json::json!({"fields": [{"name": "cf_example"}]}),
        ),
        ("/rest/bug", serde_json::json!({"bugs": []})),
    ] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
    }
    let fixture = Fixture::new();
    fixture.config(&fixture.standard, &fixture.helper, "ok", &server.uri());
    let original = fs::read_to_string(&fixture.standard).unwrap();
    let config = original.replace("default_server = 'work'", "default_server = 'ordinary'");
    fs::write(
        &fixture.standard,
        format!("{config}\n[servers.ordinary]\nurl='http://127.0.0.2:1'\n"),
    )
    .unwrap();
    let link = fixture.root.path().join("linked.toml");
    std::os::unix::fs::symlink(&fixture.standard, &link).unwrap();
    let url = format!("{}/buglist.cgi?quicksearch=test", server.uri());
    for (args, exit, stored) in [
        (
            vec![
                "--server",
                "work",
                "bug",
                "search",
                "--saved-search",
                "triage",
            ],
            15,
            "server_extensions",
        ),
        (
            vec![
                "--server",
                "work",
                "bug",
                "update",
                "1",
                "--field",
                "cf_absent=value",
            ],
            7,
            "bug_field_names",
        ),
        (
            vec![
                "bug",
                "search",
                "--from-url",
                &url,
                "--save-as",
                "saved-probe",
            ],
            0,
            "saved-probe",
        ),
        (vec!["query", "run", "saved-probe"], 0, "saved-probe"),
        (vec!["--server", "work", "whoami"], 0, "api_mode"),
    ] {
        let output = tokio::process::Command::from(fixture.cli())
            .arg("--config")
            .arg(&link)
            .args(&args)
            .output()
            .await
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(exit),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(link.is_symlink(), "{args:?} replaced the config symlink");
        let saved = fs::read_to_string(&fixture.standard).unwrap();
        let saved: toml::Table = toml::from_str(&saved).unwrap();
        let section = if stored == "saved-probe" {
            &saved["queries"]
        } else {
            let discovery = &saved["servers"]["work"]["discovery"];
            assert_eq!(discovery["url"].as_str(), Some(server.uri().as_str()));
            discovery
        };
        assert!(
            section.get(stored).is_some(),
            "{args:?} did not persist {stored}"
        );
    }
    assert_eq!(
        fs::read_to_string(&fixture.marker).unwrap().lines().count(),
        5
    );
}

#[test]
fn credential_command_inherits_the_callers_stdin_and_stderr() {
    use std::io::Write as _;
    use std::process::Stdio;
    let fixture = Fixture::new();
    fixture.config(
        &fixture.standard,
        &fixture.helper,
        "prompt",
        "http://127.0.0.1:1",
    );
    let mut child = fixture
        .cli()
        .arg("whoami")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"hello fixture\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    Fixture::assert_refused(&output, "17");
    assert!(String::from_utf8_lossy(&output.stderr).contains("prompt read: hello fixture"));
}

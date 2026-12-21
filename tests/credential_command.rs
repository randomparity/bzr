#![expect(clippy::unwrap_used)]

// Exercise the platform guard's private startup-error path in the native Windows test job.
#[cfg(windows)]
#[path = "../src/credentials/command/lifecycle/mod.rs"]
mod lifecycle;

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
        let root = fixture_root();
        let standard = root.path().join("bzr/config.toml");
        std::fs::create_dir(standard.parent().unwrap()).unwrap();
        let marker = root.path().join("calls");
        let helper = root.path().join(helper_name());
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
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path.parent().unwrap(), fs::Permissions::from_mode(0o700)).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    fn cli(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bzr"));
        command
            .env_remove("BZR_SERVER")
            .env_remove("BZR_CONFIG")
            .env_remove("BZR_NO_INPUT")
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
    write_helper_after_open(destination, || {});
}

fn write_helper_after_open(destination: &Path, after_open: impl FnOnce()) {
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

    publish_helper(destination, bytes, after_open);
    fs::set_permissions(destination, permissions.clone()).unwrap();
}

fn fixture_root() -> tempfile::TempDir {
    let builder = &mut tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir().unwrap()
}

const COPY_DIRECTORY_ENV: &str = "BZR_TEST_CREDENTIAL_COPY_DIRECTORY";
const COPY_READY: &str = "BZR_CREDENTIAL_COPY_WRITER_READY";

fn helper_name() -> String {
    format!("bzr-credential-fixture{}", std::env::consts::EXE_SUFFIX)
}

struct CopyWorker(std::process::Child);

impl Drop for CopyWorker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn publish_helper(destination: &Path, bytes: &[u8], after_open: impl FnOnce()) {
    use std::io::{BufRead as _, Write as _};
    use std::process::Stdio;

    assert_eq!(destination.file_name().unwrap(), helper_name().as_str());
    let mut worker = CopyWorker(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "credential_fixture_copy_worker",
                "--quiet",
                "--nocapture",
            ])
            .env(COPY_DIRECTORY_ENV, destination.parent().unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    worker
        .0
        .stdin
        .as_mut()
        .unwrap()
        .write_all(&u64::try_from(bytes.len()).unwrap().to_le_bytes())
        .unwrap();
    let mut output = std::io::BufReader::new(worker.0.stdout.take().unwrap());
    loop {
        let mut line = String::new();
        assert_ne!(
            output.read_line(&mut line).unwrap(),
            0,
            "publish helper {}: copy worker exited before ready; inspect worker error",
            destination.display()
        );
        if line.trim_end() == COPY_READY {
            break;
        }
    }
    after_open();
    worker.0.stdin.take().unwrap().write_all(bytes).unwrap();
    let status = worker.0.wait().unwrap();
    assert!(
        status.success(),
        "publish helper {}: {status}",
        destination.display()
    );
}

fn fixture_copy_error(
    operation: &str,
    destination: &Path,
    error: &std::io::Error,
) -> std::io::Error {
    std::io::Error::new(
        error.kind(),
        format!(
            "{operation} fixture executable {}: {error}; use a fresh private fixture directory",
            destination.display()
        ),
    )
}

#[test]
fn credential_fixture_copy_worker() -> std::io::Result<()> {
    use std::io::{Read as _, Write as _};

    let Some(directory) = std::env::var_os(COPY_DIRECTORY_ENV) else {
        return Ok(());
    };
    let directory = Path::new(&directory);
    let destination = directory.join(helper_name());
    let context =
        |operation, error: std::io::Error| fixture_copy_error(operation, &destination, &error);
    let metadata = fs::symlink_metadata(directory).map_err(|e| context("inspect directory", e))?;
    if !metadata.is_dir() {
        return Err(context(
            "inspect directory for",
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "fixture copy directory must be a directory",
            ),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(context(
                "inspect directory for",
                std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "fixture directory must be private",
                ),
            ));
        }
    }
    let mut input = std::io::stdin().lock();
    let mut length = [0; 8];
    input
        .read_exact(&mut length)
        .map_err(|e| context("read payload length for", e))?;
    let length = u64::from_le_bytes(length);
    let mut writer = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)
        .map_err(|e| context("create", e))?;
    {
        let mut output = std::io::stdout().lock();
        writeln!(output, "\n{COPY_READY}").map_err(|e| context("signal ready for", e))?;
        output
            .flush()
            .map_err(|e| context("flush readiness for", e))?;
    }
    let copied =
        std::io::copy(&mut input.take(length), &mut writer).map_err(|e| context("copy", e))?;
    if copied != length {
        return Err(context(
            "copy",
            std::io::Error::from(std::io::ErrorKind::UnexpectedEof),
        ));
    }
    Ok(())
}

#[test]
fn credential_fixture_copy_worker_refuses_existing_destination() {
    use std::io::{Read as _, Write as _};
    use std::process::Stdio;

    let root = fixture_root();
    let directory = root.path().join("O'Brien");
    fs::create_dir(&directory).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let destination = directory.join(helper_name());
    fs::write(&destination, b"sentinel").unwrap();
    let mut worker = CopyWorker(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "credential_fixture_copy_worker",
                "--quiet",
                "--nocapture",
            ])
            .env(COPY_DIRECTORY_ENV, &directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    worker
        .0
        .stdin
        .take()
        .unwrap()
        .write_all(&0_u64.to_le_bytes())
        .unwrap();
    assert!(!worker.0.wait().unwrap().success());
    let mut diagnostic = String::new();
    worker
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut diagnostic)
        .unwrap();
    worker
        .0
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut diagnostic)
        .unwrap();
    assert!(
        diagnostic.contains("create fixture executable"),
        "{diagnostic}"
    );
    let path_literal = format!("{:?}", destination.display().to_string());
    let path_literal = path_literal
        .strip_prefix('"')
        .unwrap()
        .strip_suffix('"')
        .unwrap();
    assert!(diagnostic.contains(path_literal), "{diagnostic}");
    assert_eq!(fs::read(&destination).unwrap(), b"sentinel");
}

#[cfg(target_os = "linux")]
struct HeldFork {
    pid: libc::pid_t,
    release: Option<std::os::unix::net::UnixStream>,
}

#[cfg(target_os = "linux")]
impl HeldFork {
    fn new(timeout_ms: i32) -> Self {
        use std::os::fd::AsRawFd as _;
        let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
        let reader_fd = reader.as_raw_fd();
        let writer_fd = writer.as_raw_fd();
        // SAFETY: the child uses only close, poll and _exit; it runs no Rust cleanup.
        let pid = unsafe { libc::fork() };
        assert!(
            pid >= 0,
            "fork held sibling: {}",
            std::io::Error::last_os_error()
        );
        if pid == 0 {
            // SAFETY: these descriptors are live across fork; poll is bounded and writable.
            unsafe {
                libc::close(writer_fd);
                let mut descriptor = libc::pollfd {
                    fd: reader_fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let ready = libc::poll(&raw mut descriptor, 1, timeout_ms);
                let released = ready > 0 && descriptor.revents & libc::POLLHUP != 0;
                libc::_exit(i32::from(!released));
            }
        }
        drop(reader);
        Self {
            pid,
            release: Some(writer),
        }
    }

    fn reap(&mut self) -> std::io::Result<i32> {
        loop {
            let mut status = 0;
            // SAFETY: pid is our unreaped child; status is writable.
            if unsafe { libc::waitpid(self.pid, &raw mut status, 0) } == self.pid {
                self.pid = 0;
                return Ok(status);
            }
            let error = std::io::Error::last_os_error();
            if error.kind() != std::io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    fn release(mut self) -> i32 {
        drop(self.release.take());
        self.reap().unwrap()
    }
}

#[cfg(target_os = "linux")]
impl Drop for HeldFork {
    fn drop(&mut self) {
        drop(self.release.take());
        if self.pid != 0 {
            let _ = self.reap();
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn credential_fixture_held_fork_timeout_is_failure() {
    let mut sibling = HeldFork::new(0);
    assert_ne!(sibling.reap().unwrap(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn credential_fixture_publication_survives_overlapping_fork() {
    let root = fixture_root();
    let helper = root.path().join(helper_name());
    let marker = root.path().join("calls");
    let mut sibling = None;
    write_helper_after_open(&helper, || sibling = Some(HeldFork::new(30_000)));
    let output = Command::new(&helper)
        .arg("ok")
        .arg(&marker)
        .args(["two words", "--flag", "", "$literal"])
        .output();
    assert_eq!(
        sibling.take().unwrap().release(),
        0,
        "held fork did not observe EOF release"
    );
    let output = output.unwrap();
    assert!(output.status.success());
    assert_eq!(fs::read_to_string(&marker).unwrap(), "run\n");
    assert_eq!(SUCCESSFUL_HELPER_BUILDS.load(Ordering::Relaxed), 1);
    let root_path = root.path().to_owned();
    root.close().unwrap();
    assert!(!root_path.try_exists().unwrap());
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
}

#[cfg(windows)]
#[test]
fn credential_command_windows_job_terminates_descendant_after_direct_exit() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let fixture = Fixture::new();
    fixture.config(
        &fixture.standard,
        &fixture.helper,
        "hold",
        "http://127.0.0.1:1",
    );
    let start = Instant::now();
    let mut child = fixture
        .cli()
        .arg("whoami")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid_file = fixture.marker.with_extension("pid");
    while !pid_file.exists() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let descendant = windows_fixture_process(&pid_file);
    while child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(55) {
        std::thread::sleep(Duration::from_millis(80));
    }
    let returned_in_time = child.try_wait().unwrap().is_some();
    let descendant_dead = windows_process_exited(&descendant, 1000);
    if !returned_in_time {
        child.kill().unwrap();
    }
    fs::write(fixture.marker.with_extension("stop"), []).unwrap();
    drop(descendant);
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
    assert!(descendant_dead, "Windows job descendant survived timeout");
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
        .env_remove("BZR_SERVER")
        .env_remove("BZR_CONFIG")
        .env_remove("BZR_NO_INPUT")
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

#[cfg(unix)]
#[test]
fn credential_command_launches_when_a_standard_stream_is_a_socket() {
    use std::io::Read as _;
    use std::process::Stdio;
    let fixture = Fixture::new();
    fixture.config(
        &fixture.standard,
        &fixture.helper,
        "fail",
        "http://127.0.0.1:1",
    );
    let mut launches = 0;
    for stream in ["stdin", "stdout", "stderr"] {
        for (family, (mut peer, socket)) in ["unix", "tcp"].into_iter().zip(socket_pairs()) {
            let socket = Stdio::from(socket);
            let mut command = fixture.cli();
            command
                .arg("whoami")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            match stream {
                "stdin" => command.stdin(socket),
                "stdout" => command.stdout(socket),
                _ => command.stderr(socket),
            };
            let child = command.spawn().unwrap();
            // Close the parent's copy so the peer reads EOF once bzr and its helper exit.
            drop(command);
            let mut output = child.wait_with_output().unwrap();
            match stream {
                "stdout" => peer.read_to_end(&mut output.stdout).unwrap(),
                "stderr" => peer.read_to_end(&mut output.stderr).unwrap(),
                _ => 0,
            };
            Fixture::assert_refused(&output, "17");
            launches += 1;
            assert_eq!(
                fs::read_to_string(&fixture.marker).unwrap().lines().count(),
                launches,
                "helper did not launch with a {family} socket {stream}"
            );
        }
    }
}

/// Darwin reports a different `tcgetpgrp` errno for each socket family.
#[cfg(unix)]
fn socket_pairs() -> [(Box<dyn std::io::Read>, std::os::fd::OwnedFd); 2] {
    use std::net::{TcpListener, TcpStream};
    use std::os::unix::net::UnixStream;
    let (unix_peer, unix_end) = UnixStream::pair().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp_end = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (tcp_peer, _) = listener.accept().unwrap();
    [
        (Box::new(unix_peer), unix_end.into()),
        (Box::new(tcp_peer), tcp_end.into()),
    ]
}

#[cfg(windows)]
fn windows_fixture_process(pid_file: &Path) -> std::os::windows::io::OwnedHandle {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
    let pid = fs::read_to_string(pid_file)
        .unwrap()
        .parse::<u32>()
        .unwrap();
    // SAFETY: query only the live fixture's process, retain the handle until observation ends.
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    assert!(
        !process.is_null(),
        "open live fixture: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: OpenProcess returned a new valid handle, closed once by OwnedHandle.
    unsafe { OwnedHandle::from_raw_handle(process) }
}

#[cfg(windows)]
fn windows_process_exited(process: &std::os::windows::io::OwnedHandle, timeout_ms: u32) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    // SAFETY: the borrowed, owned process handle stays open throughout this wait.
    let result = unsafe { WaitForSingleObject(process.as_raw_handle(), timeout_ms) };
    assert!(
        result == WAIT_OBJECT_0 || result == WAIT_TIMEOUT,
        "wait for fixture process: {}",
        std::io::Error::last_os_error()
    );
    result == WAIT_OBJECT_0
}

#[cfg(windows)]
#[tokio::test]
async fn credential_command_windows_future_cancellation() {
    const MARKER_ENV: &str = "BZR_TEST_CANCEL_HELPER_MARKER";
    // A separate test process isolates the standard configuration from other tests.
    if let Some(marker) = std::env::var_os(MARKER_ENV) {
        cancel_lookup(Path::new(&marker)).await;
        return;
    }
    let mut fixture = Fixture::new();
    for state in ["parent-running", "parent-exited"] {
        fixture.marker = fixture.root.path().join(state);
        fixture.config(
            &fixture.standard,
            &fixture.helper,
            "cancel",
            "http://127.0.0.1:1",
        );
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "credential_command_windows_future_cancellation",
                "--nocapture",
            ])
            .env_remove("BZR_SERVER")
            .env_remove("BZR_CONFIG")
            .env_remove("BZR_NO_INPUT")
            .env("XDG_CONFIG_HOME", fixture.root.path())
            .env(MARKER_ENV, &fixture.marker)
            .output()
            .unwrap();
        fs::write(fixture.marker.with_extension("release"), []).unwrap();
        fs::write(fixture.marker.with_extension("stop"), []).unwrap();
        assert!(
            output.status.success(),
            "{state}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(windows)]
async fn cancel_lookup(marker: &Path) {
    use bzr::{cli::Cli, test_helpers::CapturedIo, types::OutputFormat};
    use clap::Parser as _;
    use std::time::Duration;

    let cli = Cli::try_parse_from(["bzr", "whoami"]).unwrap();
    let mut captured = CapturedIo::new();
    let mut writers = captured.writers();
    let mut lookup = Box::pin(bzr::test_helpers::dispatch(
        &cli,
        OutputFormat::Json,
        &mut writers,
    ));
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while !marker.with_extension("heartbeat").exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "fixture failed to start"
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(10), &mut lookup)
                .await
                .is_err(),
            "lookup returned before cancellation"
        );
    }
    let parent = windows_fixture_process(&marker.with_extension("parent"));
    let descendant = windows_fixture_process(&marker.with_extension("pid"));
    if marker.ends_with("parent-exited") {
        fs::write(marker.with_extension("release"), []).unwrap();
        assert!(
            windows_process_exited(&parent, 2000),
            "direct helper is still running"
        );
        assert!(tokio::time::timeout(Duration::from_millis(30), &mut lookup)
            .await
            .is_err());
    }
    drop(lookup);
    assert!(windows_process_exited(&parent, 2000));
    assert!(windows_process_exited(&descendant, 2000));
}

#[tokio::test]
async fn credential_command_success_releases_background_service() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let server = authenticated_server().await;
    let fixture = Fixture::new();
    fixture.config(&fixture.standard, &fixture.helper, "service", &server.uri());
    let stderr = fixture.root.path().join("stderr");
    let stop = fixture.marker.with_extension("stop");
    // File capture makes CLI exit observable even if a service inherits other handles.
    let status = tokio::process::Command::from(fixture.cli())
        .arg("whoami")
        .stdout(Stdio::null())
        .stderr(fs::File::create(&stderr).unwrap())
        .status()
        .await
        .unwrap();
    if !status.success() {
        fs::write(&stop, []).unwrap();
    }
    assert!(
        status.success(),
        "whoami: {}",
        fs::read_to_string(stderr).unwrap()
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    let heartbeat = fixture.marker.with_extension("heartbeat");
    while !heartbeat.exists() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let before = fs::read(&heartbeat).unwrap();
    let mut after = before.clone();
    while (after.is_empty() || after == before) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
        after = fs::read(&heartbeat).unwrap();
    }
    fs::write(stop, []).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !fixture.marker.with_extension("done").exists() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        fixture.marker.with_extension("done").exists(),
        "service did not stop"
    );
    assert_ne!(before, after, "successful lookup killed its service");
}

/// A real pseudo-terminal session: this test drives the terminal, a re-executed copy acts
/// as the job-control shell, and the `bzr` binary is the job whose helper prompts.
#[cfg(unix)]
mod job_control {
    use super::{authenticated_server, Fixture};
    use std::io::{Read, Write};
    use std::os::fd::{AsFd, BorrowedFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    use rustix::process::{self, Pid, Signal};
    use rustix::termios::{tcgetattr, tcgetpgrp, tcsetpgrp, SpecialCodeIndex};

    const ROLE: &str = "BZR_TEST_JOB_CONTROL_ROLE";
    const LONG_SUSPENSION: Duration = Duration::from_secs(31);
    const PROMPT: &str = "printf 'fixture ready\\n' >&2; IFS= read -r key; printf '%s\\n' \"$key\"";

    #[tokio::test]
    async fn credential_command_suspension_follows_the_invoking_job() {
        if std::env::var_os(ROLE).is_some() {
            return shell();
        }
        let name = std::thread::current().name().unwrap().to_owned();
        let server = authenticated_server().await;
        let fixture = Fixture::new();
        let argv = serde_json::json!(["/bin/sh", "-c", PROMPT]);
        let url = server.uri();
        std::fs::write(
            &fixture.standard,
            format!("default_server = 'work'\n[servers.work]\nurl = '{url}'\napi_key_command = {argv}\n"),
        )
        .unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            let directory = fixture.standard.parent().unwrap();
            std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::set_permissions(&fixture.standard, std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
        let mut shell = Command::new(std::env::current_exe().unwrap());
        shell
            .args(["--exact", &name])
            .env(ROLE, "shell")
            .env_remove("BZR_SERVER")
            .env_remove("BZR_CONFIG")
            .env_remove("BZR_NO_INPUT")
            .env("XDG_CONFIG_HOME", fixture.root.path());
        let transcript = drive_terminal(shell).await;
        assert!(transcript.contains("job control complete"), "{transcript}");
    }

    /// Kills the job's process group if the shell role fails before the job exits.
    struct JobGroup(Option<Pid>);

    impl Drop for JobGroup {
        fn drop(&mut self) {
            if let Some(group) = self.0 {
                let _ = process::kill_process_group(group, Signal::KILL);
            }
        }
    }

    /// Acts as a job-control shell: Ctrl-Z, `bg`, then `fg` and a normal exit.
    fn shell() {
        let terminal = std::io::stdin();
        block_sigttou();
        let mut command = Command::new(env!("CARGO_BIN_EXE_bzr"));
        command.arg("whoami");
        // SAFETY: setpgid, tcsetpgrp and sigprocmask are async-signal-safe. SIGTTOU stays
        // blocked from the parent's mask until the new group owns the terminal; bzr then
        // starts with the default mask, as a shell would leave it.
        unsafe {
            command.pre_exec(|| {
                process::setpgid(None, None)?;
                tcsetpgrp(BorrowedFd::borrow_raw(0), process::getpid())?;
                let mut set = std::mem::zeroed();
                libc::sigemptyset(&raw mut set);
                libc::sigaddset(&raw mut set, libc::SIGTTOU);
                if libc::sigprocmask(libc::SIG_UNBLOCK, &raw const set, std::ptr::null_mut()) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut job = command.spawn().unwrap();
        let group = Pid::from_child(&job);
        let mut guard = JobGroup(Some(group));
        tcsetpgrp(terminal.as_fd(), group).unwrap();
        assert_eq!(wait_stopped(group), libc::SIGTSTP);
        assert_eq!(tcgetpgrp(terminal.as_fd()).unwrap(), group);
        tcsetpgrp(terminal.as_fd(), process::getpgrp()).unwrap();
        announce("shell owns the terminal");
        // Stay stopped past the real 30-second helper deadline before trying bg and fg.
        std::thread::sleep(LONG_SUSPENSION);
        process::kill_process_group(group, Signal::CONT).unwrap();
        assert_eq!(wait_stopped(group), libc::SIGTTIN);
        tcsetpgrp(terminal.as_fd(), group).unwrap();
        process::kill_process_group(group, Signal::CONT).unwrap();
        announce("job resumed");
        assert!(job.wait().unwrap().success());
        // The reaped job's group id may be reused, so stop guarding it.
        guard.0 = None;
        assert_eq!(tcgetpgrp(terminal.as_fd()).unwrap(), group);
        tcsetpgrp(terminal.as_fd(), process::getpgrp()).unwrap();
        announce("job control complete");
    }

    /// Writes straight to the terminal, bypassing the test harness's output capture.
    fn announce(message: &str) {
        let mut terminal = std::io::stdout();
        writeln!(terminal, "{message}").unwrap();
        terminal.flush().unwrap();
    }

    fn block_sigttou() {
        // SAFETY: the set is initialized before use and only this thread's mask changes.
        unsafe {
            let mut set = std::mem::zeroed();
            assert_eq!(libc::sigemptyset(&raw mut set), 0);
            assert_eq!(libc::sigaddset(&raw mut set, libc::SIGTTOU), 0);
            let blocked =
                libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, std::ptr::null_mut());
            assert_eq!(blocked, 0);
        }
    }

    /// Returns the signal that stopped the job.
    fn wait_stopped(group: Pid) -> libc::c_int {
        let mut status = 0;
        let pid = group.as_raw_nonzero().get();
        // SAFETY: the job is this process's unreaped child and status is writable.
        assert_eq!(
            unsafe { libc::waitpid(pid, &raw mut status, libc::WUNTRACED) },
            pid
        );
        assert!(libc::WIFSTOPPED(status), "job did not stop: {status:#x}");
        libc::WSTOPSIG(status)
    }

    /// Kills the session leader, which hangs up the terminal for every remaining job.
    struct Session(Child);

    impl Drop for Session {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn open_terminal() -> (std::fs::File, OwnedFd) {
        let (mut controller, mut device) = (0, 0);
        // SAFETY: both outputs are writable; null name, attributes and size are permitted.
        let opened = unsafe {
            libc::openpty(
                &raw mut controller,
                &raw mut device,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(opened, 0, "openpty: {}", std::io::Error::last_os_error());
        // SAFETY: openpty returned two new descriptors owned by nothing else.
        unsafe {
            (
                std::fs::File::from_raw_fd(controller),
                OwnedFd::from_raw_fd(device),
            )
        }
    }

    /// Runs `shell` as a session leader on a new terminal, types Ctrl-Z at the helper prompt
    /// and the key after resumption, and returns the transcript once the shell succeeds.
    async fn drive_terminal(mut shell: Command) -> String {
        let (mut controller, device) = open_terminal();
        let suspend = tcgetattr(&controller).unwrap().special_codes[SpecialCodeIndex::VSUSP];
        shell
            .stdin(device.try_clone().unwrap())
            .stdout(device.try_clone().unwrap())
            .stderr(device.try_clone().unwrap());
        // SAFETY: setsid and TIOCSCTTY are async-signal-safe and touch only the child.
        unsafe {
            shell.pre_exec(|| {
                process::setsid()?;
                process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
                Ok(())
            });
        }
        let mut session = Session(shell.spawn().unwrap());
        drop(device);
        rustix::fs::fcntl_setfl(&controller, rustix::fs::OFlags::NONBLOCK).unwrap();
        let mut transcript = String::new();
        let (mut suspended, mut answered) = (false, false);
        let deadline = Instant::now() + LONG_SUSPENSION + Duration::from_secs(20);
        let status = loop {
            let mut buffer = [0; 1024];
            match controller.read(&mut buffer) {
                Ok(count) => transcript.push_str(&String::from_utf8_lossy(&buffer[..count])),
                // Linux reports EIO once every device descriptor has closed.
                Err(error) => assert!(
                    error.kind() == std::io::ErrorKind::WouldBlock
                        || error.raw_os_error() == Some(libc::EIO),
                    "read terminal: {error}"
                ),
            }
            if !suspended && transcript.contains("fixture ready") {
                controller.write_all(&[suspend]).unwrap();
                suspended = true;
            }
            if !answered && transcript.contains("job resumed") {
                controller.write_all(b"synthetic-key-950\n").unwrap();
                answered = true;
            }
            if let Some(status) = session.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "session timed out:\n{transcript}"
            );
            // Yield so the mock server on this runtime can answer the job.
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        assert!(status.success(), "{transcript}");
        transcript
    }
}

#[tokio::test]
async fn environment_server_unbound_query_preserves_trusted_helper_selection() {
    use std::io::Write;
    let server = authenticated_server().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(header("X-BUGZILLA-API-KEY", "synthetic-key-950"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&server)
        .await;
    let fixture = Fixture::new();
    fixture.config(&fixture.standard, &fixture.helper, "ok", &server.uri());
    let config = fs::read_to_string(&fixture.standard).unwrap();
    fs::write(
        &fixture.standard,
        config.replace("default_server = 'work'\n", ""),
    )
    .unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&fixture.standard)
        .unwrap()
        .write_all(b"[queries.unbound]\nproduct=['A']\n")
        .unwrap();
    let output = tokio::process::Command::from(fixture.cli())
        .env("BZR_SERVER", "work")
        .args(["--api", "rest", "query", "run", "unbound", "--json"])
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(&fixture.marker).unwrap().lines().count(),
        1
    );
    let saved: toml::Table =
        toml::from_str(&fs::read_to_string(&fixture.standard).unwrap()).unwrap();
    assert!(saved["queries"]["unbound"].get("server").is_none());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("synthetic-key-950"));
}

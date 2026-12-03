#![expect(clippy::unwrap_used)]

use std::cell::Cell;
use std::fs;
use std::io::Read as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use super::{atomic_write, reap_stale_temps, write_unique_temp};

fn temp_siblings(path: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|entry| {
            let name = entry.file_name().unwrap().to_string_lossy();
            name.starts_with("config.toml.") && name.ends_with(".tmp")
        })
        .collect()
}

#[test]
fn temporary_names_are_unique_and_content_is_complete() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let first = write_unique_temp(&path, "first complete content").unwrap();
    let second = write_unique_temp(&path, "second complete content").unwrap();
    assert_ne!(first.as_os_str(), second.as_os_str());
    assert_eq!(first.parent(), Some(dir.path()));
    assert_eq!(fs::read(&first).unwrap(), b"first complete content");
    assert_eq!(fs::read(&second).unwrap(), b"second complete content");
    assert_eq!(temp_siblings(&path).len(), 2);
}

#[cfg(unix)]
#[test]
fn temporary_file_is_private_before_replacement() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let temporary = write_unique_temp(&path, "private content").unwrap();
    let mode = fs::metadata(&temporary).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(!path.exists());
}

#[test]
fn failed_replacement_preserves_target_and_cleans_temporary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("sentinel"), "keep").unwrap();
    let error = atomic_write(&path, "new content").unwrap_err();
    assert!(error.to_string().contains("rename config temp file"));
    assert!(error.to_string().contains(&path.display().to_string()));
    assert_eq!(fs::read(path.join("sentinel")).unwrap(), b"keep");
    assert!(temp_siblings(&path).is_empty());
}

#[test]
fn atomic_write_creates_then_replaces_complete_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    atomic_write(&path, "old complete content").unwrap();
    atomic_write(&path, "new").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert!(temp_siblings(&path).is_empty());
}

#[cfg(unix)]
#[test]
fn replacement_preserves_an_open_old_descriptor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    atomic_write(&path, "old complete content").unwrap();
    let mut old = fs::File::open(&path).unwrap();
    atomic_write(&path, "new complete content").unwrap();
    let mut content = String::new();
    old.read_to_string(&mut content).unwrap();
    assert_eq!(content, "old complete content");
    assert_eq!(fs::read(&path).unwrap(), b"new complete content");
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn process_death_preserves_old_config_and_reaps_orphan() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    atomic_write(&path, "old complete content").unwrap();
    let mut child = ChildGuard(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "config::store::tests::killed_writer_fixture"])
            .env_clear()
            .env("BZR_TEST_CONFIG_DEATH_DIRECTORY", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    while !dir.path().join("ready").exists() {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "child exited before readiness"
        );
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "child readiness timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    child.0.kill().unwrap();
    assert!(!child.0.wait().unwrap().success());
    assert_eq!(fs::read(&path).unwrap(), b"old complete content");
    let orphans = temp_siblings(&path);
    assert_eq!(orphans.len(), 1);
    assert_eq!(fs::read(&orphans[0]).unwrap(), b"new complete content");
    reap_stale_temps(&path);
    assert!(
        orphans[0].exists(),
        "fresh orphan must survive the age gate"
    );
    fs::File::options()
        .write(true)
        .open(&orphans[0])
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(7200))
        .unwrap();
    reap_stale_temps(&path);
    assert!(temp_siblings(&path).is_empty());
    atomic_write(&path, "recovered content").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"recovered content");
}

#[test]
fn killed_writer_fixture() {
    let Some(dir) = std::env::var_os("BZR_TEST_CONFIG_DEATH_DIRECTORY") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let temporary = write_unique_temp(&dir.join("config.toml"), "new complete content").unwrap();
    fs::write(dir.join("ready"), b"ready").unwrap();
    std::io::stdin().read_exact(&mut [0]).unwrap();
    // Parent kills the process while this owner is live, bypassing its destructor.
    drop(temporary);
}

#[cfg(windows)]
#[test]
fn windows_long_unprefixed_path_supports_creation_and_replacement() {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().to_string_lossy();
    let root_path = root_path.strip_prefix(r"\\?\").unwrap_or(&root_path);
    let mut dir = std::path::PathBuf::from(root_path);
    for _ in 0..6 {
        dir.push("long-config-component-012345678901234567890123456789");
    }
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    assert!(!path.to_string_lossy().starts_with(r"\\?\"));
    assert!(path.as_os_str().len() > 260);
    let control = dir.join("control");
    fs::write(&control, "control").unwrap();
    fs::rename(&control, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"control");
    fs::remove_file(&path).unwrap();
    atomic_write(&path, "initial").unwrap();
    atomic_write(&path, "replacement").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"replacement");
    assert!(temp_siblings(&path).is_empty());
}

#[test]
fn temp_creation_failure_names_attempted_sibling_and_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("config.toml");
    let error = write_unique_temp(&path, "content").unwrap_err();
    let message = error.to_string();
    assert_eq!(error.exit_code(), 6);
    assert!(message.contains("create config temp file"));
    assert!(message.contains("config.toml."));
    assert!(message.contains(&format!("for '{}'", path.display())));
    assert!(!path.exists());
}

#[test]
fn exhausted_temp_creation_keeps_config_error_classification() {
    let path = Path::new("config.toml");
    let error = super::temp_creation_error(
        path,
        std::io::Error::new(std::io::ErrorKind::AlreadyExists, "collisions"),
    );
    assert_eq!(error.exit_code(), 3);
    assert_eq!(error.error_type(), "config");
    assert!(error.to_string().contains("after repeated attempts"));
}

#[test]
fn write_and_sync_failures_preserve_old_config_and_clean_temporary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    atomic_write(&path, "old complete content").unwrap();
    for (failure, operation) in [
        (TempIoFailure::Write, "write config temp file"),
        (TempIoFailure::Sync, "fsync config temp file"),
    ] {
        FAIL_TEMP_IO.with(|fault| fault.set(Some(failure)));
        let result = atomic_write(&path, "new content");
        FAIL_TEMP_IO.with(|fault| fault.set(None));
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), 6);
        assert!(error.to_string().contains(operation));
        assert_eq!(fs::read(&path).unwrap(), b"old complete content");
        assert!(temp_siblings(&path).is_empty());
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TempIoFailure {
    Write,
    Sync,
}

thread_local! {
    static FAIL_TEMP_IO: Cell<Option<TempIoFailure>> = const { Cell::new(None) };
}

pub(super) fn fail_temp_io(operation: TempIoFailure) -> std::io::Result<()> {
    if FAIL_TEMP_IO.with(Cell::get) == Some(operation) {
        return Err(std::io::Error::other(
            "injected config temp I/O failure (test)",
        ));
    }
    Ok(())
}

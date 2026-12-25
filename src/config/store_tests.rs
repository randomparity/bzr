#![expect(clippy::unwrap_used)]
#![cfg_attr(unix, expect(clippy::panic))]

use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Read as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use super::{atomic_write, describe_parse_error, reap_stale_temps, write_unique_temp, Config};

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
    let first_path: &Path = first.as_ref();
    let second_path: &Path = second.as_ref();
    assert_ne!(first_path, second_path);
    assert_eq!(first_path.parent(), Some(dir.path()));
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
    assert_eq!(error.exit_code(), 6);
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
            .args(["--ignored", "--exact", DEATH_WORKER])
            .env_clear()
            .env("BZR_TEST_CONFIG_FIXTURE_ROOT", dir.path())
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
#[ignore = "subprocess worker"]
fn killed_writer_fixture() {
    if !exact_worker(DEATH_WORKER) {
        return;
    }
    let Some(dir) = std::env::var_os("BZR_TEST_CONFIG_FIXTURE_ROOT") else {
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
fn unprefixed_windows_fixture_root(path: &Path) -> Option<std::path::PathBuf> {
    use std::path::{Component, Prefix};

    if !path.is_absolute() {
        return None;
    }
    let mut components = path.components();
    let Component::Prefix(prefix) = components.next()? else {
        return None;
    };
    match prefix.kind() {
        Prefix::VerbatimDisk(drive) => Some(
            std::path::PathBuf::from(format!("{}:", char::from(drive))).join(components.as_path()),
        ),
        Prefix::Disk(_) | Prefix::UNC(_, _) => Some(path.to_path_buf()),
        Prefix::Verbatim(_) | Prefix::VerbatimUNC(_, _) | Prefix::DeviceNS(_) => None,
    }
}

#[cfg(windows)]
#[test]
fn windows_long_unprefixed_path_supports_creation_and_replacement() {
    assert_eq!(
        unprefixed_windows_fixture_root(Path::new(r"\\?\C:\Temp\fixture")),
        Some(std::path::PathBuf::from(r"C:\Temp\fixture"))
    );
    for unsupported in [
        r"\\?\Volume{00000000-0000-0000-0000-000000000000}\Temp\fixture",
        r"\\?\UNC\server\share\fixture",
        r"\\.\fixture",
        r"relative\fixture",
    ] {
        assert!(
            unprefixed_windows_fixture_root(Path::new(unsupported)).is_none(),
            "unsupported fixture root must be rejected before filesystem writes: {unsupported}"
        );
    }
    let root = tempfile::tempdir().unwrap();
    let dir = unprefixed_windows_fixture_root(root.path());
    assert!(
        dir.is_some(),
        "cannot unprefix fixture root '{}'; set both TMP and TEMP to a drive-letter directory",
        root.path().display()
    );
    let mut dir = dir.unwrap();
    let root_identity = fs::canonicalize(root.path()).unwrap();
    let converted_identity = fs::canonicalize(&dir);
    assert!(
        converted_identity
            .as_ref()
            .is_ok_and(|identity| identity == &root_identity),
        "fixture root '{}' differs from '{}': {converted_identity:?}; \
         set both TMP and TEMP to the same writable drive-letter directory",
        root.path().display(),
        dir.display()
    );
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
fn write_and_sync_failures_preserve_old_config_and_clean_temporary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    atomic_write(&path, "old complete content").unwrap();
    for (failure, operation) in [
        (TempIoFailure::Write, "write config temp file"),
        (TempIoFailure::Sync, "fsync config temp file"),
        (TempIoFailure::Replace, "rename config temp file"),
    ] {
        let io = TestPersistence::failing(failure);
        let result = super::atomic_write_with_io(&path, "new content", &io);
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), 6);
        assert!(error.to_string().contains(operation));
        assert_eq!(fs::read(&path).unwrap(), b"old complete content");
        assert!(temp_siblings(&path).is_empty());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TempIoFailure {
    Write,
    Sync,
    Replace,
    #[cfg(unix)]
    ParentSync,
    LockBusy,
    LockError,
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

const DEATH_WORKER: &str = "config::store::tests::killed_writer_fixture";
#[cfg(unix)]
const RELATIVE_WORKER: &str = "config::store::tests::relative_worker_fixture";
const BASENAME_WORKER: &str = "config::store::tests::basename_worker_fixture";
const COLLISION_WORKER: &str = "config::store::tests::collision_worker_fixture";

fn exact_worker(name: &str) -> bool {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    arguments == ["--ignored", "--exact", name]
        && std::env::var_os("BZR_TEST_CONFIG_FIXTURE_ROOT").is_some()
}

fn run_worker(root: &Path, name: &str, input: &str, selection: &str) {
    let listing = Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .env_clear()
        .output()
        .unwrap();
    assert!(listing.status.success());
    let descriptor = format!("{name}: test");
    assert!(String::from_utf8(listing.stdout)
        .unwrap()
        .lines()
        .any(|line| line == descriptor));
    let stderr_path = root.join("worker-stderr");
    let stdout_path = root.join("worker-stdout");
    let stderr = fs::File::create(&stderr_path).unwrap();
    let stdout = fs::File::create(&stdout_path).unwrap();
    let mut child = ChildGuard(
        Command::new(std::env::current_exe().unwrap())
            .args([selection, "--exact", name])
            .current_dir(root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("BZR_TEST_CONFIG_WORKER_INPUT", input)
            .env("BZR_TEST_CONFIG_FIXTURE_ROOT", root)
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(stderr)
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "worker timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(
        status.success(),
        "{name} failed: {}\n{}",
        fs::read_to_string(stdout_path).unwrap(),
        fs::read_to_string(stderr_path).unwrap()
    );
}

#[cfg(unix)]
fn filesystem_limit(name: &str, directory: &Path) -> usize {
    let output = Command::new("getconf")
        .args([name, "."])
        .current_dir(directory)
        .output()
        .unwrap();
    assert!(output.status.success(), "getconf {name} failed");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn relative_path_limit_preserves_a_usable_relative_operand() {
    let root = tempfile::Builder::new()
        .prefix("bzr-path-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")
        .tempdir()
        .unwrap();
    fs::create_dir(root.path().join("s")).unwrap();
    fs::write(root.path().join("config.toml"), b"old").unwrap();
    let limit = filesystem_limit("PATH_MAX", root.path());
    let relative = format!("{}config.toml", "s/../".repeat((limit - 64) / 5));
    run_worker(root.path(), RELATIVE_WORKER, &relative, "--ignored");
    assert_eq!(
        fs::read(root.path().join("config.toml")).unwrap(),
        b"relative replacement"
    );
}

#[cfg(unix)]
#[test]
#[ignore = "subprocess worker"]
fn relative_worker_fixture() {
    if !exact_worker(RELATIVE_WORKER) {
        return;
    }
    let relative = std::env::var("BZR_TEST_CONFIG_WORKER_INPUT").unwrap();
    let limit = filesystem_limit("PATH_MAX", Path::new("."));
    let original = format!("{relative}.{}.0.tmp", std::process::id());
    assert!(original.len() < limit);
    let absolute = std::env::current_dir().unwrap().join(&relative);
    assert!(absolute.as_os_str().len() + 12 > limit);
    if let Err(error) = atomic_write(Path::new(&relative), "relative replacement") {
        let message = error.to_string();
        assert_eq!(error.exit_code(), 6);
        assert!(message.contains("create config temp file"));
        assert!(message.contains("File name too long"));
        assert_eq!(fs::read("config.toml").unwrap(), b"old");
        panic!("expected PATH_MAX create failure reproduced with old bytes intact");
    }
}

#[test]
fn basename_limit_preserves_the_original_first_sibling() {
    let root = tempfile::tempdir().unwrap();
    run_worker(root.path(), BASENAME_WORKER, "", "--ignored");
    let basename = fs::read_to_string(root.path().join("basename-result")).unwrap();
    assert_eq!(
        fs::read(root.path().join(basename)).unwrap(),
        b"basename replacement"
    );
}

#[test]
#[ignore = "subprocess worker"]
fn basename_worker_fixture() {
    if !exact_worker(BASENAME_WORKER) {
        return;
    }
    #[cfg(unix)]
    let limit = filesystem_limit("NAME_MAX", Path::new("."));
    #[cfg(windows)]
    let limit = 255;
    let suffix = format!(".{}.0.tmp", std::process::id());
    let basename = "c".repeat(limit - suffix.len());
    let path = Path::new(".").join(&basename);
    let temporary = write_unique_temp(&path, "first sibling").unwrap();
    let temporary_path: &Path = temporary.as_ref();
    assert_eq!(
        temporary_path.as_os_str(),
        Path::new(".")
            .join(format!("{basename}{suffix}"))
            .as_os_str()
    );
    assert_eq!(temporary_path.file_name().unwrap().len(), limit);
    assert_eq!(fs::read(temporary_path).unwrap(), b"first sibling");
    drop(temporary);
    atomic_write(&path, "basename replacement").unwrap();
    fs::write("basename-result", basename).unwrap();
}

fn collision_case(occupied: u32) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("config.toml"), b"old").unwrap();
    run_worker(
        root.path(),
        COLLISION_WORKER,
        &occupied.to_string(),
        "--ignored",
    );
    let expected: &[u8] = if occupied == 15 { b"new" } else { b"old" };
    assert_eq!(fs::read(root.path().join("config.toml")).unwrap(), expected);
    assert_eq!(
        fs::read_to_string(root.path().join("collision-result")).unwrap(),
        "complete"
    );
    assert_eq!(
        temp_siblings(&root.path().join("config.toml")).len(),
        occupied as usize
    );
}

#[test]
fn collision_retry_succeeds_on_the_sixteenth_candidate() {
    collision_case(15);
}

#[test]
fn collision_exhaustion_preserves_occupied_siblings_and_target() {
    collision_case(16);
}

#[test]
#[ignore = "subprocess worker"]
fn collision_worker_fixture() {
    if !exact_worker(COLLISION_WORKER) {
        return;
    }
    let occupied: u32 = std::env::var("BZR_TEST_CONFIG_WORKER_INPUT")
        .unwrap()
        .parse()
        .unwrap();
    assert!(occupied == 15 || occupied == 16);
    let pid = std::process::id();
    for counter in 0..occupied {
        fs::write(format!("config.toml.{pid}.{counter}.tmp"), b"occupied").unwrap();
    }
    let result = write_unique_temp(Path::new("./config.toml"), "first sibling");
    if occupied == 16 {
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), 3);
        assert_eq!(error.error_type(), "config");
        assert!(!Path::new(&format!("config.toml.{pid}.16.tmp")).exists());
    } else {
        let temporary = result.unwrap();
        let temporary_path: &Path = temporary.as_ref();
        assert_eq!(
            temporary_path.as_os_str(),
            Path::new(".")
                .join(format!("config.toml.{pid}.15.tmp"))
                .as_os_str()
        );
        drop(temporary);
        atomic_write(Path::new("./config.toml"), "new").unwrap();
    }
    for counter in 0..occupied {
        assert_eq!(
            fs::read(format!("config.toml.{pid}.{counter}.tmp")).unwrap(),
            b"occupied"
        );
    }
    fs::write("collision-result", b"complete").unwrap();
}

#[test]
fn worker_discovery_cannot_activate_inherited_fixture_environment() {
    for name in [DEATH_WORKER, BASENAME_WORKER, COLLISION_WORKER] {
        assert_worker_inert(name);
    }
    #[cfg(unix)]
    assert_worker_inert(RELATIVE_WORKER);
}

fn assert_worker_inert(name: &str) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("ready"), b"keep ready").unwrap();
    fs::write(root.path().join("config.toml"), b"keep config").unwrap();
    run_worker(root.path(), name, "15", "--include-ignored");
    assert_eq!(fs::read(root.path().join("ready")).unwrap(), b"keep ready");
    assert_eq!(
        fs::read(root.path().join("config.toml")).unwrap(),
        b"keep config"
    );
    assert!(temp_siblings(&root.path().join("config.toml")).is_empty());
    assert!(!root.path().join("basename-result").exists());
    assert!(!root.path().join("collision-result").exists());
}

#[cfg(unix)]
#[test]
fn parent_sync_failure_reports_error_after_visible_replacement() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("config.toml");
    atomic_write(&path, "old").unwrap();
    let io = TestPersistence::failing(TempIoFailure::ParentSync);
    let result = super::atomic_write_with_io(&path, "new", &io);
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 6);
    let message = error.to_string();
    assert!(
        message.contains("fsync config parent directory"),
        "{message}"
    );
    assert!(message.contains("may already be visible"), "{message}");
    assert!(
        message.contains(&format!(
            "fsync config parent directory '{}'",
            root.path().display()
        )),
        "{message}"
    );
    assert!(
        message.contains("injected config temp I/O failure"),
        "{message}"
    );
    assert!(
        message.contains(&format!("'{}' was already replaced", path.display())),
        "{message}"
    );
    assert!(message.contains("check it before retrying"), "{message}");
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert!(temp_siblings(&path).is_empty());
}

fn unlocked_config_lock(dir: &Path) -> (fs::File, std::path::PathBuf) {
    let lock_path = dir.join("config.lock");
    (super::open_lock_file(&lock_path).unwrap(), lock_path)
}

#[test]
fn lock_contention_emits_a_warning_event() {
    let dir = tempfile::tempdir().unwrap();
    let (file, lock_path) = unlocked_config_lock(dir.path());
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    FAIL_TEMP_IO.with(|fault| fault.set(Some(TempIoFailure::LockBusy)));
    let result = super::acquire_exclusive_lock(&file, &lock_path);
    FAIL_TEMP_IO.with(|fault| fault.set(None));
    result.unwrap();
    let output = capture.output();
    assert_eq!(output.matches("WARN").count(), 1, "{output}");
    assert!(
        output.contains("waiting for another bzr process"),
        "{output}"
    );
    file.unlock().unwrap();
}

#[test]
fn lock_os_error_is_io() {
    let dir = tempfile::tempdir().unwrap();
    let (file, lock_path) = unlocked_config_lock(dir.path());
    FAIL_TEMP_IO.with(|fault| fault.set(Some(TempIoFailure::LockError)));
    let result = super::acquire_exclusive_lock(&file, &lock_path);
    FAIL_TEMP_IO.with(|fault| fault.set(None));
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 6);
    let message = error.to_string();
    assert!(message.contains("lock config file"), "{message}");
    assert!(
        message.contains(&lock_path.display().to_string()),
        "{message}"
    );
}

#[cfg(unix)]
#[test]
fn broad_permissions_emit_escaped_warning_events() {
    use std::os::unix::fs::PermissionsExt as _;

    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("dir\u{1b}[31m");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let path = dir.join("config.toml");
    fs::write(&path, "").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    super::warn_if_path_permissions_too_open(&dir, 0o077, "config directory");
    super::warn_if_path_permissions_too_open(&path, 0o077, "config file");
    let output = capture.output();
    assert_eq!(output.matches("WARN").count(), 2, "{output}");
    assert!(output.contains("config directory"), "{output}");
    assert!(output.contains("chmod 700"), "{output}");
    assert!(output.contains("chmod 600"), "{output}");
    assert!(output.contains("dir\\u{1b}[31m"), "{output}");
    assert!(!output.contains('\u{1b}'), "{output}");
}

#[cfg(unix)]
#[test]
fn unreadable_directory_reports_io_after_replacement() {
    use std::os::unix::fs::PermissionsExt as _;

    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("write-only");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("config.toml");
    atomic_write(&path, "old").unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o300)).unwrap();
    let readable = fs::read_dir(&dir).is_ok();
    let result = atomic_write(&path, "new");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    if readable {
        result.unwrap();
        return;
    }
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 6);
    let message = error.to_string();
    assert!(
        message.contains("open config parent directory"),
        "{message}"
    );
    assert!(message.contains("may already be visible"), "{message}");
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert!(temp_siblings(&path).is_empty());
}

#[test]
fn persistence_operations_are_ordered_for_durability() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let operations = TestPersistence::default();
    super::atomic_write_with_io(&path, "new complete content", &operations).unwrap();
    let mut expected = vec![TempIoFailure::Write, TempIoFailure::Sync];
    expected.push(TempIoFailure::Replace);
    #[cfg(unix)]
    expected.push(TempIoFailure::ParentSync);
    assert_eq!(*operations.calls.borrow(), expected);
    assert_eq!(fs::read(&path).unwrap(), b"new complete content");
    assert!(temp_siblings(&path).is_empty());
}

pub(super) struct TestPersistence {
    failure: Option<TempIoFailure>,
    calls: RefCell<Vec<TempIoFailure>>,
}

impl Default for TestPersistence {
    fn default() -> Self {
        Self {
            failure: FAIL_TEMP_IO.with(Cell::get),
            calls: RefCell::new(Vec::new()),
        }
    }
}

impl TestPersistence {
    fn failing(failure: TempIoFailure) -> Self {
        Self {
            failure: Some(failure),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn operation(&self, operation: TempIoFailure) -> std::io::Result<()> {
        self.calls.borrow_mut().push(operation);
        if self.failure == Some(operation) {
            let message = if operation == TempIoFailure::Replace {
                "injected post-temp failure (test)"
            } else {
                "injected config temp I/O failure (test)"
            };
            return Err(std::io::Error::other(message));
        }
        Ok(())
    }
}

impl super::PersistenceIo for TestPersistence {
    fn write(&self, file: &mut fs::File, content: &str) -> std::io::Result<()> {
        if self.failure == Some(TempIoFailure::Write) {
            super::FileSystem {}.write(file, "partial write")?;
        }
        self.operation(TempIoFailure::Write)?;
        super::FileSystem {}.write(file, content)
    }

    fn sync(&self, file: &fs::File) -> std::io::Result<()> {
        self.operation(TempIoFailure::Sync)?;
        super::FileSystem {}.sync(file)
    }

    fn replace(&self, temporary: &Path, path: &Path) -> std::io::Result<()> {
        self.operation(TempIoFailure::Replace)?;
        super::FileSystem {}.replace(temporary, path)
    }

    #[cfg(unix)]
    fn sync_parent(&self, directory: &fs::File) -> std::io::Result<()> {
        self.operation(TempIoFailure::ParentSync)?;
        super::FileSystem {}.sync_parent(directory)
    }
}

pub(super) fn set_fail_after_temp(on: bool) {
    FAIL_TEMP_IO.with(|failure| failure.set(on.then_some(TempIoFailure::Replace)));
}

const FAKE_KEY: &str = "FAKE-KEY-123";

const WRONG_TYPE: &str = "a value has the wrong type or is out of range";
const REPEATED: &str = "a key or table is defined more than once";
const UNRECOGNIZED: &str = "not valid in a bzr config; check for a missing quote, bracket \
                            or `=`, text without quotes, a backslash in double quotes, \
                            or a key used twice";

#[test]
fn config_parse_error_gives_position_and_fixed_text_only() {
    let server = "[servers.a]\nurl = \"u\"\n";
    let unclosed = format!("{server}api_key = \"{FAKE_KEY}\nemail = \"e\"\n");
    let cases = [
        (unclosed.clone(), "line 3, column 24", UNRECOGNIZED),
        (
            unclosed.replace('\n', "\r\n"),
            "line 3, column 24",
            UNRECOGNIZED,
        ),
        (
            format!("{server}api_key = [\"{FAKE_KEY}\"]\n"),
            "line 3, column 11",
            WRONG_TYPE,
        ),
        (
            format!("[servers]\nx = \"{FAKE_KEY}\"\n"),
            "line 2, column 5",
            WRONG_TYPE,
        ),
        (
            format!("{server}api_key = \"{FAKE_KEY}\"\napi_key = \"{FAKE_KEY}\"\n"),
            "line 4, column 1",
            REPEATED,
        ),
        (
            format!("{server}api_mode = \"{FAKE_KEY}\"\n"),
            "line 3, column 12",
            "a value is not one of the accepted choices",
        ),
        (
            format!("{server}api_mode = [\"{FAKE_KEY}\"]\n"),
            "line 3, column 12",
            WRONG_TYPE,
        ),
        (
            format!("{server}tls_ca_cert = \"C:\\certs\\{FAKE_KEY}\"\n"),
            "line 3, column 19",
            UNRECOGNIZED,
        ),
        (
            format!("{server}api_key = {FAKE_KEY}\n"),
            "line 3, column 11",
            UNRECOGNIZED,
        ),
        (
            format!("{server}{FAKE_KEY}\n"),
            "line 3, column 13",
            UNRECOGNIZED,
        ),
        (
            format!("{server}email = \"é日\" {FAKE_KEY}\n"),
            "line 3, column 14",
            UNRECOGNIZED,
        ),
        (
            format!("[servers.a]\napi_key = \"{FAKE_KEY}\"\n"),
            "line 1, column 1",
            "a required setting is missing; each server needs a `url`",
        ),
        (
            format!("{server}auth_method = \"{FAKE_KEY}\"\nauth_method_source = \"pinned\"\n"),
            "line 1, column 1",
            "invalid pinned auth_method; use header or query_param",
        ),
        (
            "default_server = [".to_owned(),
            "line 1, column 19",
            UNRECOGNIZED,
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    for (content, position, problem) in cases {
        fs::write(&path, &content).unwrap();
        let error = Config::read_unvalidated_at(Some(&path)).unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("FAKE"), "file content in: {shown}");
        assert_eq!(
            error.to_string(),
            format!(
                "Config error: parse config file '{}': {position}: {problem}",
                path.display()
            )
        );
        assert_eq!((error.exit_code(), error.error_type()), (3, "config"));
    }
}

#[test]
fn config_parse_error_without_position_omits_parser_text() {
    let error = <toml::de::Error as serde::de::Error>::custom(FAKE_KEY);
    assert_eq!(error.span(), None);
    assert_eq!(describe_parse_error(FAKE_KEY, &error), UNRECOGNIZED);
}

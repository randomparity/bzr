# Credential fixture publication implementation

Expected implementation size: 320–350 changed lines (M).
Fixed denominator: 250 from live #1395 assessment in scope q1395-e00a87c3.
BASE_BRANCH: main. One Cast unit; no parallel implementation.

## File map and prerequisite evidence

`tests/credential_command.rs` retains ownership of compile-cache and fixture publication.
Its existing `Fixture::new`, `write_helper`, `SUCCESSFUL_HELPER_BUILDS`, `Command`, `Path`
and `fs` are confirmed in source. Existing Windows cancellation tests already re-exec an
exact test. No callers migrate outside this file. The helper fixture source stays unchanged.
No ADR is required for this local choice; reservation 0221 stays unused. No deferrals.
Spec: `docs/workflow/specs/2026-12-18-credential-fixture-publication-design.md`.
Guardrails: `make setup`, focused `make test-one T=credential_fixture`, `make check-commit`,
`make lint`, `make functional-test-all` (or approved minimum default), mandatory pre-push `make test`.
Linux VM/container use waits for the dispatcher's grant. Rust 1.89 pinned; preserve all targets.

## Task 1 — controlled regression and repair

Interfaces: `write_helper(destination: &Path)` remains unchanged for existing callers.
Add `write_helper_after_open(destination: &Path, after_open: impl FnOnce())` with the
existing complete cache initializer retained verbatim; call callback after actual writer opens.
Add `publish_helper(destination: &Path, bytes: &[u8], after_open: impl FnOnce())` and helpers below.
`Fixture::new` uses `fixture_root()` and `root.path().join(helper_name())`. The regression and
negative worker test use the same constructor, establishing Unix privacy at creation.
The existing compile-cache temporary directory is unchanged.

Verification inventory:
- Mode: focused-test. Controlled overlap: Linux `credential_fixture_publication_survives_overlapping_fork`;
  expected red is execute returning error26 with parent writer; green exact command
  `make test-one T=credential_fixture_publication_survives_overlapping_fork` after child writer.
- Mode: focused-test. Independence, compile-once, native permissions and cleanup: existing
  `credential_fixtures_own_independent_executable_copies`; mutation shares or corrupts copies,
  expected failure launching second; green `make test-one T=credential_fixtures_own_independent_executable_copies`.
- Mode: focused-test. Native behavior and framed subprocess completion: all fixture callers under
  Linux parallel `cargo test --locked --test credential_command --features test-helpers -- --quiet --test-threads=4`;
  worker EOF framing mutation must hang/fail the controlled test under a bounded external timeout,
  so do not use that mutation as the primary red proof. Native Windows/macOS CI exercises worker.

- Mode: focused-test. Private roots and no overwrite: `credential_fixture_copy_worker_refuses_existing_destination`;
  run `umask 022; make test-one T=credential_fixture` and the existing independent-copy case.
  Require worker failure with operation/path diagnostic and unchanged sentinel bytes; removing
  create_new or context must make this fail. Normal fixture creation must succeed under umask022.
- Mode: focused-test. Fail-safe cannot impersonate release: `credential_fixture_held_fork_timeout_is_failure`;
  `make test-one T=credential_fixture_held_fork_timeout_is_failure` on Linux must pass; mutating
  timeout status to success must fail it. The regression asserts successful EOF release after exec.

### 1.1 Add callback and regression before repair

Wrap existing `write_helper` with `write_helper_after_open(destination, || {})`.
Rename existing function to `write_helper_after_open` with callback parameter.
Replace only its final two operations with this baseline fragment, keeping the cache unchanged:

```rust
let mut writer = fs::File::create(destination).unwrap();
after_open();
std::io::Write::write_all(&mut writer, bytes).unwrap();
drop(writer);
fs::set_permissions(destination, permissions.clone()).unwrap();
```

Add both `fixture_root` and `helper_name` from the later publication fragment before the
regression code below; retain their definitions once during repair.
On granted Linux environment run the controlled test. Require error26 before repair; a skipped
cfg or unrelated failure is not red proof. Keep logs outside the repository; do not commit red code.

```rust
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
        assert!(pid >= 0, "fork held sibling: {}", std::io::Error::last_os_error());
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
        Self { pid, release: Some(writer) }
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
        .arg("ok").arg(&marker)
        .args(["two words", "--flag", "", "$literal"])
        .output();
    assert_eq!(sibling.take().unwrap().release(), 0, "held fork did not observe EOF release");
    let output = output.unwrap();
    assert!(output.status.success());
    assert_eq!(fs::read_to_string(&marker).unwrap(), "run\n");
    assert_eq!(SUCCESSFUL_HELPER_BUILDS.load(Ordering::Relaxed), 1);
    let root_path = root.path().to_owned();
    root.close().unwrap();
    assert!(!root_path.try_exists().unwrap());
}
```

### 1.2 Move writer into re-executed test worker

Replace the baseline `File::create` through `drop(writer)` fragment with:

```rust
publish_helper(destination, bytes, after_open);
```

Keep `fs::set_permissions(destination, permissions.clone()).unwrap()` afterward.
The implemented file map is unchanged: only `tests/credential_command.rs`, with 332 added and
6 deleted lines (338 changed). Rustfmt expansion of the plan’s compact code and required lint
corrections to error handling explain the earlier 230–290 underestimate. Every changed contract
still maps to this task’s reviewed verification inventory. No component or criterion was added;
the assessment and fixed M250 denominator stay unchanged. Forge’s discrepancy route requires
reviewing this corrected estimate with the same complete design set before task completion.
Add this complete publication implementation (`helper_name` appears only once):

```rust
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
            .args(["--exact", "credential_fixture_copy_worker", "--quiet", "--nocapture"])
            .env(COPY_DIRECTORY_ENV, destination.parent().unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    worker.0.stdin.as_mut().unwrap()
        .write_all(&u64::try_from(bytes.len()).unwrap().to_le_bytes()).unwrap();
    let mut output = std::io::BufReader::new(worker.0.stdout.take().unwrap());
    loop {
        let mut line = String::new();
        assert_ne!(output.read_line(&mut line).unwrap(), 0,
            "publish helper {}: copy worker exited before ready; inspect worker error",
            destination.display());
        if line.trim_end() == COPY_READY {
            break;
        }
    }
    after_open();
    worker.0.stdin.take().unwrap().write_all(bytes).unwrap();
    let status = worker.0.wait().unwrap();
    assert!(status.success(), "publish helper {}: {status}", destination.display());
}

fn fixture_copy_error(operation: &str, destination: &Path, error: &std::io::Error)
    -> std::io::Error
{
    std::io::Error::new(error.kind(), format!(
        "{operation} fixture executable {}: {error}; use a fresh private fixture directory",
        destination.display()))
}

#[test]
fn credential_fixture_copy_worker() -> std::io::Result<()> {
    use std::io::{Read as _, Write as _};

    let Some(directory) = std::env::var_os(COPY_DIRECTORY_ENV) else {
        return Ok(());
    };
    let directory = Path::new(&directory);
    let destination = directory.join(helper_name());
    let context = |operation, error: std::io::Error| {
        fixture_copy_error(operation, &destination, &error)
    };
    let metadata = fs::symlink_metadata(directory).map_err(|e| context("inspect directory", e))?;
    if !metadata.is_dir() {
        return Err(context("inspect directory for", std::io::Error::new(
            std::io::ErrorKind::InvalidInput, "fixture copy directory must be a directory")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(context("inspect directory for", std::io::Error::new(
                std::io::ErrorKind::PermissionDenied, "fixture directory must be private")));
        }
    }
    let mut input = std::io::stdin().lock();
    let mut length = [0; 8];
    input.read_exact(&mut length).map_err(|e| context("read payload length for", e))?;
    let length = u64::from_le_bytes(length);
    let mut writer = fs::OpenOptions::new().write(true).create_new(true)
        .open(&destination).map_err(|e| context("create", e))?;
    {
        let mut output = std::io::stdout().lock();
        writeln!(output, "\n{COPY_READY}").map_err(|e| context("signal ready for", e))?;
        output.flush().map_err(|e| context("flush readiness for", e))?;
    }
    let copied = std::io::copy(&mut input.take(length), &mut writer)
        .map_err(|e| context("copy", e))?;
    if copied != length {
        return Err(context("copy", std::io::Error::from(std::io::ErrorKind::UnexpectedEof)));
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
    let mut worker = CopyWorker(Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "credential_fixture_copy_worker", "--quiet", "--nocapture"])
        .env(COPY_DIRECTORY_ENV, &directory)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().unwrap());
    worker.0.stdin.take().unwrap().write_all(&0_u64.to_le_bytes()).unwrap();
    assert!(!worker.0.wait().unwrap().success());
    let mut diagnostic = String::new();
    worker.0.stderr.take().unwrap().read_to_string(&mut diagnostic).unwrap();
    worker.0.stdout.take().unwrap().read_to_string(&mut diagnostic).unwrap();
    assert!(diagnostic.contains("create fixture executable"), "{diagnostic}");
    let path_literal = format!("{:?}", destination.display().to_string());
    let path_literal = path_literal.strip_prefix('"').unwrap().strip_suffix('"').unwrap();
    assert!(diagnostic.contains(path_literal), "{diagnostic}");
    assert_eq!(fs::read(&destination).unwrap(), b"sentinel");
}
```

Parent framing is necessary: the held sibling inherits parent pipe endpoints as well as any
executable writer. Never wait for stdin EOF in the copy worker. stdout carries only a readiness
line plus small test harness output; payload travels on stdin, avoiding pipe-buffer cycles.
No spawn retries. A startup/write/read/status error fails immediately through assertions;
CopyWorker reaps on unwind. HeldFork closes the release writer and reaps, bounded by child poll.

### 1.3 Verify, inspect and commit

Run focused green tests above on granted Linux. Deliberately restore parent writing, observe
error26 again, restore repair and rerun green (or use forge verify-red against the separated repair).
The regression releases/reaps after helper execution and requires successful EOF status;
a fail-safe timeout or poll error must fail it even if it released inherited descriptors earlier.
Inspect actual diff against the inventory and source conventions; run native focused cases,
`make check-commit`, `make lint`, and granted real-container functional suite.
Expected: all exit0; no warnings; no production changes; native permissions unchanged.
Commit green implementation as `fix(test): isolate credential fixture executable writers`.
Before committing run normal hooks. Publication requires independent branch/security review
and exact-head coverage; follow the quest workflow with no merge. No shared ADR index edit.

Rollback: revert the repair commit; regression red evidence records why old publication is unsafe.
Temporary executable directories remain TempDir-owned; no retained cache directory or extra
persistent artifacts are introduced. Do not remove any pre-existing files.

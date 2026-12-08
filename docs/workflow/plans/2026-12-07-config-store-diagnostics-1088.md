# Config-store diagnostics (#1088) implementation plan

Goal: route config-store notices through `tracing::warn!` and report lock and parent-directory
OS failures as exit 6, per the [spec](../specs/2026-12-07-config-store-diagnostics-1088-design.md)
and [ADR 0142](../../adr/0142-config-store-diagnostics.md).

Architecture: one module, `src/config/store.rs`, owns config persistence. Diagnostics move to
the binary's existing tracing subscriber (stderr, `bzr=warn` default, `off` under `--quiet`).
Errors use the existing `BzrError::Io` variant. Tests use the existing `TempIoFailure` seam in
`src/config/store_tests.rs` and `crate::test_helpers::TracingCapture`.

Tech stack: Rust 1.89 (MSRV, pinned by `rust-toolchain.toml`), `tracing`, bash functional phases.

Expected implementation size: 150–230 changed lines (M) — store.rs ~50, store_tests.rs ~110,
mod_tests.rs ~10, functional phase ~40, docs ~5.

## Global Constraints

- MSRV 1.89; no new dependency.
- Unit tests live in `*_tests.rs` siblings; no inline `mod tests`. `#[tokio::test]` not needed
  (synchronous code).
- No thread spawning (`make check-no-spawn`); never bare `cargo test`; run `make test*` with
  `< /dev/null`.
- Clippy pedantic with `-D warnings`; `unwrap_used` is already expected in `store_tests.rs`.
- Preserve: config-policy errors (exit 3), temp-name collision limit, allocator, rename,
  permissions, durability order, cleanup, editor drafts, Windows no-op directory sync.

## File map

| File | Change |
| --- | --- |
| `src/config/store.rs` | lock seam + warn + Io mapping; tracing permission warning; post-replacement helper; delete `warn_security` |
| `src/config/store_tests.rs` | two seam variants; new tests; parent-sync test asserts exit 6 |
| `src/config/mod_tests.rs` | missing-parent test asserts exit 6 and guidance |
| `tests/functional/phases/01-config.sh` | permission-warning and `0300`-directory cases |
| `docs/bzr-cli.md` | exit-code row 6; `bzr config` section paragraph; Authentication permission-warning sentence |

## Task 1: Lock notice and lock errors

Verification:
- `Mode: focused-test` — contended lock emits WARN: `store_tests.rs`
  `lock_contention_emits_a_warning_event`; red (seam added, old `writeln!` kept): capture has
  no `WARN` line; green:
  `make test-one T=lock_contention_emits < /dev/null`.
- `Mode: focused-test` — lock OS error is exit 6: `lock_os_error_is_io`; red (seam added, old
  `BzrError::config` mapping kept): exit 3; green:
  `make test-one T=lock_os_error_is_io < /dev/null`.

Interfaces: adds `TempIoFailure::{LockBusy, LockError}` (store_tests.rs) and private
`fn try_lock_config(file: &fs::File) -> std::result::Result<(), fs::TryLockError>` in store.rs.

Steps:
1. In `store_tests.rs`, add to `enum TempIoFailure` the variants `LockBusy` and `LockError`.
   Add tests:

```rust
fn locked_config_file(dir: &Path) -> (fs::File, std::path::PathBuf) {
    let lock_path = dir.join("config.lock");
    (super::open_lock_file(&lock_path).unwrap(), lock_path)
}

#[test]
fn lock_contention_emits_a_warning_event() {
    let dir = tempfile::tempdir().unwrap();
    let (file, lock_path) = locked_config_file(dir.path());
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
    FAIL_TEMP_IO.with(|fault| fault.set(Some(TempIoFailure::LockBusy)));
    let result = super::acquire_exclusive_lock(&file, &lock_path);
    FAIL_TEMP_IO.with(|fault| fault.set(None));
    result.unwrap();
    let output = capture.output();
    assert_eq!(output.matches("WARN").count(), 1, "{output}");
    assert!(output.contains("waiting for another bzr process"), "{output}");
    file.unlock().unwrap();
}

#[test]
fn lock_os_error_is_io() {
    let dir = tempfile::tempdir().unwrap();
    let (file, lock_path) = locked_config_file(dir.path());
    FAIL_TEMP_IO.with(|fault| fault.set(Some(TempIoFailure::LockError)));
    let result = super::acquire_exclusive_lock(&file, &lock_path);
    FAIL_TEMP_IO.with(|fault| fault.set(None));
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 6);
    let message = error.to_string();
    assert!(message.contains("lock config file"), "{message}");
    assert!(message.contains(&lock_path.display().to_string()), "{message}");
}
```

2. In `store.rs` add `try_lock_config` (below) and change only the `match file.try_lock()`
   in `acquire_exclusive_lock` to `match try_lock_config(file)`, keeping the old `writeln!` and
   `BzrError::config` mapping. Run both focused commands; expect the two red failures above.
3. In `store.rs` replace `acquire_exclusive_lock` (keep `try_lock_config`):

```rust
fn acquire_exclusive_lock(file: &fs::File, lock_path: &Path) -> Result<()> {
    let lock_err = |e: std::io::Error| {
        io_with_context(format!("lock config file '{}'", lock_path.display()), &e)
    };
    match try_lock_config(file) {
        Ok(()) => Ok(()),
        Err(fs::TryLockError::WouldBlock) => {
            tracing::warn!("waiting for another bzr process to finish writing the config…");
            file.lock().map_err(lock_err)
        }
        Err(fs::TryLockError::Error(e)) => Err(lock_err(e)),
    }
}

fn try_lock_config(file: &fs::File) -> std::result::Result<(), fs::TryLockError> {
    #[cfg(test)]
    {
        if tests::fail_temp_io(tests::TempIoFailure::LockBusy).is_err() {
            return Err(fs::TryLockError::WouldBlock);
        }
        tests::fail_temp_io(tests::TempIoFailure::LockError).map_err(fs::TryLockError::Error)?;
    }
    file.try_lock()
}
```

   Update the doc comment above it: the notice is a warn-level tracing event on stderr.
4. Re-run both focused commands; expect pass. Commit
   `fix(config): report config lock failures as I/O and trace the wait notice`.

## Task 2: Permission warnings through tracing

Verification:
- `Mode: focused-test` — `store_tests.rs` `broad_permissions_emit_escaped_warning_events`
  (Unix); red: no `WARN` in capture; green:
  `make test-one T=broad_permissions_emit < /dev/null`.

Steps:
1. Add the test:

```rust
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
    assert!(output.contains("chmod 600"), "{output}");
    assert!(output.contains("dir\\u{1b}[31m"), "{output}");
    assert!(!output.contains('\u{1b}'), "{output}");
}
```

2. Run focused command; expect failure (zero `WARN`).
3. In `store.rs`, add `use crate::output::escape_terminal_controls;`, replace the body tail of
   `warn_if_path_permissions_too_open` and delete `warn_security`:

```rust
    let shown = escape_terminal_controls(&path.display().to_string());
    let mode_fix = if kind == "config directory" { "700" } else { "600" };
    tracing::warn!(
        "{kind} '{shown}' has overly broad permissions ({:o}); expected owner-only access. \
         Fix with `chmod {mode_fix}` '{shown}'",
        mode & 0o777,
    );
```

   Gate the import with `#[cfg(unix)]` (its only user is Unix-only).
4. Re-run; expect pass. Commit `fix(config): emit config permission warnings as tracing events`.

## Task 3: Post-replacement directory failures

Verification:
- `Mode: focused-test` — injected fsync failure: existing
  `parent_sync_failure_reports_error_after_visible_replacement` asserts exit 6 and
  `may already be visible`; red: exit 3.
- `Mode: focused-test` — missing parent: `mod_tests.rs`
  `fsync_parent_dir_errors_when_parent_cannot_be_opened` asserts exit 6 and guidance.
- `Mode: focused-test` — real unreadable directory:
  `unreadable_directory_reports_io_after_replacement`; returns early when `fs::read_dir`
  succeeds on the `0300` directory (root). Green for all three:
  `make test-one T=parent < /dev/null` and `make test-one T=unreadable_directory < /dev/null`.

Steps:
1. Edit the existing parent-sync test: `assert_eq!(error.exit_code(), 6);` and add
   `assert!(error.to_string().contains("may already be visible"));`. Edit the `mod_tests.rs`
   test to also assert `super::fsync_parent_dir(&path).unwrap_err().exit_code() == 6` and that
   the message contains `may already be visible`. Add:

```rust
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
    assert!(error.to_string().contains("may already be visible"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert!(temp_siblings(&path).is_empty());
}
```

2. Run; expect the exit-code assertions to fail (3 ≠ 6).
3. In `store.rs` change the Unix `fsync_parent_dir` error mapping and add the helper:

```rust
    let handle = fs::File::open(dir)
        .map_err(|e| after_replacement_error("open config parent directory", dir, path, &e))?;
    // ... unchanged sync_result ...
    sync_result.map_err(|e| after_replacement_error("fsync config parent directory", dir, path, &e))
}

/// The rename already replaced `path`, so the caller must not assume the old config remains.
#[cfg(unix)]
fn after_replacement_error(operation: &str, dir: &Path, path: &Path, error: &std::io::Error) -> BzrError {
    BzrError::Io(std::io::Error::new(
        error.kind(),
        format!(
            "{operation} '{}': {error}; '{}' was already replaced, so the new config may \
             already be visible; check it before retrying",
            dir.display(),
            path.display()
        ),
    ))
}
```

4. Re-run; expect pass. Commit `fix(config): report post-replacement directory sync failures as I/O`.

## Task 4: Functional coverage and docs

Verification:
- `Mode: focused-test` — `01-config.sh` cases `config-broad-permission-warning`,
  `config-broad-permission-warning-quiet` and `config-post-replacement-sync-io`; red against
  the base binary (no `WARN` prefix; exit 3); green: `make functional-test`.
- `Mode: task-test-not-applicable` — `docs/bzr-cli.md` prose has no executable consumer.

Steps:
1. Append to `tests/functional/phases/01-config.sh`:

```bash
_DIAG_DIR=$(mktemp -d /tmp/bzr-func-config-diag.XXXXXX)
_DIAG_CONFIG="$_DIAG_DIR/config.toml"
printf '[servers.diag]\nurl = "%s"\n' "$BZ_URL" >"$_DIAG_CONFIG"
chmod 644 "$_DIAG_CONFIG"

test_begin "config-broad-permission-warning" "config show warns on a broad config mode"
run_bzr --config "$_DIAG_CONFIG" config show
if assert_success && assert_stderr_contains 'WARN' &&
    assert_stderr_contains 'overly broad permissions'; then test_pass; fi

test_begin "config-broad-permission-warning-quiet" "--quiet suppresses the config mode warning"
run_bzr --config "$_DIAG_CONFIG" --quiet config show
if assert_success && assert_stderr_not_contains 'overly broad permissions'; then test_pass; fi

chmod 600 "$_DIAG_CONFIG"
test_begin "config-post-replacement-sync-io" "unreadable config dir reports exit 6 after replace"
if [[ $(id -u) -eq 0 ]]; then
    test_skip "root can read a 0300 directory"
else
    chmod 300 "$_DIAG_DIR"
    run_bzr --config "$_DIAG_CONFIG" config set-server diag2 --url "$BZ_URL"
    chmod 700 "$_DIAG_DIR"
    if assert_exit_code 6 && assert_stderr_contains 'may already be visible' &&
        grep -Fq '[servers.diag2]' "$_DIAG_CONFIG"; then test_pass; fi
fi
rm -rf "$_DIAG_DIR"
unset _DIAG_DIR _DIAG_CONFIG
```

   `make check-functional-test-ids` validates the new ids; there is no separate registry.
2. `docs/bzr-cli.md`: row 6 becomes `IO error (filesystem failure, including config lock and
   config directory sync; after a failed directory sync the new config may already be in
   place)`; in the Authentication section, qualify the Unix permission-warning sentence with
   "(a tracing warning, hidden by `--quiet`)"; in `## bzr config` add: config writes take `config.lock` next to the file, print a
   warning while another bzr process holds it, and, like the Unix permission warnings, those
   warnings are tracing output that `--quiet` or a `RUST_LOG` excluding `bzr=warn` hides.
3. Run `make lint`, `make test < /dev/null`, `make functional-test-all`. Commit
   `test(functional): cover config diagnostics and post-replacement exit 6` and
   `docs(config): describe config lock warnings and exit 6`.

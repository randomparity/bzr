# Align config-store notices and filesystem error classification

Issue [#1088](https://github.com/randomparity/bzr/issues/1088) (parent #1030). Decision:
[ADR 0142](../../adr/0142-config-store-diagnostics.md).

## Problem

`src/config/store.rs` writes its lock-wait notice (`acquire_exclusive_lock`) and Unix
broad-permission warnings (`warn_security`) straight to stderr, outside `--quiet`, `RUST_LOG`
and terminal escaping. It also classifies OS failures from lock acquisition and from the
post-rename parent-directory open/fsync (`fsync_parent_dir`) as `BzrError::Config` (exit 3),
while every other OS failure on the same write path is `BzrError::Io` (exit 6).

## Scope

All changes are in `src/config/store.rs`; no ownership transition, no caller migration.

1. `acquire_exclusive_lock`: replace the `writeln!` notice with
   `tracing::warn!("waiting for another bzr process to finish writing the config…")`; map
   `try_lock`/`lock` errors with `io_with_context("lock config file '<lock path>'", e)`.
2. `warn_if_path_permissions_too_open`: emit the existing message text through
   `tracing::warn!`, with both path interpolations passed through
   `crate::output::escape_terminal_controls`. Delete `warn_security` (obsolete path).
3. `fsync_parent_dir` (Unix): map the open and fsync errors through one helper
   `after_replacement_error(operation, dir, path, &e) -> BzrError` that returns
   `BzrError::Io` with the original `ErrorKind` and the message
   `<operation> '<dir>': <os error>; '<path>' was already replaced, so the new config may
   already be visible; check it before retrying`.
4. Test seams: `TempIoFailure::LockBusy` and `TempIoFailure::LockError` make the try-lock step
   report contention or an OS error, mirroring the existing `ParentSync` seam.
5. Docs: `docs/bzr-cli.md` exit-code row 6, the `bzr config` section, and the Authentication
   permission-warning sentence (now hidden by `--quiet`); one functional phase.

Unchanged (operator decision): config-policy errors (no parent, no config dir, re-entrancy,
parse, serialize, temp-name collision limit), the PID/counter allocator, atomic rename,
0600/0700 permissions, durability steps and their order, temp cleanup, the stale-temp reaper,
editor drafts, and the Windows no-op directory sync.

## Failure model

1. Actors and deployments
   - A local operator or CI job running config-writing commands on Unix, macOS or Windows.
2. Invariants and assets at stake
   - The config file: replacement stays atomic and durable; no new write or cleanup step.
   - Published exit codes: only the three named paths move from 3 to 6.
   - Default visibility of the three notices at the default filter.
3. Accepted failure classes
   - `--quiet`, or a `RUST_LOG` excluding `bzr=warn`, hides the notices (operator decision).
   - Scripts matching the old `warning:` prefix see the tracing format (ADR 0142).
   - The `lock()` error after contention is not injected; it shares the mapped closure with
     the injected `try_lock` error.
4. Covered elsewhere
   - Atomic writes and temp ownership: #1064 / ADR 0120. Editor drafts: #1063.

No trust boundary is added or widened; paths are local operator input and are now escaped.

## Success

1. With a capture subscriber, a contended lock emits one `WARN` event containing
   `waiting for another bzr process`, and the lock is still acquired.
2. A `0644` config file and a `0755` config directory each emit a `WARN` event naming the
   path; a path containing `\x1b` is rendered escaped, with no raw ESC byte.
3. An injected `try_lock` OS error returns exit 6 naming `lock config file` and the lock path.
4. An injected parent fsync failure and a missing parent each return exit 6 with
   `may already be visible`; the fsync case leaves the new content in place and no temp.
5. On Unix as non-root, a real config write into a `0300` directory replaces the file and
   exits 6 with the guidance, both in a unit test and in the `bzr` binary.
6. The binary prints the permission warning by default and not under `--quiet`.
7. The temp-name collision limit error still returns exit 3.

## Validation

- `focused-test`: criteria 1–4, 7 in `src/config/store_tests.rs`; red before the change on
  the event/exit-code assertions.
- `focused-test`: criterion 5 unit arm in `store_tests.rs`; skips when the `0300` directory
  stays readable (root).
- `focused-test`: criteria 5–6 binary arm in `tests/functional/phases/01-config.sh`,
  skipped as root; default lock-wait visibility stays covered by `08f-bug-saved-search.sh`.
- `focused-test`: the `--quiet` half of criterion 1 for the lock-wait notice follows from
  the shared `bzr=warn`/`off` directive (`src/main_tests.rs`) plus the functional quiet case
  on a sibling event of the same target; no lock-specific quiet test is added.
- `task-test-not-applicable`: `docs/bzr-cli.md` prose has no executable consumer.

# 0142 — Route config-store notices through tracing and classify OS failures as I/O

## Status

Accepted (2026-12-07), operator decision on the #1088 scope checkpoint.

## Context

`src/config/store.rs` printed its lock-wait notice and Unix broad-permission warnings with
direct `writeln!(stderr)`, so `--quiet` and `RUST_LOG` could not filter them and a path
containing terminal controls reached the terminal unescaped. The same write path reported
OS failures inconsistently: temp-file, rename and read failures were I/O (exit 6), while a
failed lock acquisition and a failed open or fsync of the parent directory were config
errors (exit 3), which tells the user to fix config content that is not at fault. The
parent-directory step runs after the rename, so the new config may already be in place.

## Decision

Emit the lock-wait notice and both broad-permission warnings as `tracing::warn!` events,
escaping interpolated paths with `escape_terminal_controls`. The binary's default filter
(`bzr=warn`) keeps them visible; `--quiet` and a `RUST_LOG` that excludes them suppress them.

Report OS errors from `try_lock`/`lock` and from opening or syncing the parent directory as
`BzrError::Io` (exit 6). The parent-directory message names the operation, the directory and
the OS error, and states that the config was already replaced and should be checked before
retrying. Config-policy errors, including the temp-name collision limit, stay exit 3.

## Consequences

Scripts that matched the old `warning:` prefix or relied on these notices under `--quiet`
see the tracing format (`WARN bzr::config::store: …`) or nothing. The broad-permission
warning, which flags possible credential exposure, is now hidden under `--quiet` or a
`RUST_LOG` that excludes `bzr=warn`, like every other tracing warning. Scripts that branched on
exit 3 for a lock or directory-sync failure now see exit 6. Windows still skips the
directory sync and the permission check.

## Considered & rejected

- **Keep direct stderr writes.** verified: `store.rs` at 9d65b1e1 writes them with
  `writeln!(stderr)` and no escaping, so `RUST_LOG` cannot filter them. Command warnings sent
  through `Writers` stderr also survive `--quiet` (`src/main.rs` builds `Writers::quiet` with
  the real stderr), but the store has no `Writers`. The operator chose tracing semantics for
  these three diagnostics.
- **Pass `Writers` into the store.** judgment: changes every `Config` write entry point for
  three diagnostics; tracing already reaches stderr with the invocation's filter.
- **Keep exit 3 for lock and directory failures.** judgment: exit 3 directs the user to the
  config content, while the failure is the filesystem's, like the adjacent exit-6 rename.
- **Add an exit code for post-replacement failures.** judgment: a new published code for a
  rare path; the operator chose the existing I/O class plus message guidance.

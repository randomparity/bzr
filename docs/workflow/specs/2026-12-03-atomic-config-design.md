# Atomic config temporary-file ownership

## Problem and scope

Issue #1064 (child of #1006) requests consolidation after verification of private creation,
atomic replacement, sync ordering, process-death recovery and benign orphan cleanup.
The operator approved the campaign implementation scope. #1088 owns diagnostics, #1054
owns the config model and #1063 owns editor drafts; those are excluded.

The store remains the sole owner of config persistence. Its direct callers remain unchanged:
`write_to_disk_at` calls `atomic_write`; locked mutation reloads and validates as before.
Replace the PID/counter creation loop and manual unlink branches with the production
`tempfile =3.27.0` dependency. No public interface, serialized config or dependency changes.
See [ADR 0120](../../adr/0120-config-tempfile-ownership.md).

## Success

1. A temporary file is created in the destination directory, private from creation on Unix.
2. A complete file is synced before replacement; replacement overwrites an existing target
   atomically using the existing `std::fs::rename`. Unix parent-directory sync remains after it.
3. A temp-write, temp-file-sync or rename failure retains the existing target and releases the owned temp
   on ordinary unwinding. The existing error operation/path context stays intact.
4. Abrupt termination after successful temp creation and before replacement leaves the
   previous config intact; an orphan remains named, is initially retained and becomes eligible for existing hour-old
   cleanup. Legacy PID/counter orphans and new random names share the existing prefix/suffix.
5. Fresh siblings and files outside the config prefix plus `.tmp` match remain untouched.
   Cleanup is best effort; this preserves the existing age/match policy.

## Implementation

`write_unique_temp(&Path, &str)` returns `Result<tempfile::TempPath>`. A builder with
`temp_prefix(path)` and `.tmp` suffix uses `make_in(parent, create_new_private)` for
randomized retry and RAII ownership. Retain the existing exclusive `0600` creation callback:
it avoids Windows temporary attributes and preserves std OpenOptions path handling.
After explicit write and file sync, `into_temp_path` closes the handle before replacement,
as the old writer did. `atomic_write` retains std rename and Unix parent sync; the owned
TempPath drops on its fault/rename errors. Remove the PID/counter and custom retry loop.
Keep the prefix, age gate and reaper; both naming generations match. Narrow test-only
faults at the write and file-sync boundaries verify error propagation and owner cleanup.

## Failure model

- Actors and deployments: local operators and cooperating bzr writers on supported local
  Unix (macOS/Linux) and Windows filesystems; existing advisory locking remains unchanged.
- Invariants/assets: credential-bearing config is private from creation on Unix; complete
  old/new replacement and explicit sync ordering; persisted format and Windows paths preserved.
- Accepted failure classes: physical power-cut simulation is unavailable; durability relies on
  OS/filesystem sync. A directory-sync failure is reported after replacement and cannot roll
  back. Windows directory durability remains best effort. Best-effort orphan deletion may
  retain files on I/O errors. Uncooperative directory mutation, network filesystems and manual
  temp deletion are outside this preservation model, as their semantics are not controlled.
- Covered elsewhere: #1088 diagnostics, #1054 model, #1063 editor drafts.

### Threat model

- Boundary inventory: no new/widened entry point; existing operator-selected destination and
  serialized credentials cross into local filesystem temp creation, replacement and cleanup.
- Actor model: trust the local operator's directory and cooperating writers; other local users
  lack access under the existing Unix private-directory policy. Windows inherited ACL policy
  is unchanged. No hostile live-writer or live-secret tests are used.
- Controls: atomic `create_new` with Unix0600, same-directory creation, explicit file sync,
  std rename and Unix directory sync; error context names operations/paths without contents.
  Orphan cleanup retains its existing prefix+suffix and one-hour age gate.
- Out of scope: hostile directory owners/manual temp substitution and network filesystem
  guarantees; #1088 owns diagnostic redesign and Windows ACL changes are not authorized.

## Validation

Before replacement, run existing config persistence tests and new controlled subprocess
termination/private-file tests against the original implementation. Run the same cases
after consolidation. Demonstrate test sensitivity by an isolated pre-persist/cleanup mutation,
then restore and rerun. Existing failure injection verifies rollback; a portable rename-into-directory case
checks error context and immediate owned-temp cleanup. Existing orphan-age/prefix tests protect cleanup compatibility.
New sibling store tests verify direct temporary permissions and crash recovery with the test
binary as an exact child-only process. A marker file and 30-second deadline bound readiness;
the parent kills and reaps the child while its temp owner remains live. A reader holding an old file descriptor on Unix remains on the old
complete inode while a fresh open gets the new bytes. The existing Windows CI job must list and execute the named portable store tests,
including overwrite, failed replacement, process death and an unprefixed long-path case; local Windows execution is
reported separately rather than inferred from compilation.

Simulated write/file-sync errors must propagate before replacement and clean the temp.
A bypass-sync mutation must fail the injected sync-error test; source review checks the real
`sync_all` call and order. Real power loss is not claimed.

Run `make lint`, full `make test`, and `make functional-test` against real Bugzilla before PR
creation; record exact commit and result. Local proof is macOS arm64; Linux/Windows runtime
coverage is stated only if actually run. No new CLI behavior or output is introduced.

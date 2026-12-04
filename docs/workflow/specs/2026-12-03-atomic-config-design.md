# Path-preserving atomic config cleanup

## Problem and scope

Issue #1064 (child of #1006) asks for simpler config temporary-file handling after
verification of permissions, replacement, syncing, process death and orphan cleanup.
The operator selected “Design a path-preserving replacement”, then “Implement the single
cleanup guard”. Preserve the allocator: the pinned tempfile APIs absolutize relative paths,
and their default random field can exceed a previously valid filename component.

The store remains the sole persistence owner. Its callers and serialized config are unchanged.
#1088 owns diagnostic policy, #1054 the config model and #1063 editor drafts. No new dependency,
public interface, syscall layer, cwd mutation, fallback or naming format is introduced.
See [ADR 0120](../../adr/0120-config-tempfile-ownership.md).

## Success

1. Retain the original relative operands, PID/counter naming, 16-attempt collision policy,
   exclusive creation and Unix 0600 mode. Previously supported PATH_MAX/NAME_MAX cases remain
   usable; the original allocator still defines which filenames fit.
2. A complete file is synced and closed before std rename. Unix parent sync follows replacement.
3. A single private cleanup guard attempts to unlink only its owned sibling on ordinary pre-rename errors.
   Disarm only after successful rename. Preserve the original operation/path context and
   error classes, including exhausted collisions as config/exit 3.
4. Termination after temp creation but before rename leaves the old target and a named orphan.
   Retain fresh siblings and the existing hour-old, prefix-plus-`.tmp` cleanup rule.
5. Keep test subprocess workers isolated from ordinary discovery, with exact ignored-worker
   selection and bounded readiness. Work only in parent-created disposable directories.

## Implementation

`write_unique_temp(&Path, &str) -> Result<ConfigTempPath>` uses the original candidate generator,
retry loop and private-open helper. `ConfigTempPath` contains the unmodified `PathBuf` and a
cleanup-on-drop boolean. Its Drop attempts unlink when still armed. It owns no file handle.
Write and file-sync errors pass through the existing contextual mapping; returning the guard
closes the function-local file before its caller can rename. Error cleanup retains the original
platform behavior. `atomic_write` renames `guard.path`, disarms after success, then syncs the
Unix directory. The test post-temp seam and narrow write/file-sync faults remain.

No library path wrapper is used: the guard must preserve the relative spelling without a cwd
lookup. Keep the reaper and prefix unchanged. Minimal cfg guards remove existing Windows
unused-helper warnings without changing notice text or behavior.

## Failure model

- Actors and deployments: local operators and cooperating bzr writers on supported local
  macOS/Linux and Windows filesystems; existing advisory locking remains unchanged.
- Invariants/assets: credential-bearing config, private Unix creation, complete replacement,
  explicit sync order, persisted format and previously supported path operands/basenames.
- Accepted failures: physical power-cut simulation is unavailable; durability relies on OS
  and filesystem sync. Directory-sync failure can follow visible replacement and cannot roll
  back. Windows directory durability and orphan deletion remain best effort. Network
  filesystems and uncooperative directory mutation are outside this preservation model.
- Covered elsewhere: #1088 diagnostics, #1054 model, #1063 editor drafts.

### Threat model

- Boundaries: existing operator-selected destination and serialized credentials enter local
  temp creation, replacement and cleanup. No new entry point or wider permission is added.
- Actors: assume an operator-controlled parent. The store hardens newly created Unix
  directories and warns about broad existing permissions; it does not enforce parent privacy.
  Windows inherited ACL policy is unchanged. Tests use no live secrets or hostile writers.
- Controls: unchanged atomic create_new/Unix 0600, bounded retries, file sync, close-before-
  rename, std rename and Unix directory sync. Errors name operations/paths, not contents.
  Existing prefix/suffix plus one-hour age gate bounds orphan eligibility.
- Out of scope: hostile directory owners/manual substitution, network filesystem guarantees,
  diagnostic redesign and Windows ACL changes; these are not needed for this ownership change.

## Validation

Original-writer characterization passed on macOS arm64, native Linux aarch64 and native Windows
x86_64 (six Windows store tests; arm64 separately cross-checked). The original real Bugzilla
5.0.6 run 637 passed, 0 failed, 5 skipped. Preserve that evidence and the draft characterization PR.

The blocked library candidate's actual CLI failed a controlled macOS relative target of 1,006
bytes when its absolute temp became 1,052 bytes. The original exclusive-create/write/fsync/rename/
parent-fsync sequence succeeded on that fixture. A native Linux PID1 control also reproduced
old 254-byte versus new 257-byte components at NAME_MAX 255. These controls motivate regression
cases; they do not authorize a path compatibility break.

Add subprocess regression cases for a usable relative path whose absolute temp would overflow,
and a basename whose first original candidate reaches NAME_MAX. Use target limits from the
actual POSIX getconf tool where applicable; Windows exercises its existing long-path and basename
cases. Verify ordinary broad/ignored discovery cannot activate workers with inherited fixture env.
Existing/new cases cover private creation, complete replacement, held old Unix descriptors,
real failed rename cleanup, simulated write/sync failure, killed-writer recovery and error classes.
Deliberate truncate, permission, cleanup, age-gate and skipped-sync-boundary mutations must fail
relevant cases; source review verifies the actual sync_all calls. Do not claim hardware power-loss
proof. Run make lint, focused config/lock integration, full mandatory push tests and the current
real functional harness against the tested commit; require native Windows post-change results.

# 0120 — Preserve config paths with one cleanup owner

## Status

Accepted (2026-12-03), operator decision “Implement the single cleanup guard” for #1064.

## Context

Config persistence uses private sibling creation, explicit sync and atomic std rename.
Replacing its allocator with the existing tempfile 3.27 dependency changes path behavior:
that library resolves relative names against cwd and uses a six-character random field.
The operator requires preserving previously supported relative paths and basenames.

## Decision

Retain the existing PID/counter allocator,16-attempt exclusive-create loop, Unix 0600 mode,
std rename, syncing and age-gated reaper. Replace repeated ordinary-error unlink branches
with one private guard containing the original PathBuf and cleanup-on-drop state. Returning
it closes the writer's file; disarm only after successful rename. Do not canonicalize paths,
change cwd, introduce a second path implementation or add a dependency.

## Consequences

Cleanup has one owner while path operands and naming limits stay unchanged. The allocator
and directory scan remain intentional store responsibilities. A killed process can leave
an orphan; a post-rename directory-sync error can leave the new file visible. Windows
crash durability remains best effort. Diagnostic and persisted-data policy do not change.

## Considered & rejected

- Use tempfile Builder/TempPath. verified: its 3.27 source util.rs:29–36 and file/mod.rs358–382
  absolutize relative operands (https://docs.rs/tempfile/3.27.0/src/tempfile/util.rs.html).
  Controls: getconf PATH_MAX . returned 1024 on macOS arm64; getconf NAME_MAX . returned 255
  on native Linux aarch64. A controlled macOS fixture's 1,006-byte relative target and
  original create/write/fsync/rename/parent-sync succeeded; candidate 42f5c62d's 1,052-byte
  absolute temp failed with exit 6/ENAMETOOLONG. Native Linux PID1 creation also succeeded
  for the original 254-byte component and failed for the new 257-byte component (NAME_MAX 255).
- Canonicalize or add a relative-path fallback. judgment: changes operand semantics or
  duplicates the implementation; the operator selected a single path-preserving owner.
- Keep repeated manual unlink branches. judgment: ownership handles early-return cleanup
  once, while preserving the proven creation and replacement operations.
- Delete orphan cleanup. verified: abrupt process termination bypasses destructors; original
  characterization killed a child after temp sync and observed a named orphan on all three OSes.

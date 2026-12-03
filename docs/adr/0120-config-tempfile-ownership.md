# 0120 — Own config temporary files with tempfile

## Status

Accepted (2026-12-03), within operator-approved issue #1064 scope.

## Context

The config store hand-rolls unique creation, cleanup and replacement although tempfile
3.27.0 is already a production dependency. Config contains credentials, and replacement
must retain private creation, explicit syncing and recovery after process termination.

## Decision

Use `Builder::make_in` with the existing exclusive private-creation callback and a
`TempPath` owner. Explicitly sync contents, close the handle and retain std rename plus
Unix directory sync. Use the existing config prefix and
`.tmp` suffix so the existing hour-old orphan sweep handles both naming generations.
Keep the age-gated sweep: destructor cleanup covers ordinary failures but not killed writers.
Keep the config format, locking, diagnostics and platform permission policy unchanged.

## Consequences

Random naming/retry and graceful cleanup belong to the existing dependency. The store still owns
sync ordering and benign crash-orphan policy. Directory-sync failure after rename reports
an error although the new file may already be visible. Windows directory durability remains
best effort. Directory-scanning cost and the existing broad prefix/suffix policy remain.

## Considered & rejected

- Keep the custom PID/counter loop. judgment: duplicates creation and ownership already
  supplied by the existing dependency without improving the preservation contract.
- Delete orphan cleanup. verified: tempfile 3.27.0 `NamedTempFile` resource-leaking docs
  state that process termination without running destructors leaves named files behind.
  Source: https://docs.rs/tempfile/3.27.0/tempfile/struct.NamedTempFile.html#resource-leaking
- Replace std rename with tempfile persist. verified: installed tempfile3.27 source
  `file/imp/windows.rs:92–110` uses raw Win32 paths, while Rust1.89 std rename converts
  long paths (`sys/fs/mod.rs`, `sys/path/windows.rs`). Source comparison by independent
  design review on macOS; native behavior must be checked in the Windows fixture. Retaining
  std rename avoids changing that contract or Windows temporary attributes.
- Rely on persist for durability. verified: tempfile 3.27.0 `persist` docs explicitly say
  neither contents nor directory are synchronized.
  Source: https://docs.rs/tempfile/3.27.0/tempfile/struct.NamedTempFile.html#method.persist
- Add a new orphan registry or platform durability API. judgment: exceeds the requested
  consolidation and introduces additional persistence policy.

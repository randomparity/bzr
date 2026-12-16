# Config persistence injection seam (#1195)

## Problem and scope

The store tests currently inject faults through branches embedded in production write,
sync, and replacement functions. #1195 requires a private seam while ADR0120 already
records why the original PID/counter allocator stays. ADR0142 governs diagnostics.
The frozen charter is issue #1195 WORK:SCOPE q1195-45085380. Exclusions are empty,
narrowed from issue: none, approved by the operator on 2026-12-16.

## Design

Keep allocation, path spelling, permissions, cleanup ownership and stale-temp recovery
in store.rs. Add a private operations trait for writing a file, syncing a file,
replacing a path and syncing an opened parent directory. Its filesystem implementation
uses the current std operations. Shared atomic-write and unique-temp helpers receive
an operations reference; error mapping and guard disarming remain in those helpers.
The parent helper still opens the directory itself and preserves ADR0142 errors.

Tests implement the same operations interface and delegate successful operations to
the filesystem. Production selects the filesystem implementation at module scope;
test builds select an adapter at module scope, preserving existing higher-level test
callers of set_fail_after_temp without inserting test branches into persistence functions.
The adapter maps that existing switch to a failed replacement; the legacy injected
error text remains so existing callers retain their assertions. Lower-level tests can
pass an explicit faulting adapter with write, sync, rename and parent-sync failures.
The unrelated lock fault seam and lock behavior stay unchanged.

A closure bundle would repeat signatures at call sites; a broad filesystem abstraction
would absorb allocation and reaping unnecessarily. A private operations trait keeps
one shared orchestration and a narrow seam. No new public interface or ADR is needed.

## Success

- The write, file-sync, replacement and parent-sync orchestration contains no test branches.
- Write and file-sync errors preserve old target bytes and remove the temporary sibling.
- Replacement failure preserves old bytes and cleans the sibling after syncing it.
- Unix parent-sync failure reports exit 6 and already-replaced guidance, with new bytes visible.
- Normal operations retain exclusive private creation, close-before-rename, naming and
  relative-path behavior (ADR0120), and directory durability (ADR0142).

## Failure model

- Actors and deployments: local CLI operators and CI tests on the project's supported
  Unix and Windows targets; filesystem operations may fail at each persistence stage.
- Invariants and assets: config bytes including credentials; private temp mode; old-or-new
  replacement; temporary cleanup; error classification and post-replacement guidance.
- Accepted failure classes: abrupt process death bypasses destructors (existing age-gated
  recovery); non-Unix crash durability remains best effort under ADR0120.
- Covered elsewhere: advisory locking and validation remain owned by their existing store
  paths and tests; hostile shared-directory races are unchanged by this internal seam.

## Threat model

- Boundaries: no added or widened external boundary; existing operator-selected path and
  credential-bearing serialized bytes cross the filesystem boundary.
- Actors: trust the local operator and existing filesystem ownership; other local users
  must not gain access through changed temp permissions.
- Controls: retain create_new, Unix 0600 and same-directory rename; keep diagnostics and
  cleanup ordering unchanged. Injection is private, with no CLI/config/environment switch.
- Out of scope: new defenses against malicious directory replacement; unchanged existing policy.

## Validation

Focused store tests exercise explicit injected write, sync, replacement and Unix parent-sync
errors and real successful replacement. Keep existing path-length, relative-path, cleanup,
process-death, collision and private-mode characterization. Add an operation-order assertion
so missing durability operations cannot silently pass. Deliberately bypass sync and observe
that test fail, then restore. Higher-level rollback tests must still reach the adapter.
Run focused tests, make lint, make check-commit before commit and the pre-push full suite on
the clean final candidate. Run make functional-test against real Bugzilla before PR creation.
No user-facing behavior changes, so no new functional phase is required.

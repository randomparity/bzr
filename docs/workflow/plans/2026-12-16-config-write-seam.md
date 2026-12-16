# Config persistence injection seam implementation plan (#1195)

Expected implementation size: 160–250 changed lines, based on the private store operations
interface, orchestration changes, adapter and failure/order tests. Full-spec denominator:
250 changed lines (M), from live #1195 write/sync and replacement failure seams.

## Task 1: private seam and failure coverage

Files: src/config/store.rs and src/config/store_tests.rs.
Add a private operations interface and filesystem implementation; pass operations through
atomic_write, write_unique_temp and fsync_parent_dir helpers. Select the adapter at module
scope for test builds, with the filesystem implementation selected in non-test builds.
Remove write/sync/parent-sync test branches and the atomic_write rollback branch. Keep
set_fail_after_temp available solely as a test adapter control. Keep lock hooks unchanged.
Implement explicit fault adapters for write/sync/rename/parent-sync using real files on
successful steps. Assert old/new content, cleanup, error class/context and operation order.

focused-test: make test-one T=config::store::tests
Behavior: write, sync and replacement failure rollback, post-replacement durability,
normal ordering, existing allocator/path/private-mode tests.
Task evidence: the new order test must fail when file sync is deliberately bypassed; restore
before continuing. A missing helper signature should fail compilation, then tests must pass.

## Task 2: integration and review

focused-test: make test-one T=failed_write_leaves_previous_config_intact
focused-test: make test-one T=pre_replace_failure
Behavior: existing higher-level rollback callers still exercise replacement failure.
Run make lint and make check-commit. Review the diff for unnecessary abstraction, preserved
close-before-rename and cleanup disarm only after successful rename. Run independent branch
and security review against the frozen failure model, then simplify without changing policy.
Run make functional-test before opening the PR; production behavior is unchanged, so retain
the existing config functional phases. Push hooks own the final clean-candidate full suite.

## Completion

Open a Closes #1195 PR, publish verified exact-head review, wait for green checks and
CLEAN/MERGEABLE, record the trusted MERGE-READY handshake and stop without merge/cleanup.

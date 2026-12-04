# Restore EDITOR after editor fixtures

Issue #1135 covers the three editor launch tests and the bug-create editor flow
test. Each already holds ENV_LOCK, as required by ADR-0002. Each currently saves
EDITOR as a String and restores it manually.

Introduce a crate-private, unit-test-only guard in test_helpers. Its constructor
borrows the caller's ENV_LOCK guard, saves EDITOR with var_os, and installs the
requested fixture value. Drop restores the saved native string or removes EDITOR
when it was absent. Binding the borrow to the restoration guard keeps the lock alive
through cleanup. The three fake-script fixtures install their scripts before the guard so restoration
precedes directory cleanup. The missing-editor fixture keeps its nonexistent path.

Exercise restoration from absent and present values, including Unix non-Unicode
bytes, on normal return and in a controlled caught unwind. An outer fixture
restores the invoking process's EDITOR on exit. Re-run the existing launch and
bug-create tests, including their native Windows scripts. Production editor
selection, subprocess execution, and the existing lock policy stay as implemented.

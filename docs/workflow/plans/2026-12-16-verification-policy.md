# Verification guidance plan — #1193

Base: main. Branch: feat/verification-policy-1193.
Expected implementation size: 35–65 changed lines (S) — timing table and bounded policy paragraph.

## Task 1: Refresh guidance
Files: modify AGENTS.md; preserve CLAUDE.md symlink; no executable code or harness edits.
Interfaces: consumes existing Makefile test recipes; downstream readers follow AGENTS.md
through either instruction entry point. No signatures, new interfaces or caller migration.
Verification inventory:
- Timing observations and timeout advice — Mode: task-test-not-applicable. These are observed
  wall-clock values and human budgeting guidance without an executable consumer; verify using
  actual successful commands and /usr/bin/time -p real values, not text assertions.
- Functional exemption — Mode: task-test-not-applicable. Human diff-classification policy has
  no executable consumer; inspect wording against approved edit classes and unchanged binary
  and harness conditions, including embedded payload protection.
Steps:
1. Run make setup, then warm the existing test artifacts. Sequentially measure
   cargo test --features test-helpers, make test, make test-verbose, make test-fast,
   make test-one T=bug_list_returns_bugs with /usr/bin/time -p. Each must exit 0.
2. Replace the five rows with actual real values, observed date, host class, Rust version,
   and honest scope counts. State that cold builds and contention require extra budget.
3. Add the bounded exemption and retain existing requirements for other changes.
4. Run make lint, make check-commit, make functional-test; expect exit 0.
5. Review diff and commit. The clean final push hook runs make test and must exit 0.
Acceptance: spec Success criteria satisfied; no generated payload or harness changes.
Rollback: revert the documentation commit; no data migration or runtime state cleanup.

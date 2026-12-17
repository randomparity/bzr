# Structured startup errors implementation plan

Expected implementation size: 350–750 added/deleted lines, including tests,
functional coverage and required documentation; production changes about 100–180.
The original 350–650 estimate omitted the full native-argument and default-logging
regression coverage exposed by review. The required implementation reached 652
lines after Decision 54; this forecast correction retains the same scope and
fixed M denominator 250, without reducing coverage to meet the old estimate.

## Global constraints

Authority: #1328 WORK:SCOPE comment 7815037180, token q1328-3fd281af.
Spec: ../specs/2026-12-17-structured-startup-errors-design.md.
BASE_BRANCH main, initial base 011532581400ef645208299b19da71875fb68ae6.
Branch feat/structured-startup-errors-1328, external worktree. Full-spec;
M denominator250 from live issue/main/skills assessment; no deferrals.
Keep library types and exits; no ADR index edits. Use Rust1.89.0, current-thread
runtime, Writers/error sinks. TMPDIR and podman endpoint use assigned reservation.

## One coupled Cast unit

Startup parsing, format fallback, shared rendering and scope guidance meet in
the same machine-stderr contract; implement directly as one unit.

1. Establish prepared-worktree baseline with make setup, host capture and
   make check-commit. Existing detached result lacks reusable host fingerprint.
2. Add process integration regression cases in tests/integration.rs for the
   three paths; run make test-one T=structured_startup_errors and observe real
   failures before production changes. Include expected type/exit, empty stdout,
   one JSON document and envelope keys. BZR_OUTPUT, BZR_TIMEOUT and RUST_LOG must
   be isolated. Add opt-in progress/independent-warning cases asserting one error
   envelope after filtering the retained diagnostics.
3. In src/main.rs introduce pure fallback-format resolution and startup error
   handling, replacing parse/exit and extending #1334 validation. Preserve
   clap help/version and table printing. Share JSON envelope serialization with
   dispatch formatter; preserve existing tracing policy. Add sibling tests for
   failed parsing precedence including equals, --, and terminal modes.
4. In src/commands/skills.rs pass selected format to scope guidance boundary,
   suppressing examples in machine modes while preserving table and no install.
5. Update schemas/error.json descriptive usage contract, docs/bzr-cli.md and
   directly affected bundled agent caveats; no schema shape expansion needed.
6. Extend tests/functional/phases/18-completion-schema.sh with usage, invalid-env,
   missing-scope, precedence and global-conflict error-envelope checks, including
   credentialless execution. Use existing helper sinks and stable semantic IDs.
7. Run focused tests green, existing related tests, make lint, make skills-test,
   assembled make check-commit and make functional-test-all release harness.
   Validate new scanner tests bite through controlled behavior mutation/restoration.
   Review diff and commit logical change after green guards.

## Verification inventory

- focused-test: binary usage/format/scope contract, tests/integration.rs
  structured_startup_errors. Expected red: parse failures emit non-JSON and scope
  writes Examples before JSON. Green command make test-one T=structured_startup_errors.
- focused-test: raw fallback precedence and help/version/table preservation,
  src/main_tests.rs plus process integration cases. Expected red: old startup
  paths bypass formatting; controlled fallback mutation fails the unit matrix.
  Green command make test-one T=startup and existing main tests.
- focused-test: skills guidance/no installation, src/commands/skills_tests.rs and
  process test. Expected red: machine stderr contains Examples; green command
  make test-one T=scope plus structured_startup_errors.
- focused-test: published error envelope contract, process JSON assertions and
  functional jq checks against required/properties contract from schema error;
  expected red: schema-invalid/plain preamble; green commands focused process
  tests and make functional-test-all (all supported versions).
- task-test-not-applicable: prose-only ADR/spec/plan/CLI and skill caveat wording;
  no prose snapshot test. Existing skills lint/drift guard validates packaging.

## Rollback and completion

Restore only deliberate mutation edits before gates; temporary test roots own
and clean their state. Revert this branch's commits if rollback is needed.
Do not remove the worktree or merge. Complete independent design review, scope
audit, branch trial-loop/security/dispel and delivery/CI/handoff per quest.

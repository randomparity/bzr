# Bundled skill inventory implementation plan

Expected implementation size: 650–900 changed lines.

Scope: #1443 [frozen charter](https://github.com/randomparity/bzr/issues/1443#issuecomment-8001826995).
Spec: [bundled inventory](../specs/2026-12-23-bundled-skills-list-design.md).
ADR: [0252](../../adr/0252-bundled-skills-list.md).
Branch feat/bundled-skills-list-1443; BASE_BRANCH main31509078a82eca0476d3ba23435f3f2258901418.
Full-spec, M denominator250; iterating review. Keep five-pass cumulative budget
and strict decline rule; final checkpoint1000 lines. No open deferrals.

## Execution and prerequisites

One tightly coupled Cast unit, implemented directly. Complete design review and
scope audit first. No installer/reader code or dependencies change.
Use pinned Rust/Cargo1.89.0, rustfmt/clippy, make, Python3, Bash, jq, shellcheck,
shfmt and existing project setup/hooks. Private tool setup is recorded outside git.
No real credentials/keychain. Run long operations once and collect original handles.

## Task 1: Embedded-only collector (C1–C3)

Files: new src/skills/inventory.rs and inventory_tests.rs; src/skills/mod.rs;
result record in src/output/resources/skills.rs. Approximately200–260 changed lines.
Read current embedded files directly. Sort names/files; locate the entrypoint;
validate canonical metadata and produce contextual DataIntegrity errors.
Use existing sha2 framing exactly as the spec states. No filesystem abstractions.
Verification: focused-test `make test-one T=skills::inventory`.
Expected red: missing inventory module/API; then a controlled framing/order/metadata
violation fails the corresponding fixture. Include hard-coded independent hash
vectors and malformed input cases. Restore before the green run.

## Task 2: CLI, writers and schema (C4–C5)

Files: src/cli/{skills,mod,skills_tests}.rs; src/commands/{skills,skills_tests,schema,schema_tests}.rs;
src/output/resources/{skills,skills_tests}.rs; src/output/mod.rs; schemas/skills-list.json.
Approximately180–230 changed lines. Bare enum list arm; existing install arm unchanged.
Use existing output helpers for array envelope/NDJSON and the five-column table.
Register the bare record schema, closed fields, SHA256 pattern and commit fallback.
Teach both existing schema-test helpers exactly the new digest/commit patterns;
preserve rejection of unsupported patterns. Validate valid/invalid digest and commit
forms (unknown or at least8 hex); source_version allows package prereleases.
Extend existing installer/resolver injection to action selection; list assertions
require zero installer/home/current-dir calls, including discarded resolver results.
Advance schema4.0.10 to4.0.11. No new ListArgs or scope selectors.
Verification: focused-test `make test-one T=skills`, `make test-one T=skill_inventory_schema`,
`make test-one T=every_schema_is_wellformed_and_named_draft_2020_12`.
Expected red: list parse fails and new records/schema are absent; controlled missing
field, unknown-commit rejection, or NDJSON-envelope injection fails assertions.

## Task 3: User path and required companions (C1–C5)

Files: tests/integration.rs; tests/functional/phases/18c-skills-install.sh;
docs/bzr-cli.md; README.md; content/skills/bzr-reference/reference/{commands.yml,commands.md,json-recipes.md};
tests/functional/phases/{08-bugs.sh,08e-bugs-restricted-access.sh,18a-json-envelope.sh,18d-dependency-analysis.sh}.
Approximately270–410 changed lines. Keep changes outside the new tests to targeted
inventory/help and schema-version references. No checker-policy relaxation.
Verification: focused-test `make test-one T=skills_list` exercises real binary from
isolated temp roots with invalid home, malformed preserved config and unreachable
server; compare independent Python current-payload hash calculation and no writes.
Expected red: missing subcommand; controlled installer/config coupling or digest
change fails the process contract. Each temp fixture is automatically cleaned.
Functional-test additions use stable semantic IDs and existing credentialless
harness helpers; all formats and published schema get assertions.
Task-test-not-applicable: prose examples/ADR have no executable reader of wording;
verify commands through binary tests and required skills drift checks instead.

## Assemble, review and deliver

Run make check-commit, make lint and make skills-test sequentially; record first
real outcomes and durations. Precommit hooks run canonical existing guards.
After native green, build committed release and run the coordinated private
Bugzilla5.0/5.2/5.3 matrix sequentially; verify binary digest/HEAD and container cleanup.
No PR until required functional results and independent reviews are green.
Measure added+deleted implementation lines excluding design records and compare
against1000. Overrun stops for root, never conceal tests or rewrite the denominator.
Archive this reviewed plan in private .agent/sdd, remove its tracked path after Forge,
and check that durable docs have no dangling plan links. The committed plan history
preserves the full reviewed design. Spec/ADR remain durable.
Use fresh strongest permitted deep reviews, then security scan because the change
adds a CLI entrypoint. Re-review authored fixes under the existing cumulative cap.
Dispel simplification follows; edits require exact-candidate branch re-review.
Deliver only the reviewed green candidate, verify claim before writes, await CI and
mergeability, publish verified review and author handoff. No merge or worktree cleanup.
Rollback before publication uses restore of this run's files; after publication use
new corrective commits, never force push or rewrite pushed history.

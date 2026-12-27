# Reuse isolated JSON contexts in bug tests

## Problem

Bug command tests repeat the defaults already in `src/test_helpers.rs::json_context`.
This makes the action and the assertions harder to see (#1541).

## Scope

Expose the existing helper as `pub(crate)` and import it by name in bug test siblings.
It already builds a fresh JSON context with default server and API selection and
copies the explicit test path (ADR-0002). No ownership change is needed. A new
execution wrapper would hide the entry point and writers.

Replace the inline context argument in equivalent calls only. At `671fbb56` the
ast-grep pattern for `crate::commands::bug::execute` with adjacent action, context and writer
finds 131 such calls. Include the commented argument in `my_tests.rs`, two relative
bug calls and four template saves in bug creation tests with the same defaults.
Keep separately built contexts and extra options intact.

### Failure model

- Actors and deployments — local and CI Rust tests, including parallel runs.
- Invariants and assets at stake — isolated config, request and output checks, case identity.
- Accepted failure classes — none.
- Covered elsewhere — real server response behavior belongs to the functional suite.

## Success

Reduce test lines including helper edits. Keep cases separate with the same names,
platform gates, actions, entry points, config paths, formats, options, matchers,
counts, captured writers, stdout, stderr and error assertions (#1541).

## Validation

- Mode: focused-test. For config isolation and JSON output, run
  `make test-one T=bug_list_returns_bugs` for `src/commands/bug/list_tests.rs`.
  On base and candidate, substitute a missing sibling config at the
  context (success assertion fails), then table output (JSON parsing fails).
  Restore each fault and require green. Report both detected faults with the same
  failing test on both sides.
- Mode: focused-test. For case preservation, compare the 138 calls by file and enclosing
  function before and after substitution. A dropped call or changed argument
  fails the comparison. Check the diff for unchanged fixtures and assertions.
  Run `make test-one T=commands::bug::` and report the mapping and net lines.
- Run `cargo llvm-cov --locked --workspace --all-features --lcov` with separate
  output files on base and candidate on the same platform and toolchain.
  Require zero lost production file and line pairs with positive hits.
  Require green `make lint`, `make test` and `make functional-test`.

# CLI parser rejection tests (#1546)

## Problem

Twenty-two CLI test modules repeat `parse_error_kind`. Ten set-server tests obscure
the conflicting options by repeating the same six arguments.

## Scope

Move the helper to a private test-only module under `src/cli`. Replace each of the
22 definitions with an import, including the nested bug tests. Keep the slice
interface and `Cli::try_parse_from`. Leave the root parser tests untouched.
In `config_tests.rs`, use one local table of ordered argument suffixes for the
ten conflicts at base lines 219–394. Keep help, diagnostic and other cases separate.

### Failure model

- Developers and CI run parser tests with synthetic arguments.
- The exact inputs, rejection kinds and ability to identify a failing case matter.
- A failed assertion may stop the table at its first bad row. The printed input
  identifies the fault and the remaining rows run after repair.
- Existing command and functional tests cover behavior beyond parsing.

## Success

For #1546, preserve argument order, values and expected error kinds. Each table row
requires `ArgumentConflict`. Show its input on unexpected acceptance or wrong kind.
Keep #1540’s configuration isolation (ADR-0002), platform gates, CI-selected names,
formats, request matchers and counts, stream and error assertions. Keep production,
dependencies, toolchain, CI policy and functional tests unchanged.

## Validation

- Mode: focused-test. Require one helper definition under `src/cli` with
  `test "$(git grep -h 'fn parse_error_kind(' -- src/cli | wc -l)" -eq 1`.
  Expect 22 before consolidation. Check the test gate and 22 imports in the diff.
- Mode: focused-test. On base and head, temporarily remove both conflict declarations
  between set-server pin-clear and email, then separately restrict the email values.
  Expect the corresponding `config_tests.rs` case to fail on acceptance and on the
  wrong error kind. Check both failures name the input on head. Restore each fault.
  Require `make test-one T=cli::` to pass and compare the ten expanded rows with base.
- Map removed cases and fault detections to surviving tests. Require nonempty detections
  with no losses. Report net lines including helpers. Compare production hits from
  `cargo llvm-cov --locked --workspace --all-features --lcov` on both revisions on the
  same platform and toolchain. Require no losses. Run `make lint`, `make test` and
  `make functional-test`.

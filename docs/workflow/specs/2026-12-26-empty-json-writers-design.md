# Empty JSON list writers (#1548)

## Problem

Six tests serialize empty vectors directly. A broken bzr envelope can still pass them.

## Scope

Keep separate writer tests in the attachment, bug, comment, field, product and user test
modules under `src/output/resources`. Remove the five redundant vector checks. Convert
`write_products_json_empty` to capture `write_products` with JSON and no projection.
Reuse `json_envelope_data` to check the schema version and compare its result with `[]`.
No ownership, caller, production, dependency, CI or functional harness changes.

### Failure model

- Actors and deployments include developers and CI running Rust tests.
- Invariants include a versioned envelope with an empty array in `data` for each writer.
- Accepted failure classes are none.
- Existing format tests cover distinct table and NDJSON behavior.

## Success

Keep the five `json_empty_renders_empty_array` checks and cover products. Preserve distinct
cases, isolation (ADR-0002), request expectations, stream and error checks, gates and CI names.

## Validation

- Mode: focused-test. Change empty envelope data to null temporarily on base and head.
  Expect the five retained checks to fail on both and the product check to fail on head.
  Restore each fault and require six passes with
  `make test-one T='--lib -- json_empty_renders_empty_array write_products_json_empty'`.
- Map removals to retained cases, audit the diff for preservation and count net test lines
  including helpers. Require zero lost production line hits on the same platform and toolchain
  with `cargo llvm-cov --locked --workspace --all-features --lcov` on both revisions.
  Run `make lint`, `make test` and `make functional-test`.

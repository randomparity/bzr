# Exercise registered schema constraints (#1267)

## Problem

The output walker skips conditional constraints. An external bug preview with two
IDs passes even though the schema permits exactly one.

## Scope

Extend the existing Rust test walker in `src/commands/schema_tests.rs`.
No ownership transition, runtime change or dependency is needed. Keep the closed
object drift checks and evaluate constraints on serialized samples. Replace the
structural conditional assertion with checks against the registered dry-run schema.

Combine sibling assertions, including references and alternatives. Check every
allOf member, select then or else by matching if, and permit an absent branch.
Apply inclusive item bounds only to arrays. Check the published version pattern
and reuse the date validator. Inspect every registered schema independently of
sample selection, including definitions and nested branches. Distinguish schema
keywords from property names, annotations and literal data.

### Failure model

- Actors and deployments include local developers and CI running tests.
- Invariants and assets include detecting drift without rejecting valid output.
- Accepted failure classes include unsupported schema extensions stopping tests
  because maintainers must add support before publishing them.
- Covered elsewhere includes production output corrections under #1266.

## Success

Valid fixtures pass. Violations fail even alongside another passing assertion.
Unknown keywords identify the offending schema and keyword even in unused branches.

## Validation

Run `make test-one T=commands::schema` before and after each correction.

- Mode: focused-test — composition and bounds. Walker cases initially accept a failing
  conjunct, wrong conditional arm value and out-of-range lengths. Check both arms,
  optional branches, sibling assertions, inclusive limits and non-arrays.
- Mode: focused-test — registered output. Mutated external bug previews initially pass
  with bad IDs, action updated or invalid changes. Check real previews and
  unrelated resource behavior.
- Mode: focused-test — strings. Invalid dates and versions initially pass. Check valid
  and invalid examples against the published constraints.
- Mode: focused-test — inventory. Inject an unsupported keyword into an unused branch.
  Initially no failure occurs. Require a diagnostic and a clean registry traversal.

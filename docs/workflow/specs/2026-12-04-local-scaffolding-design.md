# Remove redundant local scaffolding

## Problem

Issue #1069 identifies a credential forwarding alias, a single-use registry macro,
and a clone fixture note that predates current `platform` support.

## Scope

Call `register_active_credential` directly from `resolve_optional_api_key` and
delete the crate-private alias. The same function still owns registration, and
the resolver still calls it after successfully resolving a key. Use explicit
name and `include_str!` pairs in `SCHEMAS`, preserving its type, visibility,
order, and entries. Remove the obsolete clone comment and keep the fixture and
its assertion.

Keeping the macro would preserve its compile-time name/path coupling but leave
the indirection from #1069. Generating the registry would introduce build-time
discovery. Explicit pairs keep the published inventory visible in source and
allow typed compile-time file inclusion. A CLI test checks name-to-file pairing.

### Failure model

- Actors and deployments
  - CLI users and library consumers on supported targets, and repository CI.
- Invariants and assets at stake
  - Successfully resolved keys remain registered at the same point for
    diagnostic redaction. Published schemas retain sorted names and exact bytes.
  - The clone dry-run fixture still tests the `platform` field.
- Accepted failure classes
  - A missing included file fails compilation.
- Covered elsewhere
  - Redaction lifetime (#1077), schema validation and semantics (#1072), and
    named-schema framing (#1073, resolved).

## Success

The obsolete alias, macro and comment are gone. Credential resolution, the
40 schema names and bodies present at design time, and clone behavior are
equivalent to the baseline.

## Validation

- focused-test: `resolve_api_key_from_environment` checks that the existing
  resolver still registers the returned key for redaction.
- focused-test: In a clean checkout, compare the credentialless schema list
  with the sorted filename stems of the on-disk JSON files in `schemas/`.
  Each named response must equal its file bytes.
- focused-test: `bug_clone_dry_run_reads_source_but_creates_nothing` already
  asserts `platform` is carried into the clone payload.
- task-test-not-applicable: Deletion of the alias, macro and comment is verified
  by source search since the symbols and note are internal.
- Run the default real Bugzilla functional suite, including schema and clone.

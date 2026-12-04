# Mutation result ownership

## Problem

The shared output module mixes resource-specific responses with shared mutation writers.

## Scope

Move the output payloads specific to one resource into its crate-private output module.
The group module owns membership changes, attachment owns uploads and downloads,
comment owns tag updates and searches, and config owns server configuration changes.
The bug module owns batch updates, creation failures and multi-bug views.
The shared result module retains count, action, resource, dry-run and writer primitives.

Both the current result module and the destination resource modules have crate visibility,
including with test helpers enabled. No downstream import path exists for the moved items.
Update internal imports directly. Keep field types, order, serde attributes and constructors
intact so JSON and NDJSON retain the same payloads and table output uses the same writers.
Keep schemas, schema version and allocation behavior intact.

### Failure model

A missed consumer fails to compile, including a test-only consumer. A missing serde
attribute or changed constructor could add fields, change an action or remove a recovery ID.
Retain the serialization and schema tests and exercise real mutations with the functional suite.
Check for stale qualified paths and broken documentation links after the move.

## Success

Each resource owns its serialized result types. The shared result module exposes only
shared types and writers. Existing command payloads retain their fields and values.

## Validation

- focused-test: Run the existing result shape tests against the original implementation. Run formatting,
lint, the full test suite and functional tests on the migrated callers. Check that the
shared module no longer defines or re-exports resource-specific types.
Check private-item documentation with broken intra-doc links denied. Include the
command-level multi-bug view projection tests in the full suite.

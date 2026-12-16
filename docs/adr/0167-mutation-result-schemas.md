# 0167 — Publish mutation results under dedicated schema names

## Status

Accepted 2026-12-15 for #1266.

## Context

An external link carries three identifiers. A component update names its product and
component. Batch bug previews carry an array of changes. None fits the standard result
schemas with their closed set of keys and object-shaped preview changes.

## Decision

Publish `external-bug-result`, `component-update-result`, `component-update-dry-run-result`
and `batch-bug-dry-run-result` alongside the existing schemas. Preserve the output payloads
and the external-bug preview from ADR 0143. Under ADR 0007 this addition advances
`schema_version` to 4.0.1.

## Consequences

Consumers select a schema by command and input mode. Batch create and update share an
array-of-objects contract with open item fields, consistent with custom bug fields.
The schema describes the shape. Command tests verify target IDs and payload contents.

## Considered & rejected

- **Leave the schemas alone.** verified: at 3ef6783f, `schemas/action-result.json`
  forbids `bug_id` and `schemas/dry-run-result.json` requires object changes.
- **Add branches to both standard schemas.** judgment: coordinating conditional rules
  with ADR 0143 adds complexity to the general contract for four distinct shapes.
- **Normalize the command output.** verified: changing the payloads conflicts with the
  approved preservation requirement in #1266.

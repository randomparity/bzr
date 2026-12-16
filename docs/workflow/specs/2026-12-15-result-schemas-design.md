# Validate mutation results without changing the payloads

## Problem

#1266 identifies external link successes, component update previews and array bug
previews that cannot be validated with the current schemas. A successful component
update also returns a product and component pair outside the standard action schema.

## Global Constraints

Use Rust 1.89.0 and existing dependencies. Keep Draft 2020-12 schemas, CLI behavior
and platform support unchanged apart from additive schema publication at 4.0.1.

## Design

[ADR 0167](../../adr/0167-mutation-result-schemas.md) extends the existing sorted
`SCHEMAS` registry. The command layer continues to write results through the current
writers. Validators apply the named schema to the envelope's `data`. No caller
migration, new error path or replacement of an existing schema is needed.

## Success

- `external-bug-result` covers external_bug created, updated and removed with bug_id,
  positive tracker_id and nonempty external_id.
- `component-update-result` covers component updated with product and component.
  `component-update-dry-run-result` covers dry-run with the same names and a closed
  changes object containing description, default_assignee and is_active, including nulls.
- `batch-bug-dry-run-result` covers bug create and update with a top-level JSON array.
  The dry-run carries integer IDs (empty for create, ordered for update) and an array
  of objects. As in the single-object preview, fields inside each object stay open.
- The four closed result schemas appear in the CLI and reference. Validate the results
  of actual command dispatch and extend functional coverage, including offline previews.

## Failure model

- **Actors and deployments** — Local and CI users validating JSON from stock Bugzilla
  and extension-capable servers, including previews without credentials.
- **Invariants and assets at stake** — Preserve existing shapes, error handling,
  capability gates, ADR 0007 envelopes and ADR 0143 preview constraints.
- **Accepted failure classes** — Batch schemas cannot prove the relationship between
  IDs and individual changes. Command tests check examples. Open changes accommodate
  server-specific fields without predicting which fields the server will accept.
- **Covered elsewhere** — #1267 owns general schema walker coverage. Existing XML-RPC
  tests check method dispatch. Stock Bugzilla lacks the vendor mutation extensions.

## Validation

Run CLI conformance tests with isolated configuration and mocked extension responses.
Check malformed variants alongside real successes and previews. Run the functional
harness for schema discovery, version, credentialless previews and real server reads.
Check vendor mutations with the local comparison harness where available.

# 0143 — Typed external-bug dry-run preview and schema_version 4.0.0

## Status

Accepted (2026-12-07), operator approval of the #1083 contract (campaign scope approval).

## Context

`bzr --dry-run bug external-bug add|update|remove` returns before connecting and prints
`{"resource":"external_bug","action":"dry-run","changes":"<Rust Debug of the CLI action>"}`.
That payload fails the published `dry-run-result` schema three ways: `external_bug` is not in
the `resource` enum, `ids` is missing although required, and `changes` is a string where the
schema requires an object. The `changes` string is also an implementation detail: it renders
clap struct names, so any refactor of the argument types silently changes the output.

## Decision

The preview is a `DryRunResult` like every other dry run:

- `resource` stays `"external_bug"` and `action` stays `"dry-run"`.
- `ids` holds exactly the one supplied bug ID. The ID is echoed, not checked: the preview is
  offline and does not prove the bug exists or that the server will accept the change.
- `changes` is a closed object tagged by `operation`: `add` and `update` carry `tracker_id`,
  `external_id`, `status` and `description`; `remove` carries `tracker_id` and `external_id`.
  String values are the decoded CLI text, unchanged (no trimming).
- `schemas/dry-run-result.json` adds `external_bug` to `resource` and, for that resource only,
  requires one `ids` entry, `action: "dry-run"`, and the closed `changes` variants. Every other
  resource keeps the open `changes` object.
- JSON keeps the `{schema_version, data}` envelope and NDJSON keeps one bare record; the table
  message `Would mutate an external bug link` is unchanged.
- Retyping `changes` from a string to an object has no alias, so it is a breaking change under
  the JSON Output Stability policy (ADR 0007): `SCHEMA_VERSION` becomes `4.0.0`, and every
  live consumer pin — including the bundled dependency-analysis skill, which rejects a major
  mismatch — moves with it.

## Consequences

Consumers that parsed the Debug string must read the typed fields. Consumers that compare the
`schema_version` major (the bundled dependency-analysis skill does) must accept `4`; an older
installed copy of that skill reports `collection-schema-version` until it is reinstalled. The
live add/update/remove success output is unchanged. The repository's internal schema checker
does not evaluate `allOf`/`if`/`then` or `minItems`/`maxItems`: CI checks the closed `changes`
variants directly and pins the conditional's wiring structurally, and the full conditional is
proven with a Draft 2020-12 validator during development.

## Considered & rejected

- **Keep the Debug string and only fix the schema.** verified: the string renders clap struct
  names (`Remove(RemoveExternalBugArgs { … })`), so the published contract would be whatever
  `Debug` prints. judgment: not a contract.
- **Repeat the bug ID inside `changes`.** judgment: duplicates `ids[0]` and adds an equality
  invariant every consumer must trust.
- **A new resource label (`external-bug`, `bug`).** judgment: renames a value existing scripts
  already match, with no benefit.
- **Patch or minor bump.** verified: the policy table in `docs/bzr-cli.md` assigns a major
  bump to a retype without an alias; emitting both the string and the object would need a
  second field name, a deprecation window, and the same eventual major bump.

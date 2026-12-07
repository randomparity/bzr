# Typed external-bug dry-run preview

Issue [#1083](https://github.com/randomparity/bzr/issues/1083) (parent #1024). Decision:
[ADR 0143](../../adr/0143-external-bug-dry-run-preview.md).

## Problem

`src/commands/bug/external_bug.rs` answers `--dry-run` with
`json!({"resource": "external_bug", "action": "dry-run", "changes": format!("{:?}", action)})`.
The output fails `schemas/dry-run-result.json` (resource not in the enum, `ids` missing,
`changes` is a string) and exposes Rust `Debug` text as a published field.

## Scope

1. `src/output/result_types.rs`: add `ResourceKind::ExternalBug`, serialized
   `"external_bug"`. The module is `pub(crate)`, so no public Rust API changes.
2. `src/commands/bug/external_bug.rs`: a private `ExternalBugChanges<'a>` enum, serde
   internally tagged by `operation` (`add`/`update`/`remove`), borrowing the CLI strings. The
   dry-run branch writes `DryRunResult::new(ResourceKind::ExternalBug, &[id], &changes)` with
   the unchanged table message. Validation and the early return before connecting stay.
3. `schemas/dry-run-result.json`: add `external_bug` to `resource`; add an `allOf` `if`/`then`
   that, when `resource` is `external_bug`, constrains `action` to `dry-run`, `ids` to one
   item, and `changes` to `$defs/external_bug_changes` — a `oneOf` of three closed variants.
   Field rules: `tracker_id` integer ≥ 1; `external_id`, `status`, `description` strings with
   `minLength: 1` (the CLI additionally rejects whitespace-only values). Other resources keep
   the open `changes` object.
4. `SCHEMA_VERSION` `3.0.10` → `4.0.0` in `src/output/mod.rs`, plus every live pin:
   `docs/bzr-cli.md` (four envelope examples), `README.md`,
   `content/skills/bzr-reference/reference/{commands.md,json-recipes.md}`, the
   dependency-analysis skill (`scripts/collect.py` pin, `tests/test_collect.py` and
   `tests/fixtures/recording_runner.py` fixtures), and functional phases `08e`, `18a`, `18c`,
   `18d`. Narrated history (`docs/workflow/`, `docs/superpowers/`, `docs/adr/`, `CHANGELOG.md`,
   `docs/bzr-cli.md`'s "Schema 3.0.8 publishes …" sentence) is not re-pinned. The pybz
   fake-wrapper fixture echoes an opaque string and is not a version pin.
5. `docs/bzr-cli.md` `bzr bug external-bug` section: document the preview shape;
   `content/skills/bzr-dry-run-confirm/SKILL.md`: say the external-bug `changes` is an
   operation summary, not the XML-RPC request body.

No ownership transition: the command keeps its preview; the shared `DryRunResult` type gains
one resource label. Excluded: capability support (#1055), live success-result shape (#1058),
schema-checker/test-validator changes (#1072).

## Failure model

1. Actors and deployments
   - An operator or agent running `--dry-run bug external-bug …`, with or without a
     configured server or credentials; consumers parsing `--json`/NDJSON output.
2. Invariants and assets at stake
   - The preview makes no network request and resolves no credential.
   - The preview text equals the decoded CLI text byte for byte.
   - The published schema accepts every external-bug preview bzr emits and rejects malformed
     ones; acceptance for every other resource is unchanged.
   - `schema_version` follows ADR 0007.
3. Accepted failure classes
   - A preview can echo a bug ID, tracker ID or external ID that the server would reject.
   - An installed copy of the dependency-analysis skill older than this release rejects the
     4.x envelope with `collection-schema-version` until reinstalled (ADR 0143).
   - The repository's internal schema checker ignores `allOf`/`if`/`then` and
     `minItems`/`maxItems`; CI checks the `$defs` variants and the conditional's wiring
     structurally, and the full conditional is proven with a Draft 2020-12 validator during
     development (checker support is a follow-up candidate).
4. Covered elsewhere
   - Capability probing and refusal for live mutations: #1055. Live success output: #1058.

No trust boundary is added or widened: the preview serializes local CLI arguments.

## Success

1. JSON `.data` for each verb equals the expected object exactly, e.g. remove:
   `{"resource":"external_bug","action":"dry-run","ids":[42],"changes":{"operation":"remove","tracker_id":7,"external_id":"EXT-1"}}`.
2. NDJSON emits exactly one bare line with the same object and no `schema_version`.
3. Table output is `Would mutate an external bug link`.
4. Text with surrounding spaces, quotes and non-ASCII (`  café "ready"  `) round-trips
   unchanged; IDs `0` and `u64::MAX` serialize exactly.
5. Whitespace-only `--external-id`/`--status`/`--description` still exit 7; the dry run still
   succeeds with an unusable credential source configured and no server reachable.
6. The serialized previews satisfy `dry-run-result` (internal checker for the top level and
   the `$defs` variants); a Draft 2020-12 validator accepts them and rejects: missing variant
   field, a `remove` with `status`, an unknown key, an unknown `operation`, `tracker_id: 0`,
   empty `external_id`, zero or two `ids`, `action: "created"` with `external_bug`. A generic
   `bug` preview with two IDs and arbitrary changes still validates.
7. `--json` envelopes report `schema_version` `4.0.0`; the dependency-analysis skill accepts
   4.x and rejects 3.x and 5.x.

## Validation

- `focused-test`: criteria 1–5 in `src/commands/bug/external_bug_tests.rs` (red on the
  current Debug string).
- `focused-test`: criterion 6 internal-checker arm in `src/commands/schema_tests.rs`, using
  the existing `schema_accepts`/`value_matches_schema` against the top level and
  `$defs/external_bug_changes`, plus a structural assertion that the `allOf` branch keys on
  `resource == "external_bug"` and references `#/$defs/external_bug_changes` (no checker
  change).
- `manual-check`: criterion 6 Draft 2020-12 arm via `uv run --with jsonschema` over the
  emitted previews and the malformed cases; recorded in the PR body.
- `focused-test`: criterion 7 in `src/output` envelope tests and
  `content/skills/bzr-dependency-analysis/tests/test_collect.py` (`make skills-test`).
- `functional`: `tests/functional/phases/17b-arg-validation.sh` compares `jq -cS` of the
  projected `.data` and of the single `run_bzr_raw --output ndjson` line to expected literals
  for all three verbs, and checks the raw JSON envelope's keys (not its version value), against
  an unreachable inline server URL with no credentials; `18a` asserts the 4.0.0 envelope.

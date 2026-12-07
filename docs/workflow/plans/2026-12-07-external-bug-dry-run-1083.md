# Typed external-bug dry-run preview (#1083) implementation plan

Goal: emit a typed `DryRunResult` for `--dry-run bug external-bug …`, publish its schema, and
bump `schema_version` to 4.0.0, per the
[spec](../specs/2026-12-07-external-bug-dry-run-1083-design.md) and
[ADR 0143](../../adr/0143-external-bug-dry-run-preview.md).

Architecture: the command module owns its preview payload; the shared `DryRunResult` and
`write_result` in `src/output/result_types.rs` own framing (JSON envelope, bare NDJSON, table
message). The schema registry in `src/commands/schema.rs` already embeds
`schemas/dry-run-result.json`.

Tech stack: Rust 1.89 (MSRV), serde, bash functional phases, Python 3 skill tests.

Expected implementation size: 180–250 changed lines (M) — external_bug.rs ~40,
external_bug_tests.rs ~90, result_types ~5, schema ~60, schema_tests ~50, version pins ~25,
functional ~40, docs ~15.

## Global Constraints

- MSRV 1.89; no new Rust dependency. The Draft 2020-12 check is a local `uv run --with
  jsonschema` command, not a repository dependency.
- Tests in `*_tests.rs` siblings; `#[tokio::test]` for command tests; never bare
  `cargo test`; every `make test*` runs with `< /dev/null`.
- Do not change the internal schema checker functions (owned by #1072).
- Do not change live add/update/remove output (#1058) or capability checks (#1055).

## File map

| File | Change |
| --- | --- |
| `src/output/result_types.rs` | `ResourceKind::ExternalBug` |
| `src/commands/bug/external_bug.rs` | `ExternalBugChanges` + typed dry-run branch |
| `src/commands/bug/external_bug_tests.rs` | exact JSON/NDJSON/table, text, bounds, credential cases |
| `schemas/dry-run-result.json` | `external_bug` resource + conditional closed `changes` |
| `src/commands/schema_tests.rs` | conformance of the three previews and `$defs` negatives |
| `src/output/mod.rs` | `SCHEMA_VERSION = "4.0.0"` |
| version pins | `docs/bzr-cli.md`, `README.md`, `content/skills/…`, phases `08e`, `18a`, `18c`, `18d` |
| `tests/functional/phases/17b-arg-validation.sh` | exact JSON + NDJSON previews, credentialless |
| `docs/bzr-cli.md` | external-bug preview paragraph |
| `content/skills/bzr-dry-run-confirm/SKILL.md` | external-bug `changes` is an operation summary |

## Task 1: Typed preview

Verification:
- `Mode: focused-test` — `external_bug_tests.rs`
  `external_bug_dry_run_emits_typed_preview_for_each_verb`; red: `changes` is a string;
  green: `make test-one T=external_bug_dry_run < /dev/null`.
- `Mode: focused-test` — `external_bug_dry_run_ndjson_is_one_bare_record`,
  `external_bug_dry_run_preserves_text_and_id_bounds`,
  `external_bug_dry_run_table_message_is_unchanged`,
  `external_bug_dry_run_does_not_resolve_credentials` (config with `api_key_env` naming an
  unset variable and an unreachable URL; succeeds).

Steps:
1. Write the tests; run; observe red.
2. Add `ResourceKind::ExternalBug` (`#[serde(rename = "external_bug")]`).
3. In `external_bug.rs` add:

```rust
#[derive(Debug, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
enum ExternalBugChanges<'a> {
    Add { tracker_id: u64, external_id: &'a str, status: &'a str, description: &'a str },
    Update { tracker_id: u64, external_id: &'a str, status: &'a str, description: &'a str },
    Remove { tracker_id: u64, external_id: &'a str },
}

fn preview(action: &ExternalBugAction) -> (u64, ExternalBugChanges<'_>)
```

   and replace the `json!` dry-run payload with
   `DryRunResult::new(ResourceKind::ExternalBug, &[id], &changes)`.
4. Green; commit `fix(bug): emit typed external-bug dry-run preview`.

## Task 2: Published schema

Verification:
- `Mode: focused-test` — `schema_tests.rs` `external_bug_dry_run_previews_conform` (top-level
  `assert_conforms` + `schema_accepts` for each verb) and
  `external_bug_changes_variants_are_closed` (existing `value_matches_schema` on
  `$defs/external_bug_changes`: rejects missing field, remove with `status`, unknown key,
  unknown operation, `tracker_id: 0`, empty `external_id`) and
  `external_bug_conditional_is_wired` (structural: `allOf[0].if` resource const and
  `then.properties.changes.$ref`); red before the schema edit;
  green: `make test-one T=external_bug_ < /dev/null`.
- `Mode: manual-check` — Draft 2020-12 validation of emitted previews plus spec criterion 6
  negatives and the generic two-ID `bug` control, via `uv run --with jsonschema python3 -I`.

Steps: edit schema; add tests; run; commit `fix(schema): publish external-bug dry-run shape`.

## Task 3: schema_version 4.0.0

Verification:
- `Mode: focused-test` — existing envelope tests read `SCHEMA_VERSION`; skill tests:
  `python3 -m unittest` in `content/skills/bzr-dependency-analysis/tests` then
  `make skills-test < /dev/null` (background).
- `Mode: functional` — `18a` envelope version.

Steps: bump constant; update every pin listed in the spec; rework the skill's same-major
test candidates to `4.x` and its mismatch case to `3.0.10`/`5.0.0`; grep for remaining
`3.0.10`/`3.0.8` outside narrated history; commit
`feat(output)!: bump schema_version to 4.0.0 for typed external-bug preview`.

## Task 4: Functional and docs

Verification:
- `Mode: functional` — `17b-arg-validation.sh` `dry-run-external-bug-offline` compares
  `jq -cS` of the projected `.data` and of the single `run_bzr_raw --output ndjson` line to
  expected literals for each verb, and checks the raw envelope keys only (18a owns the version
  value); `make functional-test` (Docker) then `make functional-test-all`.
- `Mode: task-test-not-applicable` — `docs/bzr-cli.md` prose.

Steps: extend the phase; document the preview in the external-bug section and the
dry-run-confirm skill; `make lint`;
commit `test(functional): assert typed external-bug dry-run previews` and
`docs(cli): document external-bug dry-run preview`.

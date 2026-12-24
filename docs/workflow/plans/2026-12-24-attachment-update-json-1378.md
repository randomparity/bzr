# Plan: JSON input for attachment update (#1378)

Goal: `bzr attachment update --from-json <PATH|->` with a published input schema.

Architecture: clap relaxes the ID when `--from-json` is given. The attachment command merges a
private JSON struct with the options into the existing `(id, UpdateAttachmentParams)` pair, so
the preview and the request are untouched. Spec:
`docs/workflow/specs/2026-12-24-attachment-update-json-1378-design.md`; ADR 0257.

Tech stack: Rust 1.89.0 (MSRV), clap, serde; no new dependency.

Expected implementation size: 550–800 changed lines (M) — about 100 production lines, 40 schema
lines, 40 version pins, 60 documentation lines, the rest tests and phase scripts

## Global Constraints

- Tests live in sibling `*_tests.rs` files; `unwrap_used` is denied outside them.
- Functional phase scripts run on Bash 3.2: no empty-array expansion under `set -u`.
- `SCHEMA_VERSION` is exactly 4.0.14 in the 4.0.13 pins that Task 2 lists.
- New tests in `update_tests.rs` and `tests/integration.rs` are named `attachment_update_*`, so the
  focused commands match them.
- Before each commit: `cargo fmt -- --check`, `cargo clippy --all-targets --features test-helpers
  -- -D warnings`, and the focused tests. Before the PR: `make lint`, `make test`,
  `make skills-test`, `make functional-test-all`.
- Rollback for each task is `git revert` of its commit; no task leaves state behind.

## Task 1: Parse, merge and validate

Files: `src/cli/attachment.rs`, `src/cli/attachment_tests.rs`, `src/commands/attachment/mod.rs`,
`mod_tests.rs`, `update.rs`, `update_tests.rs`, `src/commands/runtime/input/from_json.rs`,
`src/commands/{group,product,user}/update.rs`, `tests/integration.rs`.

Interfaces: consumes `from_json::{read_object_or_default, overlay}`, `flags::parse_flags(&[String])`
and `resolve_bool_flag(bool, bool) -> Option<bool>`. Produces:

```rust
pub(crate) fn resolve_target<T>(
    positional: Option<impl Into<T>>, json: Option<T>, conflict: &str, missing: &str,
) -> Result<T>
fn build_update_params(args: &AttachmentUpdateArgs) -> Result<(u64, UpdateAttachmentParams)>
struct JsonUpdateAttachment // Task 2 compares its keys with the schema
```

Verification:

- Contract: JSON keys reach the request, options replace them, omitted and null are absent,
  `false` is present. Mode: focused-test, `update_tests.rs` and the binary test in
  `tests/integration.rs` (file and stdin). Red: `--from-json` is an unexpected argument.
  Green: `make test-one T=attachment_update`.
- Contract: every row of the spec's validation table gives its exit code before the configuration
  is read. Mode: focused-test, `update_tests.rs`. Red and green as above.
- Contract: clap requires the ID unless `--from-json` is given. Mode: focused-test,
  `src/cli/attachment_tests.rs`. Red: `--from-json` unknown. Green: `make test-one
  T=parse_attachment_update`.
- Contract: the three string callers of the target helper behave as before. Mode: focused-test,
  their unchanged tests stay green (`make test-one T=update`); a controlled fault that drops the
  conflict arm must fail them.

Steps:

1. Add the failing tests. Existing `AttachmentUpdateArgs` literals gain `from_json: None` and
   `id: Some(..)`. Wrong-type cases include `"flags": null`. Replace the eleven `update_has_changes_*` tests with one table test over
   `build_update_params`.
2. In `UpdateArgs`:

   ```rust
   /// Read the update from a JSON object (`-` reads stdin).
   #[arg(long, value_name = "PATH")]
   pub from_json: Option<String>,
   /// Attachment ID
   #[arg(required_unless_present = "from_json")]
   pub id: Option<u64>,
   ```

3. Make the target helper generic: rename it to `resolve_target`, map `(Some(v), None)` to
   `Ok(v.into())`, and update its three callers.
4. In `update.rs`, add the struct and merge:

   ```rust
   #[derive(Debug, Default, Deserialize)]
   #[cfg_attr(test, derive(serde::Serialize))]
   #[serde(deny_unknown_fields)]
   struct JsonUpdateAttachment {
       id: Option<u64>,
       summary: Option<String>,
       file_name: Option<String>,
       content_type: Option<String>,
       is_obsolete: Option<bool>,
       is_patch: Option<bool>,
       is_private: Option<bool>,
       #[serde(default)]
       flags: Vec<String>,
   }

   let input: JsonUpdateAttachment = from_json::read_object_or_default(from_json.as_deref())?;
   let id = from_json::resolve_target(
       *id,
       input.id,
       "--from-json object cannot combine a positional attachment ID with JSON id",
       "--from-json object requires a positional attachment ID or an id field",
   )?;
   let flags = parse_flags(if flag.is_empty() { &input.flags } else { flag })?;
   // each field: from_json::overlay(summary.clone(), input.summary), and for the pairs
   // from_json::overlay(resolve_bool_flag(*private, *no_private), input.is_private)
   ```

   Then refuse unchanged parameters with the message that `validate_action` uses today plus
   "(or set them in --from-json)", and delete the old check and `update_has_changes`.
5. Run the green commands; commit `feat(attachment): accept JSON input for attachment update`.

## Task 2: Publish the schema

Files: `schemas/attachment-update-input.json`, `src/commands/schema.rs`, `schema_tests.rs`,
`src/commands/attachment/update_tests.rs`, `src/output/mod.rs`, and the 4.0.13 pins in `README.md`,
`docs/bzr-cli.md`, `content/skills/bzr-reference/reference/{commands,json-recipes}.md` and
functional phases 08, 08e, 18a, 18c, 18d.

Interfaces: consumes `JsonUpdateAttachment`; produces the schema name `attachment-update-input`.

Verification:

- Contract: the name is listed; the schema accepts partial, null and full objects and rejects
  arrays, unknown keys and wrong types. Mode: focused-test, `schema_tests.rs`. Red: unknown
  schema. Green: `make test-one T=schema`.
- Contract: the schema's keys equal the parser's, and an object built from its examples passes
  both. Mode: focused-test, `update_tests.rs`. Red: schema file missing. Green: `make test-one
  T=attachment_update`.
- Contract: the envelope reports 4.0.14. Mode: focused-test, the existing pin in
  `schema_tests.rs`, changed first. Red: 4.0.13. Green: `make test-one T=schema`.

Steps: write the tests; add the schema in the form of `group-update-input.json`, with `id` and
`flags` as in `bug-update-input.json` and one example per key; register it after
`attachment-upload-batch-result`; replace the pins (ADR 0255 and its spec keep 4.0.13); commit
`feat(schema): publish the attachment update input schema`.

## Task 3: Functional phases and documentation

Files: `tests/functional/phases/16-attachments.sh`, `17b-arg-validation.sh`,
`18-completion-schema.sh`, `docs/bzr-cli.md`, `src/cli/attachment.rs` (help text),
`content/skills/bzr-reference/`, `content/skills/bzr-dry-run-confirm/SKILL.md`.

Verification:

- Contract: a file and stdin update a live attachment, including a flag and privacy both ways.
  Mode: focused-test, phase 16. Red: a base binary rejects `--from-json` with exit 2. Green:
  `make functional-test`.
- Contract: preview and invalid input work offline without credentials. Mode: focused-test,
  phase 17b. Red and green as above.
- Contract: the binary lists and prints the schema. Mode: focused-test, phase 18. Red: exit 7,
  unknown schema. Green as above.
- Contract: CLI guide, help and skill prose. Mode: task-test-not-applicable; explanatory text
  that no program reads. `make skills-test` still checks the skill package.

Steps: add the phase tests beside the existing attachment cases, using `write_json_fixture`;
document the option, the key table, the target rule and the override rule; commit
`test(functional): cover attachment update JSON` and `docs(cli): describe attachment update JSON`.

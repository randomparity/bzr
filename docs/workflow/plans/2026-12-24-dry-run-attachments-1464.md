# Plan: dry-run previews for attachment upload and update (#1464)

Goal: `attachment upload` and `attachment update` gain an offline `--dry-run` preview.
Architecture: each handler validates, then returns a `DryRunResult` before the batch
acknowledgement and the connection. Tech stack: Rust 1.89.0, clap, serde, tokio, Bash.

Expected implementation size: 450–700 changed lines (M) — about 120 production lines, the rest
tests, functional phases and documentation, counted from the file map below.

Spec: `docs/workflow/specs/2026-12-24-dry-run-attachments-1464-design.md`; contracts: ADR 0261, 0262.

## Global constraints

- Toolchain 1.89.0; no new dependency; no thread spawning; no `SCHEMA_VERSION` or schema change.
- Tests live in sibling `*_tests.rs` files; user output goes through `Writers`.
- Functions stay under 100 lines; clippy pedantic with warnings as errors.
- Phase scripts run on Bash 3.2: no expansion of an empty array under `set -u`.
- Guardrails: `make lint`, `make test`, `make skills-test`, `make functional-test`.
- At least one commit is `feat(<non-infra scope>)`.

## File map

| File | Change |
|---|---|
| `src/commands/runtime/input/attachment_input{,_tests}.rs` | shared metadata, `preview_attachment` |
| `src/commands/attachment/{upload,update,mod}{,_tests}.rs` | previews, capabilities |
| `src/commands/runtime/invocation/capabilities.rs` | two entries |
| `src/lib.rs`, `src/lib_tests.rs`, `src/commands/schema_tests.rs` | unsupported example, inventory, schema |
| `tests/integration.rs`, `tests/integration/attachment_previews.rs` | process tests: errors in both modes, stdin |
| `tests/functional/phases/{16-attachments,17b-arg-validation}.sh` | live and credentialless coverage |
| `src/cli/attachment.rs`, `docs/bzr-cli.md`, `content/skills/{bzr-dry-run-confirm,bzr-reference,bzr-triage-bug}/` | documentation |

## Task 1: previews in both handlers

Produced: `CommandCapabilities::{ATTACHMENT_UPLOAD, ATTACHMENT_UPDATE}`,
`AttachmentInput::metadata(&self) -> AttachmentMetadata`,
`preview_attachment(&AttachmentInput<'_>) -> Result<AttachmentPreview>`.
Existing names used: `DryRunResult::new(ResourceKind, &[u64], &P)`, `write_result`,
`CommandContext::dry_run`, `io_with_context(impl Display, &io::Error) -> BzrError`,
`escape_terminal_controls(&str) -> String`.

Verification:

- `Mode: focused-test` — exact `changes`, `ids` and table lines, no file content, no batch
  acknowledgement: `upload_tests.rs`, `update_tests.rs`, tests named `*_dry_run_*`. Red: a
  configuration error, because the handler connects. Green: `make test-one T=dry_run`.
- `Mode: focused-test` — size without loading, size of a source without a metadata size,
  directory error: `attachment_input_tests.rs`, tests named `preview_*`. Red with a
  `std::fs::read` body: the 1 TiB sparse file fails to load. Green: `make test-one T=preview_`.
- `Mode: focused-test` — capability, help and refusal lists: `lib_tests.rs`
  `dry_run_inventory_matches_dispatch_help_and_refusal`. Red: the two fixtures are refused.
- `Mode: focused-test` — schema: `schema_tests.rs` `attachment_previews_conform`. Red: exit 7.
- `Mode: focused-test` — every validation row in both modes, and stdin:
  `tests/integration/attachment_previews.rs`. Red: exit 7 from the refusal.
  Green: `make test-one T=attachment_preview`.

Steps:

1. Write the tests and see them fail.
2. `attachment_input.rs`: move the name, summary and content-type resolution into
   `metadata`, move the error context into `read_error(path, &io::Error)`, and add:

   ```rust
   pub(crate) fn preview_attachment(input: &AttachmentInput<'_>) -> Result<AttachmentPreview> {
       let size = source_size(input.file).map_err(|e| read_error(input.file, &e))?;
       Ok(AttachmentPreview { metadata: input.metadata(), size })
   }

   fn source_size(path: &Path) -> std::io::Result<u64> {
       let mut file = std::fs::File::open(path)?;
       let metadata = file.metadata()?;
       if metadata.is_file() && metadata.len() > 0 {
           return Ok(metadata.len());
       }
       std::io::copy(&mut file, &mut std::io::sink())
   }
   ```

   `AttachmentMetadata { file_name, summary, content_type }` and `AttachmentPreview` (metadata
   flattened, then `size`) derive `Serialize`.
3. `upload.rs`: split `upload_input(args) -> Result<AttachmentInput<'_>>` out of
   `prepare_upload`. Add a private `UploadChanges` with the ADR 0262 keys, and `preview_upload`.
   `handle` calls it first when `ctx.dry_run()`.
4. `update.rs`: when `ctx.dry_run()`, write `DryRunResult::new(ResourceKind::Attachment, &[id],
   &params)` and return. The table line joins the fields of `serde_json::to_value(&params)`.
5. `capabilities.rs`: `ATTACHMENT_UPLOAD = "attachment upload"` and
   `ATTACHMENT_UPDATE = "attachment update"` after `COMMENT_TAG`; use them in `mod.rs`.
6. `src/lib.rs` comment and `lib_tests.rs` refusal test: use `template save`, which stays
   unsupported.
7. `make test-fast`, `make lint`; commit `feat(attachment): preview upload and update`.

Rollback: revert the commit; nothing is persisted.

## Task 2: functional coverage

Verification: `Mode: focused-test` — phase scripts against a live container. Red on `main`:
exit 7. Green: `make functional-test`.

1. `16`: preview an upload to two bugs with a private comment and an update, then read the
   attachment lists, the comment list and the attachment back to show that nothing changed.
2. `17b`: compare both previews in JSON and NDJSON through the existing `_offline_preview_matches`
   at `http://127.0.0.1:1` with no credential; preview eleven bugs under `--no-input`; check
   the errors of a missing file, a directory, a bad flag and an empty update. Correct the comment
   that says `attachment update` has no `--dry-run`.
3. `make check-functional-test-ids`, `make check-shell`; commit
   `test(functional): cover attachment previews`.

## Task 3: documentation

Verification:

- `Mode: focused-test` — command and flag names in skills: `make skills-test`.
- `Mode: task-test-not-applicable` — explanatory prose in the guide, help text and skills: no
  consumer parses its wording, and Task 1 covers the generated command list.

1. CLI guide: a preview paragraph and example per command, two schema-table rows, and
   attachments in the `--dry-run` row. Help text: one paragraph and one example per command.
2. Skills: drop the attachment gap from the failure modes, the attachment note and the triage
   skill; add both commands to the preview table, the stdin warning, the frontmatter and the
   mutation surface, and to the `--dry-run` list and attachment entries of `bzr-reference`.
3. `make skills-test`, `make lint`; commit `docs(cli): describe attachment previews`.

This plan is removed in the last commit before review.

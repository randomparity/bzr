# Dry-run previews for attachment upload and update (#1464)

Decision records: [ADR 0261](../../adr/0261-offline-previews-for-small-mutations.md) (offline
previews, meaning of `ids`) and [ADR 0262](../../adr/0262-attachment-upload-preview.md) (the
`changes` object of an upload).

## Behavior

Both commands accept the global `--dry-run`. A preview exits 0 and prints one `DryRunResult`:
enveloped under `--json`, one bare record under `--output ndjson`, one line in a table:

```text
Would upload 'trace.log' (120 bytes, text/plain) to bug #42
Would upload 'fix.patch' (120 bytes, text/plain) to bugs #42, #43: private, patch, private comment, flag review?(a@b.c)
Would update attachment #7: summary="new", is_obsolete=true
```

The upload line names each option that was given: `private`, `patch`, `comment` or
`private comment`, and each flag. It does not repeat the comment text or the summary, which are
in `changes`. The update line lists every changed field as `key=<JSON value>`. Typed text in a
table line is escaped with `escape_terminal_controls`.

An update preview has the attachment ID in `ids` and the exact request body in `changes`.

### Validation

| Input | Real command and preview |
|---|---|
| Missing file, unreadable file, directory | exit 6 |
| Bad flag syntax; repeated bug ID; `--comment-private` without a comment | exit 7 |
| Empty comment; missing or non-UTF-8 `--comment-file` | exit 7 |
| Non-UTF-8 comment on stdin | exit 6 |
| No field to update | exit 7 |
| Usage errors, including both comment options | exit 2 |

Checks run in the same order in both modes. One rule differs by design: more than 10 bugs under
`--no-input` without `--yes` exits 7 for the upload and previews under `--dry-run`, as
`bug update` already does.

A comment is read as the upload reads it, so a preview consumes piped stdin.

## Components

- `src/commands/runtime/input/attachment_input.rs`: `AttachmentInput::metadata` resolves name,
  summary and MIME type for `prepare_attachment_params` (used by upload and `bug create`) and for
  the new `preview_attachment`, which adds the size. The signature and result of
  `prepare_attachment_params` do not change.
- `src/commands/attachment/upload.rs`: `upload_input` turns the arguments into an
  `AttachmentInput`; the upload and the preview share it. The preview returns before the batch
  acknowledgement and the connection.
- `src/commands/attachment/update.rs`: a preview takes the `(id, params)` pair that
  `build_update_params` returns, so another source of that pair (#1378) can reuse it.
- `src/commands/runtime/invocation/capabilities.rs`: two entries, which also extend the list in
  `--help` and in the refusal message.
- Documentation: CLI guide, help text, `bzr-dry-run-confirm`, `bzr-reference` and
  `bzr-triage-bug` skills.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr`, with or without a
   configured server or credential, on Linux, macOS or Windows.
2. **Invariants at stake** — a preview sends no request, reads no server configuration or
   credential, and writes nothing; it never prints file content; the previewed values are those
   the upload would send; output without `--dry-run` is unchanged.
3. **Accepted failure classes**
   - A preview succeeds for a bug or attachment that does not exist, a flag, size or type the
     server refuses, or a caller without permission. The operator chose offline previews.
   - The file may change between the preview and the upload; nothing is kept.
   - A read error past the start of a regular file appears only in the upload.
   - A pseudo-file with a false, non-zero metadata size (sysfs) previews with that size.
   - A pipe is consumed, and an endless source does not finish in either mode.
   - Output shows a private comment's text to the person who typed it.
4. **Covered elsewhere** — JSON input for updates: #1378; `skills install`: #1465; the compound
   `bug create` preview loads its attachments today and is unchanged.

No trust boundary is added: the preview serializes local arguments and file metadata.

## Success

1. The `--json` data of each preview equals the ADR shape exactly, with each option of the table
   line covered, and NDJSON is one bare line with the same object.
2. Each preview satisfies `schemas/dry-run-result.json`.
3. Each preview exits 0 with an unreachable `--server-url` and no credential.
4. Each row of the validation table gives the same error with and without `--dry-run`.
5. A 1 TiB sparse file previews with its size; loading it would fail.
6. A marker in the file appears in none of the three output forms.
7. Eleven bugs under `--no-input` preview without `--yes`.
8. On a live server, a preview leaves the bugs' attachments and comments and the attachment's
   metadata unchanged.
9. `--help` and the refusal message list both commands; the CLI guide and the skill say that
   server-side refusals are not predicted.

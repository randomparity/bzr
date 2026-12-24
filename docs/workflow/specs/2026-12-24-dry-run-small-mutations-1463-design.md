# Dry-run previews for comment, bug tag and group membership changes (#1463)

Decision record: [ADR 0261](../../adr/0261-offline-previews-for-small-mutations.md). It fixes
the `resource`, `ids` and `changes` of each preview.

## Behavior

The five commands accept the global `--dry-run`. A preview exits 0 and prints one
`DryRunResult`: enveloped under `--json`, one bare record under `--output ndjson`, one line in
a table:

```text
Would update tags on bug #42: add triage, blocked; remove stale
Would update tags on comment #7: remove spam
Would add a comment to bug #42
Would add a private comment to bug #42
Would add user 'alice@example.com' to group 'testers'
Would remove user 'alice@example.com' from group 'testers'
```

Typed text in a table line is escaped with `escape_terminal_controls`. The comment text appears
only in `changes.comment`.

### Validation

| Input | Real command and preview |
|---|---|
| No `--add` or `--remove` on a tag command | exit 7 |
| Bug ID above `i64::MAX` on `bug tag` (XML-RPC range) | exit 7 |
| User `""`, `.` or `..` on a membership command | exit 7 |
| Empty body; missing or non-UTF-8 `--body-file`; no body source with `--no-input` | exit 7 |
| Non-UTF-8 stdin body | exit 6 |
| Usage errors, including a second bug ID or both body flags | exit 2 |

These are the checks that need no server. A group name, a tag's text and a comment ID are sent
as typed today and are not checked in either mode.

### Comment bodies

`comment add` takes one bug ID and one body; there is no batch or JSON form. A preview resolves
the body exactly as the real command does: `--body`, `--body-file`, stdin (explicit `-` or a
pipe), then `$EDITOR` at a terminal. The editor supplies input, so it is not a confirmation;
`--no-input` still refuses it. The text is not kept.

## Components

- `src/commands/runtime/invocation/capabilities.rs`: five entries, which also extend the list
  in `--help` and in the refusal message.
- `src/commands/{bug/tag,comment/add,comment/tag,group/add_user,group/remove_user}.rs`:
  validate, then return the preview before connecting. `group/mod.rs` holds the preview both
  membership handlers share.
- `src/commands/runtime/shared/tag_changes.rs`: the table wording both tag commands share.
- `src/client/resources/bug.rs`: `BugzillaClient::validate_bug_tag_id`, over the existing
  `xmlrpc_id`, so commands stay behind the client boundary. No caller moves; the client keeps
  its own checks.
- Documentation: CLI guide, help text, `bzr-dry-run-confirm`, `bzr-reference` and
  `bzr-triage-bug` skills. No schema change.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr`, with or without a
   configured server or credential, against any server or none.
2. **Invariants at stake** — a preview sends no request, resolves no credential and writes
   nothing; the previewed values are the values the real command would send; existing success
   output is unchanged.
3. **Accepted failure classes**
   - A preview succeeds for a bug, comment, user or group that does not exist, a tag the
     server refuses, or a caller without permission. The operator chose offline previews.
   - `bug tag` with a login token previews and then fails with exit 9: credentials are not
     read. `bug external-bug` behaves the same.
   - `--json` output and the terminal show a private comment's text to the person who typed it.
4. **Covered elsewhere** — attachment previews: #1464; `skills install`: #1465.

No trust boundary is added: the preview serializes local arguments and local input.

## Success

1. Each command's `--json` data equals the ADR table exactly, and NDJSON is one bare line with
   the same object.
2. Each preview satisfies `schemas/dry-run-result.json`.
3. Each preview exits 0 with an unreachable `--server-url` and no credential.
4. Each row of the validation table gives the same error with and without `--dry-run`, before
   any request.
5. Stdin, file and editor bodies appear unchanged in `changes.comment`, and no comment is posted.
6. `--help` and the refusal message list the five commands; the CLI guide and the skill say that
   server-side refusals are not predicted.

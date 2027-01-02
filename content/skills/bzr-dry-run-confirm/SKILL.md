---
name: bzr-dry-run-confirm
description: Use when mutating Bugzilla data with bzr — preview every write with global --dry-run, verify the JSON payload with jq, then re-run without the flag to commit. Covers bug create/update/undo/clone/resolve/close/reopen/dup, product/user/group create+update, component create and RHBZ-only update, bug tag, comment add/tag, attachment upload/update, group membership, skills install, batch previews via --from-json, exit-code triage, and --yes batch-confirm semantics.
---

# Dry-run, verify, then commit


For agent or CI commands, use global `--no-input` (or `BZR_NO_INPUT=1`). It
prohibits prompts, editor launches and implicit stdin reads; select `-` explicitly
for stdin bodies. More than 10 mutation targets require `--yes` under this policy;
supported `--dry-run` previews need no acknowledgement. `--yes` never grants TLS
trust. Command-backed credentials are refused; choose an environment-backed key.


`bzr` mutations are agent-native "tool call with preview": run any supported
mutation with the **global** `--dry-run` flag, parse and verify the printed
payload, then re-run the *same command without* `--dry-run` to apply it.

There is **no `--confirm` flag**. Confirmation is positional in time: the
dry-run is the preview; dropping `--dry-run` on the re-run is the commit.

## The round-trip

A preview shows the request. It cannot tell you whether the bug has changed.
When your decision depends on current state, read first and use that same
response's `last_change_time` to guard the write. The preview skips this check.

Suppose you're authorized to replace the whiteboard on bug 42 with `reviewed`
only if it currently says exactly `needs-review`. Run this as a Bash script on
one fixed server. Keep the responses and error output private.

```bash
set -euo pipefail
id=42
bug=$(bzr bug view "$id" --json)
stamp=$(jq -er --argjson id "$id" '
  .data | select(.id == $id and .whiteboard == "needs-review")
  | .last_change_time | strings | select(length > 0)' <<<"$bug")

update=(bug update "$id" --whiteboard reviewed --expect-unchanged-since "$stamp" --json)
preview=$(bzr "${update[@]}" --dry-run)
jq -e --argjson id "$id" '
  .data | .resource == "bug" and .action == "dry-run"
  and .ids == [$id] and .changes == {"whiteboard":"reviewed"}' <<<"$preview"

bzr "${update[@]}"
```

A failed read, an unexpected marker, a missing timestamp or a failed preview
check stops the script before the write. **On exit 14**, the guard refused
the update. Read the bug again and decide again. If the change still makes
sense, verify a fresh preview before writing. Never retry the old decision
with a timestamp copied from the error.

Only `bug update`, `bug resolve`, `bug close`, `bug reopen` and `bug dup` take
`--expect-unchanged-since`. Other mutations, including standalone comments,
tags and attachments, cannot carry it. Even a guarded update can miss edits
within the same second or between the client's check and the write.
See `bzr-triage-bug` for single-bug decisions and `bzr-bulk-triage` for sweeps.

Most previews use `DryRunResult`. With `--json` it arrives inside the
versioned envelope as `{"schema_version":…,"data":{"resource":"bug",
"action":"dry-run","ids":[42],"changes":{…}}}` where `changes` is the exact
request body the write API would receive (`ids` lists affected existing bugs,
empty for creates). These commands differ:

| Command | `ids` | `changes` |
|---|---|---|
| `bug external-bug` | the bug | `operation`, `tracker_id`, `external_id`, plus `status` and `description` for add/update |
| `bug tag` | the bug | `add`, `remove` (each only when requested) |
| `comment tag` | the comment | `add`, `remove` (each only when requested) |
| `comment add` | empty | `bug_id`, `comment`, `is_private` |
| `attachment upload` | empty | `bug_ids` (every target), `file_name`, `summary`, `content_type`, `size`, `is_private`, `is_patch`, plus `flags`, `comment`, `comment_private` when given; never the file content |
| `group add-user` / `remove-user` | empty | `operation`, `user`, `group` |

`bug undo` uses `bug-undo-result`. Inspect `.data.dry_run` and
`.data.rows[]` with JSON, or `.dry_run` and `.rows[]` with NDJSON. Check
each ID, status, candidate fields and skipped reasons before seeking approval.

`skills install` changes local files, not Bugzilla, and its preview has its own shape
(`bzr schema skills-install-preview`): `destinations[]` with an `action` for each
destination and skill, and no `ids` or `changes`. If the install would refuse a target,
the report is on stdout, `.data.refused` is true and the exit code is 10, or 6 for an
I/O error. Read `unverified` too: it lists what only the real run can show.

NDJSON records have no `.data` wrapper. For `DryRunResult` read `.action`
and `.changes` directly.

**A preview cannot guarantee acceptance.** Missing permissions, unavailable
targets and invalid flags can still lead to refusal on the real run.

`comment add --dry-run` reads its body the way the real command does. Prefer
`--body-file PATH`, which both runs can read; piped stdin is consumed by the
preview and must be supplied again. The same holds for `attachment upload` with
`--comment-file PATH` or a piped comment.

Never pipe the dry-run into the real run blindly: parse it first. The
verification step is not optional — that is the point of this skill.

## When to skip dry-run

- **Read-only commands** never need it: `bug search/list/view/my/history`,
  `comment list`, `attachment list/download`, `product/component/user/group`
  lookups, `query run`. There is nothing to preview.
- Everything else should dry-run first. Note `--dry-run` is fail-fast, not
  silently ignored: on a command that does not support it, `bzr` exits 7
  rather than writing anyway. If you asked for a preview and got exit 7, you
  were on an unsupported command — see Failure modes.

## Comparing payloads

For a `DryRunResult`, check the resource, action and exact target list.
Compare the entire `.data.changes` object against your intent as shown
above. Checking individual fields alone can miss an unintended extra
field. For undo use the row checks above.

For `bug clone` the preview includes the copied field set — compare it against
a fresh `bug view <source-id> --json` when you need to know which fields the
clone inherits.

## Batch dry-run

```
bzr bug create --from-json array.json --json --dry-run
```

An array in `--from-json` files one bug per element; with `--dry-run` every
element is validated and previewed without writing anything. Run this before
any batch file so a malformed row fails cheaply at the preview instead of
halfway through the real batch. Compound plans (first comment, attachments)
appear inside `changes` — attachment entries show `file_name`, `summary`,
`content_type`, and `size` metadata only.

## Failure modes

Errors print to stderr as structured JSON under `error` (with `--json`), or
`error: …` text otherwise. Triage by `type` and `exit_code`:

| Exit | Type | Meaning |
|------|------|---------|
| 7 | `input` | `InputValidation` — request rejected before any API call; names `field`/`value` |
| 5 | `http` | HTTP failure. The write may have taken effect. |
| 4 | `api` | Bugzilla API error surfaced from the response body |
| 14 | `collision` | Read and decide again. JSON update arrays report collisions via exit 11. |
| 10 | `data_integrity` | `skills install` would refuse a target — read the report on stdout |

For a single bug update error, inspect `error.updates` when present.
On exit 11 check `data.failed` and any `data.updates` on stdout. A confirmed
update stands even if the comment tag failed. For an `unknown` outcome,
check the live bug and its history. A `comment_tags` step with this outcome
means bzr skipped the follow-up. Identify the intended comment and check
its tags before adding missing ones.
Do not replay the update, even for a status assignment.

For bug updates and their convenience verbs, `--receipt-file PATH` saves
one result per attempt. A dry run leaves the path alone. Choose a new file
in a private directory for the real run. A file error can occur after an
update lands. Check the version 1 header's server and IDs, then compare
complete lines in order. Stop at any gap and check live history.

For a trusted complete receipt, run `bzr bug undo saved.jsonl --dry-run --json`
on the same server. This checks all targets online. Require `data.dry_run`
and inspect each `data.rows[]` entry for fields and skipped names. Get
approval before applying. History, comments and sent mail remain. New mail
is possible. Exit 11 can indicate stale preflight or a stopped batch. Inspect
the rows and live history before any further action. Never replay a receipt.

Exit 7 also fires when `--dry-run` is used on an unsupported command (for
example `template save`) — the tool refuses to silently ignore
a requested preview. Surface the offending field before retrying:
```
bzr bug create --from-json batch.json --json --dry-run 2>/tmp/err.json
jq -r '.error.field, .error.value' /tmp/err.json   # e.g. "product", then the rejected value
```

Fix the named field and re-preview; do not retry blind.

**Attachment note:** a missing or unreadable file fails the `attachment upload`
preview with exit 6 (`io`), as it fails the upload. Before a multi-bug upload, check
`.data.changes.bug_ids`: Bugzilla cannot delete an attachment.

## Confirm semantics

With `--no-input` or `BZR_NO_INPUT=1`, more than 10 live mutation targets require
explicit `--yes`, regardless of TTY; omission exits 7 before writes. Supported
dry runs need no confirmation. Without this policy, confirmation prompts require
a TTY and non-TTY runs retain their ordinary bypass. Two rules still matter:

- **≤ 10 bugs:** there is no batch prompt. Verify the preview and guard
  state-dependent updates even for one bug.
- **> 10 bugs** in one `bug update`/`undo`/`resolve`/`close`/`reopen` or
  `attachment upload` invocation:
  interactive sessions prompt ("About to modify N bugs"); `-y`/`--yes`
  bypasses that prompt. Under `--no-input`, pass `--yes` for the live mutation
  after verifying the preview. Ordinary non-TTY runs bypass the prompt.

`--yes` is not a substitute for `--dry-run`; it only answers the batch prompt.

## Mutation surface

Supported by `--dry-run`: `bug create`, `bug update`, `bug undo`, `bug clone`,
`bug resolve`, `bug close`, `bug reopen`, `bug dup`, `bug tag`,
`bug external-bug`, `comment add`, `comment tag`, `attachment upload`,
`attachment update`, `group add-user`,
`group remove-user`, and `create`/`update`
for `product`, `user`, and `group`, plus `component create`, RHBZ-only
`component update` and `skills install`.

With `attachment update --from-json`, the preview merges the command-line options
into the JSON first, so `changes` holds exactly what the update would send.

Domain-specific guidance lives in its own skill — do not duplicate it here:
file a well-formed bug with `bzr-file-bug`; single-bug read-before-write
triage with `bzr-triage-bug`; query-driven bulk sweeps with `bzr-bulk-triage`.
Command-surface reference (flags, JSON envelope, auth): `bzr-reference`.

This reference is authored against **bzr 0.11.1-dev**.

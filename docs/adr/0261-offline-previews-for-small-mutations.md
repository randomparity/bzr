# ADR 0261: Offline previews for comment, bug tag and group membership changes

## Status

Accepted (2026-12-24), under the approved #1463 scope. Extends the preview pattern of
ADR 0143.

## Context

`bug tag`, `comment add`, `comment tag`, `group add-user` and `group remove-user` reject
`--dry-run`. Their targets differ: a tag change names an existing bug or comment, a new
comment has no ID yet, and a membership change is keyed by names. `DryRunResult` has one
`ids` array and an open `changes` object, so the place of each target has to be chosen.
The attachment previews (#1464) will face the same question.

## Decision

- A preview is offline. It reads the body sources the real command reads, checks what the
  client checks before sending, and stops before it loads a server or a credential. It
  never predicts a server-side refusal.
- In the previews below, `ids` holds existing records of the kind named by `resource`, and
  nothing else. A target that is not such a record is a named key in `changes`.

  | Command | `resource` | `ids` | `changes` |
  |---|---|---|---|
  | `bug tag` | `bug` | the bug | `add`, `remove` |
  | `comment tag` | `comment` | the comment | `add`, `remove` |
  | `comment add` | `comment` | empty | `bug_id`, `comment`, `is_private` |
  | `group add-user`, `group remove-user` | `group` | empty | `operation`, `user`, `group` |

- An empty `add` or `remove` list is left out. `operation` is `add` or `remove`.
- Checks that used to run inside the client after connecting (the user identifier, the
  XML-RPC range of a tagged bug ID) also run first in the real command, so both paths
  fail the same way.

## Consequences

- `schemas/dry-run-result.json` already accepts these objects, so `SCHEMA_VERSION` stays.
- Older name-keyed previews do not follow this rule: `product update` and `group update`
  name their target only in the table line. They are unchanged.
- `external_bug` keeps its bug ID in `ids`: it has no record ID of its own (ADR 0143).
- A real command given an invalid user or bug ID now exits 7 before it reads the
  configuration, so that error replaces any configuration, connection or credential error.
- A preview of `comment add` consumes stdin or opens the editor, and the text is not kept
  for the real run.

## Considered & rejected

- **Put the bug ID of a new comment in `ids`.** judgment: with `resource: comment`, a
  consumer cannot tell a bug ID from the comment ID that `comment tag` puts there.
- **Echo the membership request body.** judgment: `{"groups":{"add":[…]}}` omits the user,
  who is only in the URL, so a key would be added anyway.
- **Refuse stdin and editor bodies under `--dry-run`.** judgment: the preview would reject
  input the real command accepts. `bug create` previews already read both.
- **Ask the server whether the target exists.** judgment: the operator chose offline
  previews; a lookup needs credentials and still cannot prove the write will be accepted.

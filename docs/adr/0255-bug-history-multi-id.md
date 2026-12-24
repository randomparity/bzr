# ADR 0255: Read history for several bugs with private attribution

## Status

Accepted (2026-12-23), under the approved #1445 scope. Extends ADR 0008 (flattened
history records) and applies ADR 0049 (sequential multi-ID reads).

## Context

`bug history` takes one ID and emits `HistoryRecord` objects that do not name their
bug. Release workflows need several bugs and only a few fields per run. A flat
multi-bug payload needs attribution, while single-ID output and the public,
exhaustively constructible `HistoryRecord` type must stay as they are.

## Decision

- Fetch the IDs with one client, one request at a time, in argument order and with
  duplicates kept, as ADR 0049 does for `comment list`. The two commands share the
  `--permissive` check, the per-bug skip rule and the skipped-count line.
- More than one ID argument selects multi-bug output. Tables get a `Bug #N` header
  per bug. JSON and NDJSON stay flat, and each record gains `bug_id`, serialized by a
  crate-private wrapper around `HistoryRecord`. `schemas/history.json` lists `bug_id`
  as optional because single-ID records omit it.
- `bug_id` is the requested ID. The client compares it with the `id` the server
  returned: an empty `bugs` list is `NotFound`, a different `id` is `DataIntegrity`,
  and an absent `id` is taken as the requested bug, as ADR 0049 does for comments.
- `--field` filters on the client. Both sides of the comparison are reduced to one
  key: lowercase, then existing aliases, then the REST spelling Bugzilla uses in
  history (`bug_status` becomes `status`, `bug_group` becomes `groups`). Output keeps
  the server's name. A name that matches nothing is not an error.

## Consequences

- An empty `bugs` list used to print `No history for bug #N.` and exit 0. It now exits
  2, for single-ID calls too. A bug with no changes is unaffected: Bugzilla returns
  its row with an empty `history` array.
- Consumers that validate against a stored copy of the closed schema must refresh it
  before reading multi-bug output. `SCHEMA_VERSION` moves to 4.0.13 (ADR 0007).
- `--permissive` failures appear only on stderr, so stdout alone cannot separate an
  unreadable bug from one without matching changes. ADR 0049 accepts the same limit.
- JSON output costs up to two requests per bug. Comment correlation stays best-effort
  under ADR 0008 and never aborts the command. It is skipped for a bug whose changes
  are all filtered out.
- A misspelled `--field` yields an empty result with exit 0.

## Considered & rejected

- **Add `bug_id: Option<u64>` to `HistoryRecord`.** verified: `src/types/bug.rs:360`
  declares a public struct with public fields and no `#[non_exhaustive]`, so a new
  field breaks every external struct literal.
- **Emit `bug_id` on single-ID records too.** judgment: the issue requires unchanged
  single-ID output.
- **Group multi-bug JSON by bug.** judgment: consumers would need a second record
  shape, and `comment list` already set the flat precedent.
- **Reject unknown `--field` names against the server's field list.** verified:
  `Bugzilla/WebService/Bug.pm` `sub history` in the Bugzilla 5.0 and 5.3 test images
  passes through activity names such as `attachments.isobsolete` that are not bug
  fields, so the check would refuse valid filters. It would also cost a request.
- **Compare names without the REST spelling step.** verified: the same `sub history`
  maps `bug_group` to `groups` and `bug_file_loc` to `url`, so the existing `group`
  and `file_loc` aliases would match nothing.
- **Keep one process per bug.** judgment: repeated startup, credential lookup and TLS
  setup is the cost the issue asks to remove.

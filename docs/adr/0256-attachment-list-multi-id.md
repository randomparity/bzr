# ADR 0256: List attachments for several bugs with a list-only identity check

## Status

Accepted (2026-12-24), under the approved #1446 scope. Applies ADR 0049 (sequential
multi-ID reads) and follows ADR 0255 (`bug history`).

## Context

`attachment list` takes one bug. Reading several needs a record's bug to be right, because
flat JSON has nothing else to attribute it with. Today the client takes the first entry of
the REST `bugs` map whatever its key, and reads a missing XML-RPC entry as "no
attachments". `attachment download --bug` uses the same client call, and its behavior is
outside this change.

## Decision

- Read the IDs as ADR 0049 does: one client, one request at a time, argument order,
  duplicates kept. `comment list` and `attachment list` share one per-bug loop and one
  rule that keeps `bug_id` through `--fields` and `--exclude-fields` on a multi-ID call.
- Identity is checked in a separate client call that only `attachment list` uses. No entry
  for the requested bug is `NotFound` (exit 2). A record whose `bug_id` names another bug is
  `DataIntegrity` (exit 10), which `--permissive` never skips.
- The checks apply to one ID as well as several (operator decision on #1446).
- A record without `bug_id` belongs to the requested bug. With several IDs the command fills
  it in; with one ID it stays `null`, so successful single-ID output does not change.

## Consequences

- With one ID, an answer for another bug used to be listed at exit 0 and now exits 2 or 10.
  A missing XML-RPC entry used to print an empty list and now exits 2. An empty REST `bugs`
  map without a flat list moves from exit 8 to 2.
- Stock Bugzilla 5.0, 5.2 and 5.3 always key the requested bug and raise an API error for a
  missing or inaccessible one, so these exits need a non-standard server or proxy.
- `attachment download --bug` still accepts such answers.
- `--permissive` failures appear only on stderr, as ADR 0049 accepts.

## Considered & rejected

- **Check identity in `get_attachments`.** verified: `src/commands/attachment/download.rs`
  calls it for `--bug`, so the check would change download, which the scope excludes.
- **Check only when several IDs are given.** judgment: the same server answer would succeed
  for one ID and fail for two. The operator chose the uniform rule.
- **Fill `bug_id` for one ID too.** judgment: it changes successful single-ID output for no
  gain; `schemas/attachment.json` allows `null`.
- **Send several IDs in one XML-RPC call.** judgment: ADR 0049 rejected it because REST
  cannot match it and per-bug errors are lost.
- **Keep one process per bug.** judgment: repeated startup and TLS setup is the cost the
  issue asks to remove.

# 0292 — Undo confirmed updates from a receipt

## Status

Accepted for #1508.

## Context

An interrupted update can leave a useful receipt prefix while hiding a completed
write. A dependency change can even invalidate an earlier row in the same file.

## Decision

Use `bzr bug undo PATH` on a trusted, complete v1 receipt. Check the selected
server, then preflight the entire file online even for a preview. Apply the
[measured field policy](0288-undo-field-evidence.md) individually to each bug.
Report skipped fields by name. A stale target refuses the batch with collision
evidence. Stop after a failed or uncertain write and distinguish untouched rows.

## Consequences

The command needs working credentials and REST. It refuses incomplete files,
files over 64 MiB and batches over 1,000 bugs. Operators must protect receipts
against edits. An inverse is a new write which can send mail. It leaves history
and comments in place. Second-resolution clocks and the gap between reading and
writing limit concurrency protection. Earlier writes may stand after failure.

## Considered & rejected

- Fold into `bug update`. judgment: mixing a file-driven inverse with explicit
  IDs, editing options and regular update preview rules invites mistakes.
- Replay the confirmed prefix. verified: [0286](0286-incremental-update-receipts.md)
  allows an unrecorded write after that prefix.
- Keep manual repair. judgment: repeatedly reconstructing seven common triage
  fields across many bugs makes transcription errors more likely.

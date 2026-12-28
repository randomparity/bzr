# ADR 0289 — Report evidence for refused bug updates

## Status

Accepted, 2026-12-28.

## Context

A timestamp mismatch already determines the outcome of a guarded update.
An operator deciding whether to propose another edit needs the visible history
and new comment identities. Either read can fail independently.

## Decision

On mismatch, the shared guard reads both sources with the caller's credentials.
Return the same evidence object on a collision error and in a failed update row.
Keep fields and comments separate. Each reports available records, an empty
visible result, or unavailability with a reason. Include comment metadata only.
A missing XML-RPC comments member is a malformed result, as distinct from an
explicit empty array.

## Consequences

A refused edit can take two extra logical reads per collision, subject to normal
transport retries. Reads can race with further edits. Empty evidence cannot rule
out hidden comments or changes Bugzilla does not record. Existing collision
codes, preflight order and receipt semantics remain intact. Rust consumers
constructing the collision variant must provide its new evidence member.

## Considered & rejected

- Keep timestamps alone. verified: #1501 requires authors and changed values.
- Fail the command with a history error. verified: #1501 requires collision
  and partial-batch exit codes even if evidence is unavailable.
- Render separate formats in the two callers. judgment: duplicated rules for
  omissions and partial failures would complicate reuse by #1508.

# 0291 — Validate collision evidence before attribution

## Status

Accepted for #1587. Activation belongs to #1501.

## Context

A collision report attributes activity to people. The ordinary readers can accept a
history row without an ID and an XML-RPC bug entry without a comments member.
Once a map has collapsed repeated names, the caller cannot check which bug was named.

## Decision

Keep strict validation in dedicated client reads. Reject ambiguous records before
attribution. Distinguish malformed XML-RPC evidence from transport failures so
Hybrid cannot replace it with a possibly different view of the thread (ADR 0059).
Omit body previews from these diagnostics. Preserve decoded server errors.

For ordinary XML-RPC reads, an acknowledged bug with no comments member also
fails decoding. Only an explicit empty array establishes an empty thread.

## Consequences

Ordinary callers can now receive a deserialization error for the missing member.
Listing can abort even under permissive mode, cloning can stop before creation,
and private attachment handling can fail after upload. History correlation warns.
Ordinary reads keep existing wrong-type fallback. The private readers compile in unit tests
until #1501 supplies their first caller. That caller owns filtering and reporting.

## Considered & rejected

- Leave validation to the command. **verified:** At 8c75a90a,
  `src/client/resources/bug.rs:169–194` returns only the first history row.
- Require strict evidence throughout ordinary reads. **judgment:** This would
  unnecessarily change compatibility for callers outside collision reporting.

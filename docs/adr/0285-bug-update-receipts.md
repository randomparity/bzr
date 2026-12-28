# 0285 — Report bug writes separately from their receipts

## Status

Accepted for [#1538](https://github.com/randomparity/bzr/issues/1538).

## Context

A bug update may add work time or post a comment. A second request to recover
a missing response can repeat that effect. A successful write can also precede
a failed attempt to tag its comment. The existing batch lists describe the
whole operation and cannot represent both facts on their own.

## Decision

Add an ordered `updates` array to the existing result payload, including single
writes and partial tag failures. A single write error carries it under `error`
on stderr. Keep the batch error summary on stderr and the detail on stdout
([0014](0014-structured-error-detail-keys.md)).

Each entry identifies one attempted bug ID and has an `outcome` and a required
`receipt`. A confirmed write has either the server's `changes` and
`last_change_time` or an explicit null receipt. A failed or unknown write
has a null receipt. Acceptance comes from the mutation response, independent of
the optional field data. An explicit refusal differs from a communication
failure that leaves the write in doubt. No outcome grants permission to replay.

## Consequences

An ID can appear both in `failed` with step `comment_tags` and as confirmed
in `updates`. A confirmed empty changes map differs from missing evidence.
End-of-run output consumes memory proportional to the returned changes. It can
include private field values and can be lost on interruption. #1539 owns files.

## Considered & rejected

- **Keep only the old lists.** verified: at cdbe6d28,
  `git grep -A5 'struct BatchResult' cdbe6d28 -- src/output/resources/bug.rs`
  shows ID and failure vectors with no field values.
- **Use a singular object for one write.** judgment: one array shape makes
  processing receipts simpler for callers that handle both forms.
- **Read the bug again.** judgment: later state cannot establish which values
  this attempt changed when another writer intervenes.

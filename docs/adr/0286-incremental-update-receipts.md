# 0286 — Save a prefix of update receipts

## Status

Accepted for [#1539](https://github.com/randomparity/bzr/issues/1539).

## Context

An operator needs evidence of earlier bug writes while a batch or a comment
tag is still running. Terminal JSON arrives at the end. Repeating a write
can post a second comment.

## Decision

With `--receipt-file PATH`, exclusively create a new file in an operator-chosen private directory after preflight
and confirmation. Write a version 1 JSON Lines header with the client server
base and ordered target IDs. Refuse logins, queries and fragments. Flush the
header before writes and one [ADR 0285](0285-bug-update-receipts.md) record after
each Bug.update response or error, before tags and later bugs.

## Consequences

The complete lines survive process interruption. A missing result may hide
a completed write. A local failure stops later bugs but cannot undo a write
or replace its server error. The file can contain private field values.
Consumers need both the header and ordered records to assess completeness.

## Considered & rejected

- **Leave only final output.** verified: `git show 3f812e0f:src/commands/bug/update/execute.rs`
  shows `update_batch` emits its result after the loop.
- **Replace a JSON document per result.** judgment: rewriting earlier records
  and coordinating file replacement complicate recovery for a sequential writer.

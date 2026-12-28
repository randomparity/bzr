# 0290 — Report skipped comment tags on unconfirmed updates

## Status

Accepted for [#1585](https://github.com/randomparity/bzr/issues/1585).

## Context

After HTTP 202 the latest visible comment can predate the update.
Reading it and adding tags could modify someone else's comment.

## Decision

Require confirmation before the follow-up lookup and tag write. When a
successful response leaves the write unknown and tags were requested,
report the skipped step under `failed` as `comment_tags` and exit 11.
Keep the original write outcome and receipt under [0285](0285-bug-update-receipts.md).
A primary error continues to use its existing error path.

## Consequences

Automation must check the outcome before acting on a partial result.
Inspect history, identify the intended comment and check its tags before
adding missing ones. Replaying the update can duplicate a comment.
Confirmation still leaves a race with another poster during lookup.

## Considered & rejected

- **Keep tagging by recency after 202.** verified: at 8c75a90a,
  `src/commands/bug/update/execute.rs:91–118,148–172` selects by count
  before checking confirmation, with no link to this write.
- **Skip silently or warn with exit zero.** judgment: a caller checking
  status alone could miss the incomplete operation.
- **Require field changes as proof.** verified: ADR 0285 allows confirmed
  writes with a null receipt.

# 0178: Preserve empty comment-tag search while rejecting dot selectors

## Status
Accepted

## Context
Issue #1191 requires safe REST selectors without changing existing empty tag searches.
Field lookup already rejects empty and dot identifiers after alias resolution.

## Decision
Keep the existing raw request branch exclusively for empty comment-tag queries.
Use encode_rest_identifier and propagate its error for nonempty tag queries.
Keep field validation unchanged. Validation remains owned by the client resource.

## Consequences
Whole dot queries fail locally with exit 7 through the CLI. Empty queries retain
their trailing-slash request and do not acquire alternate authentication fallback.
Ordinary query encoding and field aliases retain their existing behavior.

## Considered & rejected
- Reject empty tag queries too. judgment: conflicts with the required preservation
  of existing empty search behavior.
- Add a second dot-validation policy locally. judgment: duplicating the shared
  identifier policy increases maintenance for no required behavior.
- Leave the broad fallback unchanged. verified: inspection of search_comment_tags
  at commit 32364f096576e894417e306a4cb36e363b1ac954 shows every rejected identifier
  enters the raw request branch, including dots.

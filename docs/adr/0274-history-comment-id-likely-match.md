# ADR 0274: Treat a history `comment_id` as a likely match

## Status

Accepted (2026-12-26), under the approved #1487 scope. Corrects one claim of
[ADR 0008](0008-bug-history-flattened-change-records.md), decision 3 and its consequences:
that the comment join "can miss but never produce a wrong id". The rest of ADR 0008 stands,
and [ADR 0255](0255-bug-history-multi-id.md) applies the same join to several bugs.

## Context

`bug history` finds the `comment_id` of a change by author and timestamp. Bugzilla stores
whole seconds and records no link between a field change and the comment posted with it. One
update that carries both gives them the same timestamp. So do two requests by the same person
within that second, one with a comment and one with a change. The history and comment APIs return
the same data for both cases, so no client rule can separate them. Issue #1487 records such a
collision: a work-time comment was reported as the comment of two unrelated field changes.

When several comments matched, bzr reported the smallest ID, which was a guess.

## Decision

- `comment_id` is the ID of the only comment with the change's author and second.
- When several comments match, `comment_id` is null on every record of that history entry.
- The CLI reference, the schema and the skills call the value a likely match, not a certain one.

## Consequences

- One unrelated comment in the same second is still reported. The operator accepted this; a unit
  test records it as a known limit.
- An update that carried a comment now reports null when the same person posted another comment
  in that second. bzr reports nothing instead of guessing.
- A comment that the caller may not read cannot be counted. A match can look unique to one
  account and ambiguous to another.
- A caller without credentials can get null for every change. Some servers remove the email
  domain from comment authors for such callers, but not from the names in the history, so the
  authors never compare equal. Bugzilla 5.3 does this when `use_email_as_login` is on, and 5.0
  and 5.2 when `webservice_email_filter` is on. bzr does not guess at shortened names.
- Changes to a comment's privacy are out of scope. For such a change, Bugzilla's JSON history
  names the affected comment in `changes[].comment.comment_id`. bzr does not read that field, so
  it can report another comment.
- The record keeps its shape. `SCHEMA_VERSION` moves to 4.0.19 because the published text and
  the meaning of null changed. ADR 0008 calls a change of `comment_id` semantics breaking; this
  one is a patch because null was always a valid value that consumers must handle.

## Considered & rejected

- **Document the limit and keep the smallest ID.** judgment: rejected by the operator; with
  several matches the smallest ID is a guess.
- **Always report null.** judgment: rejected by the operator; it loses the common case of one
  update with a change and a comment.
- **Decide from the text or order of the comments.** verified: `Bugzilla/Bug.pm` in upstream
  Bugzilla writes one timestamp to both rows and stores no reference between them, so any such
  rule would also be a guess.

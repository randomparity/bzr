# ADR 0279 — Confirm one relationship at a time

## Status

Accepted for #754 on 2026-12-27.

## Context

A triager may find an earlier fix, a duplicate, or a real dependency.
Similarity alone cannot tell us which report, if either, should change.

## Decision

Bundle `bzr-find-related`. Combine ranked candidates, a summary substring
search across states and direct links. Keep the choice with the user.
Preview a single dependency or duplicate change, confirm its direction
and impact, recheck both reports and guard the bug being updated.

## Consequences

Closed duplicate reports can appear alongside their originals. Visibility
and server limits constrain the results. The user can decline a write.
Confirmation is an agent instruction. The CLI guard checks one timestamp
before the write and leaves a race with concurrent edits.

## Considered & rejected

- **Leave triage to existing skills.** judgment: the triager would have to
  reconstruct the search and relate it to the intended change.
- **Use only ranked candidates.** verified: [ADR 0278](0278-possible-duplicates.md)
  explains how the original can take the place of a matching closed duplicate.
- **Add a See Also option.** verified: the operator selected dependencies
  and duplicate marks in the [scope decision][decision].

[decision]: https://github.com/randomparity/bzr/issues/754#issuecomment-8121758690

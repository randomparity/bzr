# ADR 0283 — Report incomplete blocker paths separately from open bugs

## Status

Accepted

## Context

A visible prerequisite can lead to a bug the reader cannot see. Treating that branch as
empty can make the first bug appear ready to work on (#1507).

## Decision

Give `bug blockers` its own result. Read strict single-ID adjacency as in ADR 0024.
For each credentialed 102, ask for fresh proof with the current credential. Report
inaccessible only after proof or for anonymous access. If proof fails, report
undetermined and the reason category. Retain failures and limits alongside the visible
paths, so a caller can interpret the partial result without parsing stderr.

Use Bugzilla's explicit empty resolution to recognize open bugs across custom status
names. Keep missing resolution distinct internally. Continue normalizing empty details
for existing `bug adjacency` consumers.

## Consequences

The reader can distinguish a complete empty report from an unknown answer. The CLI
makes at most 100 sequential bug reads and up to one proof per read after connection.
Observations can differ in time. One shortest path per bug keeps shared dependencies
readable but omits alternate routes.

## Considered & rejected

- Keep using `bug links`. verified: ADRs 0006 and 0060 deliberately permit omitted
  related bugs and the records have no parent.
- Change `bug adjacency` to return unproven denials. verified: ADR 0024 requires the
  existing command to fail in this case.
- Print paths for each route. judgment: a graph of shared prerequisites can make this
  output too expensive to read.

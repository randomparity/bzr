# 0300. Isolate collision writes within the active replay

## Status

Accepted

## Context

#1523 needs real edits between two release checks that depend on one journal (ADR 0297).

## Decision

Save the freshly verified active-triage boundary of this run. Restore it after the
collision attempt and compare the journal and both bugs before resuming. Retain
ADR 0299's explicit local restore as a separate entry to the same assertions.

## Consequences

The replay restarts its stack and temporarily holds a private copy of state.
A failed probe or rollback fails the run. Focused results cannot qualify a candidate.

## Considered & rejected

- **Keep functional coverage alone.** judgment: misses the triaged case.
- **Edit the field back.** judgment: leaves misleading history and a comment.
- **Replay a second project.** judgment: extra provisioning for one short check.

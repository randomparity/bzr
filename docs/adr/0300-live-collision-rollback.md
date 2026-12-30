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

- **Keep functional coverage alone.** verified: at 90032520,
  `tests/functional/phases/09b-bug-collision.sh:119–143` creates its own bug.
- **Edit the field back.** verified: #1523 requires restoration. An inverse
  update cannot meet the baseline history and comment checks in Success 3 of
  the [spec](../workflow/specs/2026-12-29-live-collision-design.md).
- **Replay a second project.** judgment: extra provisioning for one short check.

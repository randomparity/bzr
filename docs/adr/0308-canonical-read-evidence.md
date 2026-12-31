# 0308. Check canonical release reads independently of the CLI

## Status

Accepted

## Context

An installed workflow could change the very bugs it reports. #1531 needs
evidence from the disposable project while its journal is stationary.

## Decision

Bracket the two installed workflows with independent observations from
the run's Compose project. Compare MariaDB extended table checksums for
bugs, activity, dependencies, flags, comments and attachments. Compare
the private profile after setup. Refuse missing evidence or differences.

## Consequences

The checks depend on the pinned database schema. They detect persisted
changes across each interval, including changes outside the report scope.
Checksums are a regression signal with possible collisions. They do not
audit transient operations or volatile access bookkeeping.

## Considered & rejected

- **Keep only strict acceptance.** verified: At `6f0766f6`,
  `tests/live/live_test.py` calls acceptance before the candidate reads.
  No later checkpoint covers changes at cleanup.
- **Repeat reads through the CLI.** judgment: A reporting defect could hide
  the same change twice. An independent comparison costs two queries per stop.

# Check the evidence for payments departures

For #1528, leaving the query does not imply a fix. Exercise the distinctions in
[ADR 0281](../../adr/0281-query-departures.md) using the verified snapshots in
[#1527](2026-12-30-live-query-diff-design.md). Another replay would split the
evidence across journals. The existing runner already owns both stops.

## Global Constraints

Use one pinned bzr-live replay and one selected candidate on macOS and Linux.
Keep standard-library Python, uv 3.13 for canonical checks and existing offline
interpreters. Preserve smoke, focused checks and the functional matrix.

## Success

1. Keep both original comparisons. At cleanup compare Rosa's unchanged 4.0
   snapshot again with `--explain-left`. Require the same membership and
   retained changes, no limit and exactly ten visible departures in ID order.
   For each reviewed mover, check current state against its own view. Require
   one recorded milestone edit strictly after its saved observation, matching
   direct history including time. The pinned canonical events at lines
   1356–1365 identify Rosa Marin and the new milestone pay-m-4-1. The
   analysis snapshot and direct history establish the old pay-m-4-0 value.
2. Separately at analysis, after the #1527 control, capture payments 4.0
   as Chloe Martin, a synthetic reader with no groups. Confirm access to
   gateway-currency-with-no-minor-unit-is-c. As Rosa add partner-restricted.
   Prove Rosa still sees the same milestone under restriction and Chloe
   receives an access denial. Require just this departure with only its ID
   and inaccessible outcome, no other differences, cause or private details.
3. Follow [ADR 0300](../../adr/0300-live-collision-rollback.md) using the
   analysis save. Restore after the visibility attempt even on failure.
   Verify the journal, reader access and observations, Rosa's original
   evidence and the saved files before grants. Fail on probe or restore error.
4. Require distinct completion evidence at both boundaries in the shared
   weekly and packaged candidate walkthrough. Stop on failure or missing
   evidence and retain unconditional private project cleanup.

## Failure model

- Actors and deployments — local operators and weekly or packaged release CI
  using disposable canonical projects.
- Invariants and assets — verified identities, journal, original snapshots,
  real access loss, correct history, private keys and restricted information.
- Accepted failures — same-second edits cannot prove a later event and fail
  this check. Concurrent outside writes fall outside the isolated deployment.
- Covered elsewhere — #1509 owns request limits and other lookup outcomes.
  #1518 and #1520 own the replay lifecycle and publication gate.

## Threat model

- Added boundaries — reader profile, denial and explanation output. Widened
  boundaries — existing candidate commands, synthetic keys and restore.
- Actors — trust the pinned project, selected program to execute and operator.
  Treat server data, files and command replies as fallible and private.
- Controls — run-owned paths and loopback endpoint, environment keys,
  verified identities, fixed argument vectors, strict JSON checks, fixed
  failure labels, no raw output or uploaded state. The walkthrough checks
  candidate digests around boundary calls and removes the disposable project.
- Out of scope — hostile host or executable with access to the run directory.
  Both are trusted to run the existing fixture.

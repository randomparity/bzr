# Compare the payments queries across one cleanup

For #1527 a saved limit can conceal most matches. Use the complete scans in
[ADR 0280](../../adr/0280-query-snapshots.md) at both accepted boundaries.
Keep #1517's independently paged membership proof intact. Its per-boundary
temporary profiles cannot carry one unchanged pair of definitions.

## Global Constraints

Keep the pinned bzr-live replay and selected executable on macOS and Linux.
Use standard-library Python, uv 3.13 for the fixture and existing offline
test interpreters. Preserve the functional matrix, smoke and focused runs.

## Success

1. After #1524 restores analysis, use one private Rosa profile for payments
   milestones 4.0 and 4.1, each with saved limit 3. Check the two snapshots
   against reviewed journal IDs and paginated direct timestamps (37/0).
   Protect profile and baselines outside restored state. Compare copies
   marked incomplete or short one row with the original count. Require the
   CLI's input error with no comparison even if diagnostics precede it.
2. Reuse the analysis save under [ADR 0300](../../adr/0300-live-collision-rollback.md).
   From three distinct future movers, seed one into 4.1, capture a separate
   4.0 snapshot, swap that bug with a second and add just a comment to the
   third. Confirm the comment and unchanged field history. Require exactly
   one arrival, one departure and one retained change with advancing time.
   Restore on success or failure and verify journal, three targets and
   original 37/0 observations before grants. Either failure stops replay.
3. At cleanup match the unchanged originals against both new direct reads
   (27/10). Expect exactly the same ten reviewed IDs to leave 4.0 and enter
   4.1. Intersect the declared post-analysis bug targets with retained
   aliases, collapsing repeated events. Require those timestamps to advance
   and the other retained timestamps to stay equal. Compare sorted groups
   including both observed times, with no missing, extra or duplicate rows.
4. Require explicit completion at both stops in the shared weekly and release
   walkthrough. Keep one candidate and fixture, fail before further work
   on bad evidence, and retain the runner's unconditional private cleanup.

## Failure model

- Actors and deployments — local operators, weekly CI and packaged-release CI
  on a fresh private project.
- Invariants and assets — one replay, same endpoint, actor, definitions,
  complete membership, second-resolution times, intact rollback, private data.
- Accepted failures — an indistinguishable same-second change fails the run.
  Concurrent external edits are outside this isolated scenario.
- Covered elsewhere — #1505 owns scan semantics, #1518 and #1520 own the
  lifecycle and gates. #1528 covers reasons. ADR 0023 owns weekly data.

## Threat model

- Added boundaries — CLI snapshots and comparison JSON enter the checker.
  The existing private credential and checkpoint paths gain one probe.
- Actors — trust the operator, pinned fixture and selected build to execute.
  Treat subprocess replies, server content and files as fallible and private.
- Controls — fixed argument vectors and run-owned paths, environment key,
  same Rosa key verified by the fresh payments profile at each boundary,
  candidate digest, typed exact evidence and fixed
  failure labels. Expose no raw output, keys or snapshots.
- Out of scope — a malicious executable with host access. The runner already
  requires a trusted candidate. Use no personal profiles or checkpoints.

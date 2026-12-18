# 0218: Isolate functional version lifetimes

## Status

Proposed; operator Decisions 57, 61, 69, 81, 82 and 100 approve verified sequencing without init.

## Context

Concurrent large-attachment coverage exhausted the 8 GiB no-swap guest.
Init alone did not prevent OOM kills. Sequencing with init prevented OOM,
but every version failed a large REST bug-batch transfer. Captured errors
coincided with SizeLimit retirement after the first response. A matched
5.2 control without init passed, supporting but not proving that relationship.

## Decision

Leave container startup unchanged from main and run complete versions
sequentially. Build once and require the existing setup stop command to verify
removal before the next version, even with inherited KEEP. Set KEEP only for
the inner suite invocation so the matrix owns the first shutdown check.
Standalone warning-only cleanup and inner file cleanup remain unchanged. Aggregate failures;
failed shutdown prevents later starts and reports their coverage as not run.
Stop must obtain a successful complete-name inventory and find the exact selected
name absent. Listing failure is unverified removal; an exact survivor is refused
removal. Similar names, including case-only neighbors under nocasematch, do not
prevent success. Literal case-sensitive equality governs the comparison. This implements ADR 0067’s honest
stop-status decision without changing startup, removal policy or name selection.
The captured listing is scanned in memory, without a here-string or temporary
input file whose setup failure could bypass survivor detection.
No transfer retries, fixture changes, worker limits or host settings are added.

## Consequences

Only one matrix-owned server pool is live at a time. The inner runner owns
fixtures; the matrix owns inter-version teardown. Ordinary failures permit
later results after verified shutdown. Overall duration may increase.
Workers retain the original image policy; isolation bounds simultaneous server
lifetimes rather than changing recycling. The full integrated three-version
matrix must still pass with no OOM kills before this is a verified solution.
Signals wait for foreground work before cleanup.

## Considered & rejected

- **Init alone.** verified: original matrix at f0235077 exited 2 after 505 seconds
  with 18 new guest OOM kills and eight large-transfer failures.
- **Sequencing with init.** verified: original matrix at 684550b3 exited 2 after
  1209.78 seconds with zero new OOM kills and three REST bug-batch failures.
  Its matched no-init 5.2 control passed 757 tests after 465.38 seconds without
  OOM; one green control is diagnostic evidence, not a final gate.
- **Retire every worker after every request.** judgment: adds lifecycle policy and
  replenishment cost beyond the approved lifetime isolation.
- **Change host capacity, worker limits or fixtures.** judgment: outside the approved
  design and unnecessary to measure whole-version isolation.

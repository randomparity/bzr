# 0218: Isolate functional version lifetimes

## Status

Proposed; revised by operator Decision 57 for #1387.

## Context

Apache2::SizeLimit 0.97 distinguishes workers using parent PID > 1. Runtime init
corrects that classification, but the unchanged concurrent matrix at f0235077
still produced 18 guest OOM kills and 8 transfer failures. Completed requests
left substantial retained worker allocations below the existing size ceiling.

## Decision

Keep runtime init and run the complete supported versions sequentially. Build
once, and require the existing setup stop command to verify removal before
starting the next version, even with inherited KEEP. Preserve aggregate failures;
failed shutdown prevents subsequent starts and exposes incomplete coverage.

## Consequences

Only one matrix-owned server pool is live at a time. The existing inner runner
still owns fixtures; the matrix owns inter-version teardown. A version's failure
can coexist with later test results after verified cleanup. Overall duration may
increase; isolated duration/memory must be measured, not inferred from the failed
concurrent run. Signals wait for foreground work before cleanup. No new host
requirements, runtime settings, worker limits or configuration knobs are added.

## Considered & rejected

- **Init-only concurrent execution.** verified: original make functional-test-all
  at f0235077 exited 2 after 505 seconds, with guest OOM counter 30 to 48 and
  eight large-transfer failures on the approved 8 GiB no-swap guest.
- **Retire each worker after each request.** judgment: introduces additional server
  lifecycle policy and replenishment cost before proving the simpler scheduler.
- **Change host capacity, worker limits or fixtures.** judgment: outside the approved
  design and unnecessary to measure whole-version isolation.

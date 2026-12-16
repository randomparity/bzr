# Adaptive credential helper polling

## Problem

In [#1186](https://github.com/randomparity/bzr/issues/1186#issuecomment-7519504215),
a helper printing immediately took 13.72 ms on average through `run`. The fixed 10 ms
sleep dominated that result. A constant 1 ms sleep would also wake a long-running
lookup more often throughout its wait.

## Design and success

For #1272, keep the timer in `src/credentials/command.rs` where `collect` already checks
the process and drains the pipe. Track the previous wait and buffered byte count locally.
The buffer only grows. At the existing sleep point, request 1 ms initially and whenever
its size has grown since the last sleep. Otherwise double the delay up to 10 ms.
An idle sequence therefore requests 1, 2, 4, 8, 10, 10 ms. Neither EOF nor an interrupted
read is new output. Continue draining available bytes without an intervening sleep.

Keep the 30-second active deadline and suspension accounting from
[ADR 0148](../../adr/0148-credential-helper-job-control.md). Preserve the existing success,
failure, cancellation and cleanup paths. No change to signaling (#1270) or callers.

## Global Constraints

Rust 1.89.0, current-thread Tokio, no new dependencies or threads. Keep the shared
collector on Linux, macOS and Windows.

## Failure model

- Actors and deployments — local CLI users and CI with a configured helper, with or
  without a controlling terminal.
- Invariants and assets — one cached attempt, bounded private output, successful exit
  plus EOF, prompt cancellation cleanup, active deadline and terminal ownership.
- Accepted failures — scheduler and timer granularity can lengthen requested sleeps.
  Output arriving in bursts restarts the short waits. A quiet period reaches the old
  cadence after four short waits.
- Covered elsewhere — job control by ADR 0148 and #1270, descendant cleanup by #1025.

## Existing trust boundaries

- The operator selects a trusted named-server command. Its stdout remains untrusted.
  No added or widened boundary.
- Keep the 16 KiB limit, single-value validation and existing errors without reporting
  output contents. Polling uses only length.
- Signaling remains with the existing lifecycle implementation under #1270.

## Verification

Test delays and resets deterministically. Compare `run` wall time for immediate and
50 ms synthetic helpers and parent CPU during a 5 s wait against the fixed interval
and #1186. Report samples separately from requested delays. Exercise the existing
deadline, cancellation, terminal and command-backed authentication tests.

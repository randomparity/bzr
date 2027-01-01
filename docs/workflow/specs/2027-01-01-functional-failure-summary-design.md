# Identify failed functional tests in the final summary

## Problem

A truncated Bugzilla run left maintainers with one failure and no ID during #1527.
Issue #1614 asks for enough information at the end to investigate regressions in
CLI behavior across REST and XML-RPC. The original failure remains unexplained.

## Scope

Extend the existing harness without moving ownership. In `tests/functional/lib.sh`,
retain the stable ID validated by `test_begin` (ADR 0029). Record a failure when
rendering the final result. This avoids undoing tentative failures when
`compare-lib.sh` applies an expected gap. Flush pending results before the summary.
Carry cumulative failed IDs alongside counters and seen IDs in the private
NUL-delimited state read by `run-tests.sh` (ADR 0121). Keep the CLI, assertions,
individual results, GitHub comparison table and cleanup unchanged.

### Failure model

- Actors and deployments — developers and CI running repository Bash phases locally
  or against disposable Bugzilla instances.
- Invariants and assets at stake — accurate results, stable IDs, private diagnostics.
- Accepted failure classes — fatal phase exits can preempt the summary as today.
  Preserving the exit and cleanup avoids presenting partial totals as a complete run.
- Covered elsewhere — duplicate test starts and slug syntax by `make check-functional-test-ids`
  and runtime validation, phase isolation by ADR 0121.

## Success

For runs reaching `test_summary`, print each failed ID once alongside totals, with
no descriptions, reasons or captures in the list. Omit the list on success.
Preserve counts, skips, comparison gaps, exit status and cleanup (#1614).

## Validation

Extend `tools/functional-phase-tests.sh`. Run `bash tools/functional-phase-tests.sh`
for each focused test. The existing counts alone miss lost identities.

- Mode: focused-test. Counted run with failures in separated phases and repeated
  assertions initially lacks the exact ID list. Check totals, exit, cleanup, private
  text absence and the green control.
- Mode: focused-test. Malformed state initially escapes detection.
  Observations: each phase read follows the prior accepted state, reading counters,
  seen IDs and failed IDs once before assignment.
  Agreement: preserve the failed prefix exactly. Add distinct, complete IDs from
  this phase's new seen IDs matching its failure count increase.
  Invalidated by: lost history, malformed, duplicate, unseen or miscounted IDs.
  Refusal: corrupt each in a later phase and require rejection before summary,
  without echoing the payload, with parent cleanup.
- Mode: focused-test. Comparison initially lacks failed IDs. Check both gap conversions
  and pending failures flushed by the next test start or by the summary. Check the
  exact prefixed IDs, totals and status in an isolated comparison run.

Save complete `make functional-test` output privately. If the bz50 failure recurs,
isolate its ID and cause before proposing behavior changes. A rerun cannot explain it.

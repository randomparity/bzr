# ADR 0180: Dispatch owns redaction cleanup

## Status

Accepted

## Context

Issue #1196 identifies a caller cleanup obligation after dispatch errors. The operator approved
an automatic cleanup and public dispatch contract change, subject to independent design review.

## Decision

Dispatch returns DispatchError with an owned, already-redacted Display message and the existing
exit code, error type and structured details. It retains no BzrError or source chain. A private
scope guard clears thread-local credentials at entry and on exit, including cancellation.
Remove the manual cleanup hook. Supersede ADR 0016's dispatch error lifetime contract; its
current-thread, marker, minimum bare-key length and direct-client limitations remain unchanged.

## Consequences

Library callers migrate from BzrError results to DispatchError results and no longer perform
cleanup. Error Display remains stable across sequential dispatches. Typed raw-error matching
and source traversal are not offered by the dispatch boundary; internal commands keep BzrError.
Binary output formats and error metadata remain unchanged. The ADR index row is campaign-owned.

## Considered & rejected

- **Returned credential guard.** judgment: retains a secret until the consumer drops the error
  and needs context restoration to avoid affecting a later dispatch during formatting.
- **Render-and-clear helper.** judgment: discarded errors still require an explicit caller action.
- **Keep underlying BzrError.** judgment: unnecessary for the final output contract and exposes
  a temptation to render raw payloads after context cleanup.

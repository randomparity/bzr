# Dispatch redaction ownership (#1196)

## Problem and scope

A dispatch failure leaves the active key registered until the caller explicitly clears it.
The approved contract change makes dispatch own cleanup and its returned error own a stable
redacted display. Charter: #1196 WORK:SCOPE q1196-54a5ff4f. Full-spec, M, denominator 250.
The current-thread sequential runtime remains required.

## Architecture and success

Return `Result<(), error::DispatchError>` from public dispatch. Capture the existing
`BzrError` Display string, exit code, error type and structured details before clearing the
context. DispatchError contains only those owned output values, implements Display and Error,
and exposes exit_code, error_type and structured_detail. It has no underlying-error accessor
or Error::source chain. No raw payload or credential is retained for later rendering.
A crate-private scope guard clears the active key on entry and Drop, including cancellation
or unwinding. All early errors flow through an inner dispatch function before snapshotting.
Success and failure return with no dispatch credential registered. Holding, formatting or
dropping an older error cannot mutate a later dispatch context.

Migrate binary formatting and integration helper return types; remove the public cleanup hook
and its caller obligation. Table, JSON, NDJSON, structured details, progress metadata and exit
codes remain as before. Format-resolution errors remain BzrError outside dispatch.
Decision: [ADR 0180](../../adr/0180-dispatch-error-snapshot.md), superseding ADR 0016.

## Failure model

- Actors and deployments: local CLI users and library consumers calling dispatch sequentially
  on its current OS thread; fixture servers may echo invented credentials.
- Invariants/assets: preserve final redaction and metadata; no cleanup obligation, stale
  thread key or interference from an older returned error.
- Accepted failure classes: direct-client context lifecycle, raw BzrError Debug, overlapping
  dispatch futures and parallel runtimes remain operator-owned exclusions.
- Covered elsewhere: existing marker/short-key/preview policy stays in bugzilla_auth; terminal
  escaping and JSON envelope policy stay in main; no masking-policy expansion.

## Threat model

- Boundaries added: returned dispatch error crosses library/binary boundary as owned output.
  Existing server-error-to-display boundary is retained; no network boundary is widened.
- Actors: servers control error text; local consumers control retention and display timing.
  Trust the existing credential registration and current-thread runtime policy.
- Controls: snapshot BzrError Display while active, use existing redaction policy; release
  thread context with scope guard. Expose no raw error/source path in DispatchError.
- Out of scope: direct client callers, raw Debug and unrelated XML-RPC/config/preview policy,
  under the approved operator exclusions.

## Validation

Focused tests cover automatic cleanup before display, discarded errors, success, stale entry,
retained first error after a second dispatch, metadata and binary formats. A pending dispatch
cancellation test proves guard cleanup. Deliberately disable cleanup to prove regression tests
fail, then restore. Extend the existing functional error phase for JSON/NDJSON/table error
contract on the live fixture server, including anonymous errors. Run make lint, make
check-commit before code commit, managed pre-push make test on final head, and functional-test
on the frozen commit. Documentation-only design changes need no full-suite run.

# Document redaction ownership for dispatch callers (#1077)

## Problem

Library callers of `bzr::dispatch` see a returned error before its final display.
The entry point's documentation omits the caller's cleanup obligation, which
ADR 0016 establishes for the thread-local redaction context. Existing tests
verify individual cleanup points without exercising successive calls through
the public interface.

## Contract

When dispatch succeeds it releases the redaction context before it returns.
After a failed dispatch, the caller materializes every final `Display`-based
representation of the error on the same thread and then calls
`bzr::error::clear_error_redaction_context()` on that thread before dispatching
again. A caller discarding the error still clears the context. The CLI already
follows this order in its error formatter. The dispatch entry point also clears
any prior context when starting an invocation.

Document this lifecycle in the public rustdoc for `dispatch`, with the callable
path to the existing cleanup hook. Ownership stays with the rendering caller on error and
with dispatch on success. The dispatch and cleanup APIs keep their current
signatures and implementation. Accepted ADR 0016 continues to govern the
redaction boundary. Config masking belongs to #1075 and XML-RPC and preview
masking belong to #1076.

### Failure model

- The library caller awaits CLI dispatch on one thread and has a returned
  server error whose display uses the active redaction context.
- The thread-local context must survive through materialization and release
  before the next dispatch. Release preserves the redaction already applied
  to materialized text. ADR 0016 defines which values the context masks.
- The existing ADR 0016 policy for raw Debug, direct clients, and parallel
  usage governs those paths separately.

## Verification

Use the public dispatch and cleanup entry points with wiremock on one thread.
Run two failed calls with distinct synthetic credentials, rendering each final
error before clearing on the caller side. Verify that cleanup takes effect
before the next dispatch and that the owned rendered string stays redacted.
Follow with an authenticated success and verify that it releases its context
without caller cleanup. Use a marker-free synthetic display probe to make
unexpected context retention observable. The fixture also verifies the expected
authenticated requests and successful output. Exercise the existing entry
cleanup test on a validation failure before credential registration, so the
success cleanup cannot satisfy its assertion.

Check that the focused integration test detects caller cleanup before rendering
and omitted caller cleanup. Make these controlled changes only to the synthetic
test harness, then restore the intended sequence. Run the repository lint and
test gates, verify the rendered public rustdoc, and run the functional harness against
the default Docker Bugzilla version. The mock exercises the same-process
library lifecycle; the functional harness exercises the existing CLI paths.

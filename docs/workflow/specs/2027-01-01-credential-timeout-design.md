# Synchronize the Unix helper timeout test

## Problem and decision

In #1559, a slow helper could outlast the 120 ms deadline. PR #1578
already waits for a successful direct exit before testing the pipe held by a
descendant. The opposite case can still pass without exercising closed stdout.
That leaves contributors without reliable timeout coverage for the Bugzilla CLI.

Extend the same unit test. Have a shell close stdout and wait for input on a
pipe that the test keeps open. Probe its stdout nonblockingly until EOF and
verify the child is still running. Only then start the collector's timer.
A longer sleep cannot establish EOF. A separate readiness marker adds state
when the pipe itself supplies the evidence.

## Global Constraints

Use Rust 1.89.0, existing Tokio on the current thread and Unix fixtures only.
Keep production behavior, dependencies and deadlines unchanged.

## Success

With normal startup and a controlled 180 ms delay, collection times out
without a status for the live child and with status 0 for the retained pipe.
Keep the 120 ms budget and separate two-second bounds for setup polling and
collection. Check direct cleanup and retain the existing descendant cleanup test.

## Failure model

- Actors and deployments — local and CI runners of the Unix unit tests.
- Invariants and assets at stake — correct state at timing, bounded waits and
  cleanup through the existing process group owner, including on assertion failure.
- Accepted failure classes — a stalled fixture may fail the test at its setup
  bound. This prevents an indefinite wait without disguising a setup failure.
- Covered elsewhere — credential maintainers own production behavior. ADR 0135
  and the attached descendant deadline test cover group termination.

# Report server fixture cleanup results (#1248)

## Problem

The paging and links phases run a bare container removal. With errexit enabled,
a runtime error can end the suite before it reports which fixture remains.

## Scope

Keep each removal inside its existing readiness guard in
`08b-bugs-paging.sh` and `09c-bug-links.sh`. Each phase starts a
`fixture-cleanup` test before checking its existing removal command in an
`if`. The harness qualifies that slug with the phase name and resets the
previous result. Give `test_fail` empty `BZR_STDOUT` and `BZR_STDERR` for that
call so it cannot attribute prior CLI output to cleanup. No caller or ownership change.

### Failure model

- Actors and deployments — local and CI functional runs using Docker or Podman.
- Invariants and assets at stake — a leftover CGI fixture and an inaccurate test summary.
- Accepted failure classes — removal may leave the file in place. The failed
  test identifies it, and the runner normally tears down the container.
- Covered elsewhere — existing phase checks report installation failures.
  The harness validates ID uniqueness and counts the first failure per test.

### Threat model

- Boundary inventory — no new or wider boundaries. The runner invokes the
  existing container runtime with the same arguments.
- Actors — local and CI operators trust the runtime and checkout.
- Controls — keep quoted arguments and fixed fixture paths. Report the path
  with the test result.
- Out of scope — a runtime falsely reporting success is outside this trusted setup.

## Success

For each attempted cleanup, report one PASS on zero status or one FAIL naming
the remote path on nonzero status. A failed removal must allow later tests and
the suite summary to run, with a failing suite status.

## Validation

- Mode: focused-test. Exercise both real phases in
  `tools/functional-phase-tests.sh` with successful and failing removals.
  Check both phase-qualified IDs, results, failure paths and summary status.
  Check that a previous CLI output marker stays out of the cleanup report.
  Before the fix, the cleanup results are absent and a failed removal ends
  the runner early. Run `bash tools/functional-phase-tests.sh`.
- Verify literal ID registration with `make check-functional-test-ids`.
  Run `make functional-test` against Bugzilla for the successful paths.

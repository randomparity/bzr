# Prove triage visibility and a pending attachment request

Issue #1522 needs a repeatable test of the candidate before #1529 and #1530
can rely on the fixture. The upstream test at bzr-live#168 exercises both
actors, but calling it in a developer's running project would write to that database.

## Global Constraints

Use the live smoke prerequisites on Linux or macOS, local Docker Compose with
`--wait` and `--wait-timeout`, and uv with Python 3.11 for the fixture.
Keep the Rust 1.89.0 floor and the mandatory functional matrix. Use the standard library.

## Approach

Follow [ADR 0293](../../adr/0293-live-test-isolation.md). Reuse the pinned
checkout, environment, project checks and stage reporting from `live_test.py`.
Accept a local binary explicitly, check its version against this checkout
and compare its digest before and after the test. In the disposable project
run just the pinned `tests.triage_live.TriageLive.test_triage`. A small launcher
gives each supplied login a distinct private home and passes the fixture's
inline server arguments and temporary API key through to the selected binary.
Keep the assertions upstream. Duplicating them here would create two owners
for actor roles and journal alias resolution. Smoke has a different scenario
and build policy, so its command and callers stay unchanged.

## Success

- At `restrict-blocker`, require baseline acceptance and the named test's
  success. Verify the reported revision, candidate version and scenario digest.
- The fixture authenticates both readers and checks the public root's edge,
  member access to its open blocker and explicit denial (102) for the nonmember.
- After baseline verification, the nonmember requests feedback from the member
  on the supplied public attachment. The member reads back its ID, parent,
  pending status and both parties. Missing writes and unsupported operations fail.
- Report stage durations and the failing fixture assertion location when available.
  Attempt cleanup after startup even on failure. Require successful cleanup.
- Exercise the real test with a good candidate and controls that expose the
  blocker or acknowledge a write without making it. Test isolation and failures offline.

## Failure model

- Actors and deployments
  - A local maintainer running a trusted checkout and candidate on a development host.
- Invariants and assets at stake
  - The two readers keep separate identities. Preserve unrelated profiles and projects.
  - A skipped check, changed executable or missing request cannot establish success.
- Accepted failure classes
  - A lost port race fails startup. A fresh run selects another port.
  - A hard kill or unavailable daemon may leave a project for manual cleanup.
- Covered elsewhere
  - bzr-live#164 owns scenario content. #1521 owns checkpoint automation.
  - #1500 owns CLI behavior. #1529 and #1530 own queue and blocker feature tests.

## Threat model

- Added boundaries are the selected executable, per-login profile routing and the
  test result. No product permissions change.
- Trust the operator, tools, local daemon and pinned sources. Treat candidate
  responses and fixture diagnostics as fallible and potentially private.
- Use explicit arguments and hashed login directories under the temporary home.
  Keep keys in the process environment. Capture raw outputs and publish only
  checked metadata, stages and bounded assertion locations.
- Reuse the isolated project and loopback checks from smoke. A malicious local
  binary or hostile process with the same OS privileges is outside this test's
  protection because the operator already grants them local code execution.

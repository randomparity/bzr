# Check paginated payments queries across cleanup

## Problem

A release list can lose a page or substitute a bug and still look credible.
For #1517, measure both query paths against reviewed scenario membership, including
closed bugs. Agreement between the two paths alone could miss a shared paging defect.

## Global Constraints

Use Python 3.13 via uv with the prepared local bzr-live checkout at
`251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f` and its existing dependencies.
Keep the CLI, Rust 1.89.0, release targets and functional matrix unchanged.
Use the selected executable and private state on one local loopback fixture.
Keep keys out of arguments and diagnostics. Leave replay and scheduling to the caller.

## Design

Add a standalone Python check in `tests/live/payments.py`. Reuse the fixture's
`canonical.resolve` on the complete scenario and matching journal at the exact
accepted event. Map `canonical.PAYMENTS` through those IDs. Copying aliases here
would create a second source of truth. Existing query and replay owners stay in place.

For each milestone use a fresh local profile for the stage, configured for Rosa Marin.
Run `bug list` with a page size of 5 and `query save` then `query run` with a
stored page size of 3. Use product and milestone filters without a status restriction.
Exercise JSON and NDJSON with `--paginate` and an ID-only projection. Match each
result independently, preserving multiplicity. Use progress to distinguish actual
paging from an unbounded read, including the empty 4.1 result.

## Success

- At `release-blocker-analysis-closed`, require 37/0 and return the verified 4.0 IDs.
- After the caller resumes and verifies the same replay at `post-release-cleanup-closed`,
  consume those IDs from the shell. Require the same analysis membership in this journal,
  27/10 now, and exactly the ten reviewed moves in both the departures and arrivals.
- Fail with the operation and assertion on command, decoding or membership error.
  Prove that dropping a page, repeating a row and swapping one ID each fail.

## Failure model

- Actors and deployments
  - A local developer runs the candidate against a disposable canonical fixture.
- Invariants and assets at stake
  - The correct reader, unchanged personal profile and exact results at both boundaries.
- Accepted failure classes
  - A stopped or reset fixture requires a new run. A journal cannot attest database continuity.
  - Concurrent writers invalidate the prepared state. The check runs with writers stopped.
- Covered elsewhere
  - The caller supplies strict acceptance immediately before each check. #1518 owns orchestration.
  - The fixture owns scenario validation, the completed journal and private actor keys.

## Threat model

- Added boundaries are fixture inputs to the check and candidate process inputs and outputs.
  No existing trust boundary widens.
- Trust the local operator, pinned checkout, executable and prepared state. Treat candidate
  output as fallible, including on success.
- Use the fixture key store and a loopback port, an argument vector and an isolated environment
  and config. Capture process output. Report safe assertion context without echoing key material
  or raw streams. Validate projected integer IDs before comparing.
- A hostile executable or compromised local account could read the state directly and lies
  outside this local regression test.

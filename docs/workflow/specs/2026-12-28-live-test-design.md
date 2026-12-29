# Exercise the checkout against bzr-live (#1515)

## Problem

The version matrix exercises released Bugzilla versions. The independent
fixture adds a replay, checkpoint restore and server-wide policy switch.
Developers need to know which binary and database those checks actually used.

## Global Constraints

Use existing Make, Git, Python 3 standard library, Rust 1.89.0 and Cargo.lock.
The local fixture needs Bash 3.2+, OpenSSL, curl, uv with Python 3.11 and Docker
Compose with both up wait flags on macOS or Linux. Preserve the mandatory
Bugzilla 5.0, 5.2 and 5.3 matrix. No CLI, fixture or CI changes.

## Design

[ADR 0293](../../adr/0293-live-test-isolation.md) keeps the fixture in charge of
its lifecycle. This is a new local caller with no migration. The Make target
delegates to a Python runner for temporary directories, argument vectors, timing
and evidence checks. The criterion numbers below refer to #1515 and the
isolation and reporting goals of #1514.

## Success

1. Build this checkout with locked dependencies into an empty private directory.
   Match the binary's embedded revision to Git, supply only that absolute path
   and check its digest through both checks. Fetch and verify the full reviewed
   fixture commit in a fresh directory before running its commands.
2. Select an unused IPv4 loopback port, let Compose arbitrate the bind and verify
   the mapping before smoke. Give this checkout its own profile and temporary
   state. Start once, run smoke then search policy, clean on success or failure
   including partial startup. Finish the active command before teardown on
   cancellation (INT, TERM or HUP). Refuse an occupied project before taking ownership.
3. Require successful stages, matching version reports, both smoke acceptance
   lines with the same boundary and scenario digest, and both completion markers.
   Print the two revisions, version, binary and scenario hashes, boundary and
   elapsed times as available. Identify the first failing stage and name failed runner checks.
   Cleanup failure must also fail the run.
4. Explain prerequisites, pin changes, reproduction and approval before filing.
   Link fixture findings and add a focused CLI regression for each confirmed
   defect. Keep realistic triggers where useful.

## Failure model

- Actors and deployments
  - Local developers running one or more invocations against local Docker.
- Invariants and assets at stake
  - Candidate identity, evidence freshness, personal profiles and unrelated projects.
- Accepted failure classes
  - Port races can fail startup safely since a fresh retry chooses another port.
  - Uncatchable termination or daemon loss can prevent cleanup. Report the
    project for manual inspection when possible.
- Covered elsewhere
  - Server compatibility belongs to the existing matrix. Advisory CI and full
    replay belong to #1516 and #1518.

## Threat model

- Added boundaries are a fetched checkout, Docker resources and subprocess
  output. No existing CLI trust boundary widens.
- Trust the local operator, tools, working source and reviewed pin. Ambient
  profile settings, unrelated listeners and raw child output are untrusted.
- Check Git identity before execution, constrain the fixture environment, bind
  only to loopback via the selected local Docker Unix socket and verify the
  project mapping. Keep work files private,
  validate output and emit selected fields and fixed failure labels.
- Host compromise, malicious builds and unrelated administrators replacing
  resources during the run are outside this local developer trust model.

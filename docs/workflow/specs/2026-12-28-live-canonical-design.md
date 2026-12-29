# Verify the canonical release story

## Problem

#1518 needs exact candidate reads over a fresh release, including the transition
between analysis and cleanup. The smoke database and the small functional fixture
serve different scenarios. #1515 already pinned strict verification and #1517's
reviewed alias sets. Keep that shared revision and prove both paths.

## Global Constraints

Use the existing local macOS or Linux Docker setup from ADR 0293, uv with
Python 3.13 for fixture reads, Rust 1.89.0 for builds and Ubuntu 24.04 for CI.
Retain the CLI, functional matrix, advisory smoke and publication workflows.
Use the same full fixture commit as smoke. Keep fixture state and keys private.

## Success

For #1518 and parent #1514, extend the existing disposable runner per ADR 0297.
Use one locked build or the supplied absolute executable without fallback.
Record the checkout and fixture revisions, validated version, executable digest,
canonical digest, boundary and timings. Provision once. Replay to intake, resume
the same journal to each later event, and require strict acceptance for the
expected event and digest. The minimum check counts in order are 722, 998,
1130 and 1174 with zero divergences and zero unverifiable findings.

Use the fixture's reviewed aliases resolved after acceptance. As Rosa Marin,
check the unique confirmed intake report, assigned cart and triage changes,
then compare the exact recursive storefront IDs and depths through three hops
including the cross-product export. Observe the six sign-offs while unresolved,
then verify those six trackers resolved fixed and their histories. Use #1517's
checks including closed bugs for 37/0 becoming 27/10 with the same ten IDs.
Require the full 301 bugs and 1,396 events. A missing result or failed check
stops advancement. Require cleanup before success.

Run weekly and manually with 180 minutes for the two-hour walkthrough and
setup. Stream safe summaries for diagnosis. Exercise a real failed boundary.

## Failure model

- Actors and deployments — local maintainers and the hosted workflow above.
- Invariants and assets — one candidate and fresh journal, complete stage coverage,
  accurate order despite timestamp ties, isolated profiles, private child output.
- Accepted failure classes — Docker, network or port failure invalidates the run.
  A hard kill can strand the reported private project as in ADR 0293.
- Covered elsewhere — #1520 binds an archive to publication. #1519 owns PR
  enforcement. The fixture owns strict verification and journal validity.

## Threat model

- Added inputs — operator-selected program and structured candidate replies.
  Widened boundaries — pinned fixture subprocesses and hosted diagnostics.
- Trust the selected code, pinned checkout, maintainer, Docker daemon and runner.
  Treat command output as untrusted even from a trusted but defective build.
- Validate executable identity and digest, invoke by argument vector, use private
  profiles and key environment variables, check shapes and exact membership.
  Capture child logs. Emit stage names, counts, hashes and fixed reasons only.
  CI reads contents with no persisted checkout credentials or artifact upload.
- Exclude malicious local code or concurrent tampering by the operator. The
  runner executes their program and provides no sandbox against that actor.

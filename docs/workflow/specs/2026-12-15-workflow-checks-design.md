# Check workflows in PR CI (#1253)

## Problem and success

PRs to main currently skip the ADR 0140 check and both workflow linters.
Extend Test Layout with the existing release check. A separate job installs
verified tools, then runs the two local Makefile targets on the workflow set.
Each runs on PRs and main pushes without path filters. Failed checks fail CI.
[ADR 0161](../../adr/0161-workflow-lint-policy.md) records the lint policy.

## Global Constraints

Keep Rust 1.89.0, components and targets, read-only checkout without
persisted credentials and the existing release guard. Use actionlint 1.7.12
and zizmor 1.33.1 in Ubuntu x86-64 CI. Use PATH locally.

## Scope

The Makefile already owns shell tool setup. Reuse it for ShellCheck 0.12.0,
then verify the two additional downloads in a sibling recipe. Separate steps
consume GITHUB_PATH. Contributors get matching instructions in CONTRIBUTING.md.
No owner migration. Use portable recursive copy in site.yml (SC2336). Correct
the 12 Rust action pins in ci.yml to the verified upstream v1 revision and
check provenance online once. Branch protection remains with maintainers.

## Failure model

- Actors and deployments include contributors, fork PRs and hosted Ubuntu jobs.
- Invariants include release ordering, checked tool bytes and failing exit status.
- Accepted failures include download outages that fail the job until a retry,
  local differences with other versions and upstream ref drift after review.
- Covered elsewhere by ADR 0140 are publisher dependencies and release triggers.

## Threat model

- Added boundaries are upstream archives and PR workflows entering the linters.
  No existing permission expands.
- Trust reviewed pins and hosted runners. Treat PR input and downloads as untrusted.
- Verify both archives before extraction. Fail before publishing PATH on error.
  Keep checkout credentials out of the worktree and run zizmor offline. Logs may
  show public asset names and workflow excerpts.
- A change to the guard or pins themselves still requires maintainer review.

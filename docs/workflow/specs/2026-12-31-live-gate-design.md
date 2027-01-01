# Propose the live smoke gate (#1519)

## Goal and scope

Protect Bugzilla users from candidate regressions before integration (#1514).
[ADR 0310](../../adr/0310-live-gate.md) proposes one check after the advisory trial.
The maintainer reviews the evidence and decides whether to require it separately.

## Global Constraints

Keep the read-only Ubuntu 24.04 workflow, pinned actions, existing PR path policy,
nightly and manual runs, Rust 1.89.0, offline validation and the functional matrix.
Keep canonical replay off PRs. No new dependencies or settings changes.

## Success

In Live smoke, keep selection and the candidate run together. Reuse ci.py and
make live-test. Remove PR error masking. The dependent job runs with `always()`
for triggered runs, even after a skipped or failed dependency. It passes only on
upstream success with either explicit selection and a successful smoke step,
or explicit exclusion on a PR and a skipped smoke step. Test both paths and
controlled refusal offline. Record actual first attempts and rollback in the guide.

## Failure model

- Actors and deployments
  - Fork and local contributors, maintainers and GitHub-hosted runners.
- Invariants and assets at stake
  - Missing, failed, cancelled or inconsistent required work cannot clear the gate.
  - Inert documentation clears without a live build. The selected candidate stays fixed.
- Accepted failure classes
  - Unscheduled or aborted workflows can lack a result. Check the run before retrying.
- Covered elsewhere
  - Fixture validation and candidate identity belong to #1515 and #1516.

## Threat model

- Added boundary. Actions forwards job results and outputs to a fresh hosted runner.
  No existing permissions widen.
- Actors. Treat PR content and outputs as untrusted. Trust the reviewed workflow
  and Actions job and step status.
- Controls. Compare literal values via quoted shell data or Bash tests. Emit fixed
  messages. No checkout, credentials or artifacts in the gate.
- Outside scope. Maintainers review changes to the workflow or tests themselves.
  A PR-defined workflow cannot establish its own integrity.

# 0296. Separate live smoke from required checks

## Status

Accepted

## Context

#1516 needs failed smoke runs to stay visible during the advisory trial.
Nightly and manual runs need a failure signal independent of the PR policy.

## Decision

Use a dedicated, read-only workflow. The PR job can fail without failing the
workflow. Keep the failed step, an annotation and a summary. Use the same
target for nightly and manual runs, where a failure fails the workflow.
Keep the job outside required checks pending #1519.

## Consequences

A green PR workflow alone cannot establish that the scenario passed. Inspect
the summary and the attempt number. Smoke still costs a fresh build per run.

## Considered & rejected

- **Keep only the weekly run.** verified: #1516 requires feedback before merge.
- **Trigger on selected paths.** judgment: Prefer an explicit skip and local
  classification tests over a second list of build inputs.
- **Extend the daily matrix.** judgment: The schedules, costs and failure
  policies would become harder to reason about together.

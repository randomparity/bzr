# 0310. Require one aggregate for live smoke

## Status

Accepted

## Context

ADR 0296 made PR smoke advisory during the trial. A successful workflow
could hide a failed smoke step. Inert PRs need a timely result too.

## Decision

Report a separate Live smoke gate on the existing triggers. Remove the
PR failure allowance and require job success plus matching selection
and step outcome. Only an explicitly excluded PR may skip the step.
Require only this aggregate for live smoke on main after verifying both
[hosted PR paths](../live-smoke-promotion.md#verification-and-rollout).

## Consequences

A fresh runner adds scheduling time. Failure becomes visible in the
workflow before protection changes. Remove the requirement before rollback.

## Considered & rejected

- **Stay advisory indefinitely.** judgment: leaves failures easy to overlook.
- **Filter the workflow by path.** verified: #1519 requires an aggregate
  result even for a legitimate exclusion.
- **Require the smoke job alone.** judgment: prefer an independent check
  that the selected step actually ran.

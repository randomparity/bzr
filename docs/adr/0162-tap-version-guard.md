# 0162. Check the tap version at each publication stage

## Status

Accepted (2026-12-15).

## Context

A delayed stable release can replace a newer formula (#1254). The bottle
builders and merger read the tap again, possibly after another release.

## Decision

Check the local formula before rendering, building bottles and merging.
Allow an advance only at render time. Allow equality at each stage.
Log a skip on a newer tap and stop on unreadable versions. Keep normal Git
pushes so a conflicting update requires a fresh run. Preserve ADR 0140.

## Consequences

The crate can publish independently of a tap skip. A race after the check
can leave an older release with some bottle assets and no tap change.
The guard applies to tags containing it.

## Considered & rejected

- **Leave it to operators.** verified: at ccef5950, RELEASING.md lines 416–419
  explicitly prohibit the older retry requested in #1254.
- **Carry only the initial decision.** verified: release.yml at ccef5950
  reads separate tap checkouts at lines 690 and 750.
- **Serialize releases.** judgment: unnecessary coordination for unrelated
  publishing work and no version decision for a late sequential retry.

# Exclude concurrent PowerShell skill writers (#1261)

## Problem and scope

Two installers can stage, detach and stamp competing trees in one destination.
Implement [ADR 0164](../../adr/0164-powershell-destination-lock.md) at the PowerShell
destination loops. Reuse exclusive creation from the staging adapter. The generated
state machine owns individual replacements and cannot protect discovery or the gaps
between skills. No caller migration. POSIX stale deletion stays with #1276.

## Global Constraints

Keep standalone PowerShell 5 and Core on Windows, macOS and Linux where supported.
No new runtime or binary dependency. Preserve ADR 0163 ownership and force semantics.

## Success

- A second writer reaching a held reservation fails with a lock
  diagnostic before modifying skills, in either order (#1261 Expected).
  Earlier prerequisite errors stand. Serialized success is valid. POSIX uninstall
  skips destinations it did not reserve, even when PowerShell creates them later.
- After path checks, destination creation and read-only staging prerequisites,
  guard the full installation loop or uninstall discovery through removal. Skip
  absent uninstall destinations, list and install dry runs (#1261 Proposed approach).
- Release in finally on success, reported failures or exceptions. Reject preexisting
  reservations, preserve unrelated contents and report cleanup failures (#1261
  and campaign clarification). No lock stealing or retry.

## Failure model

- Actors and deployments
  - Local operators and CI using current installers on one private filesystem
    with exclusive directory creation. Pairwise operations involve PowerShell
    and one other installer, without an independent peer handoff or stale
    recovery in progress. Multiple simultaneous peer handoffs require separate
    Rust and POSIX recovery work and remain subject to sequential guidance.
- Invariants and assets at stake
  - One mutator when PowerShell participates. Preserve existing skills and locks
    on refusal, including with force.
- Accepted failure classes
  - Process death or filesystem failure can leave a lock. Manual inspection is safer
    than inferring ownership. Concurrent manual path substitution is outside the
    cooperative writer model because the destination is operator-controlled.
  - Agent all can finish one destination before failing at another, as before.
- Covered elsewhere
  - POSIX recovery of stale locks and races involving that deletion (#1276).
  - Replacement recovery (ADR 0118) and strict sentinel validation (ADR 0163).

## Safety boundaries

- Added boundary. PowerShell creates paths in the operator's destination. Widened
  boundaries are absent. Treat pre-existing entries as foreign.
- Trust the operator, local tools and private parent directory. Peers can collide.
- Retain ancestor checks. Reserve exclusively, create a random owner directory
  and use only nonrecursive deletion. Failures report local paths and causes.
- Concurrent external tampering and network filesystems without exclusive creation
  fall outside this deployment. Tests exercise cooperative contention, error
  cleanup and preservation of foreign entries.

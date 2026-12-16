# ADR 0164. PowerShell joins the destination lock

## Status

Accepted for #1261. Extends [ADR 0118](0118-generate-native-skill-replacement-flow.md)
for concurrent operations involving PowerShell. The sequential replacement flow stands.

## Context

PowerShell can replace or uninstall the same skill that another installer is writing.
Both peers reserve `.bzr-skill.lock`. They disagree about how to reclaim a PID.

## Decision

For pairwise contention with one installer per side, PowerShell reserves that directory exclusively with the existing
private workspace primitive. It creates a unique empty owner directory inside and
publishes no PID. Preserve both reader rules when changing the installers. POSIX
refuses a missing PID. Rust refuses missing PID or unexpected entries.

Refuse an existing lock even with force. Hold the reservation through the destination
loop, including uninstall discovery. In cleanup remove the empty owner directory
and only then the empty lock directory. Report failure to release.

POSIX uninstall discovers skills only where it acquired the lock. A peer can
create a missing destination after the lock pass. This decision assumes no
independent stale recovery or simultaneous handoff between other writers.

## Consequences

An interruption can leave a reservation needing manual inspection. No fairness or
multi-destination transaction is implied. Continue to run POSIX and Rust sequentially.
Their independent stale-lock behavior belongs with the follow-up to #1276.

## Considered & rejected

- **Keep sequential guidance alone.** verified: #1261 requires exclusion.
- **Write a numeric PID alone.** verified: at a9b95fb3, `src/skills/installer.rs`
  in `recover_or_refuse_existing_lock` reclaims a valid numeric PID after taking
  the file lock, without checking for a running process.
- **Port native file locking into PowerShell.** judgment: extra platform coupling
  for no benefit over the peers' existing refusal rules.

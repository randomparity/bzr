# ADR 0173. Reserve POSIX skill destinations without a PID

## Status

Accepted for #1276. Extends [ADR 0164](0164-powershell-destination-lock.md).

## Context

A failed signal probe says nothing about directory ownership. Rust can
reclaim a numeric PID file after obtaining its advisory lock.

## Decision

POSIX install and uninstall reserve each destination with exclusive creation
of `.bzr-skill.lock` and a unique empty owner directory, as PowerShell does.
Neither publishes a PID. Retain the per-destination identities through exit.
Refuse existing locks. Remove only identified empty directories and report
release failures.

## Consequences

A peer arriving during publication sees a missing PID or an unexpected entry.
Interruptions can require manual recovery. Keep sequential guidance for
handoffs and stale recovery pending #1311.

## Considered & rejected

- **Keep the PID probe.** verified: #1276 requires preserving existing locks
  regardless of the apparent holder.
- **Publish an unlocked PID.** verified: at ba2377b4, `src/skills/installer.rs`
  in `recover_or_refuse_existing_lock` checks the file lock and PID format,
  without checking whether that process is alive.
- **Coordinate through a native locking helper.** judgment: extra deployment
  cost for standalone users when the readers already refuse missing PIDs.

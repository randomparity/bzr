# Credential helper group exit on macOS

Issue #1277 implements [ADR 0174](../../adr/0174-darwin-helper-exit.md).
Preserve the waitable group identity from ADR 0135 and job control from ADR 0148.

## Global Constraints

Use Rust 1.89.0, existing libc and rustix, the current-thread runtime and
sibling unit tests. Limit new process inspection to macOS. Preserve other
Unix behavior and leave Windows unchanged.

## Design

Keep signal handling in Unix Containment. Replace the duplicate matches after
foreground transfer in follow_stop and during terminate with one result check.
Keep successful delivery and ESRCH successful. Only macOS EPERM prompts a
read-only inspection before reaping. Other errors propagate unchanged.

Use Darwin proc_listpids with PROC_PGRP_ONLY to take a bounded snapshot of
the helper group. Require the leader in a complete nonempty list. For each
member, request PROC_PIDTBSDINFO with zombie lookup enabled and check the
returned byte count, PID, group ID and SZOMB state. Require the same complete
membership afterward to catch a fork during inspection. A full buffer, a
failed lookup or conflicting evidence preserves EPERM. See Apple's
[process list and BSD status implementation](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/proc_info.c).
No caller or ownership transition is needed.

## Success

- Resume after the helper exits while bzr is suspended can complete lookup
  and restore terminal ownership on macOS.
- Termination of the unreaped, exited group succeeds without consuming status.
- A live member or uncertain observation preserves permission errors.
  Check both signals with dummy processes and inject a denied signal at
  the syscall boundary. Also exercise both signals from a restricted local
  sender against a live dummy group on macOS. Confirm actual EPERM reaches
  the caller. In the automated test the sender closes the helper’s stdin
  and verifies a successful exit without needing permission to signal it.

## Failure model

- Actors and deployments
  - Local macOS CLI users and embedders with waitable helpers.
  - Other Unix users and Windows callers retain existing behavior.
- Invariants and assets at stake
  - No reaping before signaling and no successful cleanup inferred from leader exit.
  - Terminal ownership, collection result and signal errors remain observable.
- Accepted failure classes
  - Incomplete or changing snapshots can return EPERM, as #1277 requires.
- Covered elsewhere
  - Helper reaping by an embedder violates ADR 0135.
  - Suspension timing and command substitution belong to #1278.

## Threat model

- Boundary inventory — adds kernel group and process status reads, widens no entry point.
- Actor model — local helpers control exit and descendants. Trust Darwin status data.
- Control per boundary — query only the owned group, validate sizes, identities
  and exit states, expose only the original signal error on uncertainty.
- Out of scope — descendants outside the owned group follow ADR 0135.

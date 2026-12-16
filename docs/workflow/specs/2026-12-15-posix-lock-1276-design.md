# Preserve POSIX skill installer locks (#1276)

## Problem and scope

A failed PID probe can delete someone else's lock. A numeric PID without an
advisory lock can also invite Rust to reclaim a live POSIX reservation.
[ADR 0173](../../adr/0173-posix-destination-lock.md) extends the existing
destination lock helpers. No migration or change to the replacement engine.
Install and uninstall still acquire before mutation or discovery. List and
install dry runs stay read-only.

## Global Constraints

Keep standalone POSIX sh on Linux and macOS. Use existing tools. Preserve
ADR 0164 pairwise exclusion and Rust recovery policy.

## Success

- On either destination, refuse an existing lock without reading its contents,
  including under force. Name the path and give recovery guidance (#1276).
- Create the lock exclusively. Record each fresh owner directory separately.
  A Rust install reaching the live reservation must refuse it (#1276 clarification).
- On exit, check directory identity for lock and marker. Remove the empty
  owner marker and then the same empty lock with rmdir. Report uncertain
  or failed release, return failure and attempt cleanup for the other tree.
  Preserve unrelated entries. Explain manual recovery in the README (#1276).

## Failure model

- Actors and deployments
  - Local users and CI on private filesystems with exclusive mkdir, stable
    directory identities and cooperative peer installers, as in ADR 0164.
- Invariants and assets at stake
  - Preserve pre-existing and replacement locks and foreign data. Only the
    owner releases. Pairwise peers see no reclaimable POSIX PID.
- Accepted failure classes
  - An interrupted process, partial acquisition or failed cleanup can leave
    a lock for manual inspection. This is safer than guessing ownership.
  - Check for replacements before cleanup. Concurrent external substitution
    during individual filesystem operations is outside this cooperative
    model because shell checks and removal are separate operations.
- Covered elsewhere
  - #1311 owns the independent Unix Rust waiter handoff. ADR 0164 governs
    PowerShell. Neither changes here.

## Safety boundaries

- No new or widened external inputs. Treat existing lock paths and directory
  entries as foreign. Trust local tools, operator-controlled ancestry and
  directory metadata. Peer writers can already occupy the destination.
- Exclusive mkdir rejects collisions. A unique marker and device/inode checks
  reject observed substitutions including symlinks. Nonrecursive removal
  preserves unknown contents. Failures identify local paths and recovery.
- Filesystems lacking these guarantees and concurrent manual recovery are
  outside the deployment above.

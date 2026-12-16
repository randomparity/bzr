# Preserve a successor’s skill lock during Unix recovery (#1311)

## Problem and scope

An installer can open the PID file before its owner releases the directory
and lock that open file after a successor reserves the same name. Even identical
PID text can describe two different files. An empty directory also passes the
check for unexpected entries.

## Global Constraints

Use Rust 1.89.0 and the standard library. Preserve Windows detach and the existing
lock format. Keep the Unix check local to the installer.

## Success

- At the shared detach point for recovery and release, check the Unix directory
  and its regular PID entry without following final links. Compare the entry’s
  device and inode with the locked file immediately before rename. A missing,
  changed or uncertain identity must leave the current directory in place (#1311).
- Keep the lock through detach, including when publication fails after writing
  a valid PID. Dropping it before cleanup would let a recovering peer pass its
  identity check just as cleanup made room for a successor.
- Keep existing marker and entry validation. Recover an unlocked valid stale
  marker. Leave Windows on its existing handle-based implementation (#1311).

A PID text comparison cannot distinguish repeated installations by one process.
Another persistent lock would change the protocol. Current installers already
exclude one another once the locked marker is confirmed at the canonical path.
Standalone installers reserve exclusively and publish no PID (ADRs 0164 and 0173).

## Failure model

- Actors and deployments
  - Local users and CI running cooperating installers on a private filesystem
    with stable file identities, exclusive creation, file locks and rename.
- Invariants and assets at stake
  - A stale waiter cannot move or delete a successor’s lock, including the
    interval between directory creation and marker publication.
- Accepted failure classes
  - Concurrent changes may cause refusal. Once peers finish, the operator can
    inspect a residual lock and retry safely. A crash can already leave one.
- Covered elsewhere
  - Standalone release belongs to ADRs 0164 and 0173. Windows keeps its existing
    tests. Skill replacement and rollback belong to ADR 0118.

## Safety boundaries

- No new or widened boundary. Existing directory entries provide untrusted
  marker bytes and names. Trust the operator and private parent directory.
- Keep bounded PID parsing and entry checks. A lookup failure or mismatch
  prevents rename and reports the local path and cause through existing errors.
- A manual swap during the check and rename is outside cooperative locking.
  The two operations are separate system calls.

## Validation

Use real temporary directories and independent handles. Pause recovery after
opening the old PID, release the owner, then install an empty reservation or
a live successor with the same PID. Resume through the production lock attempt.
Assert refusal, directory identity and contents, continued live contention and
normal release. Exercise uncertain identities and publication failure. Retain the
existing genuine stale and cross-process controls.

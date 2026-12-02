# 0088. Preserve shared keyring entries on profile removal

## Status

Accepted for issue #977 on 2026-12-02.

## Context

Multiple profiles can name the same effective keyring service and account.
Removing a profile must preserve an entry referenced by a surviving profile.
The existing removal transaction uses an unvalidated locked snapshot for repair.

## Decision

Determine cleanup eligibility in that same removal snapshot, comparing both
coordinates through existing defaults with each profile's own name. Return a
cleanup reference only if no survivor names it. Delete after config commit.
Keep this policy in removal; preserve the model's default-resolution ownership.

## Consequences

No persisted format or backend change is needed. Write failure preserves the
secret. Invalid survivors still protect their references. Post-commit reference
acquisition and references from other config files remain outside this guarantee;
rename/unset lifecycle and cross-file ownership remain separate work.

## Considered & rejected

- Delete every removed reference. judgment: conflicts with the shared-entry outcome.
- Re-read survivors after commit. judgment: adds a second snapshot instead of making
  the cleanup decision from the transaction that removed the reference.
- Introduce global reference counting or move backend ownership. judgment: expands
  the excluded concurrency and cross-file lifetime work beyond this repair.

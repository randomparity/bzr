# Shared keyring unset and rename — issue #996

## Problem

Unset deletes a credential still referenced by another profile. Rename copies before
locking, overwrites an occupied destination and deletes a shared source. ADR 0088's
removal rule already resolves both effective coordinates in the mutation snapshot.
[ADR 0089](../../adr/0089-shared-keyring-unset-rename.md) records this extension.

## Scope

The frozen authority is WORK:SCOPE q996-f047989b on #996. The operator approved
“Approve all three scopes and the rename rule” on 2026-12-02. No flags, persisted
model, backend identity, cross-config ownership or atomic credential transaction is added.

C1/C2: config command keyring owns one `references_entry(&Config, &str, &str) -> bool`
predicate, using KeyringRef's service/account defaults with each profile's own name.
Remove delegates its current predicate; unset clears the target then checks survivors.
No model ownership moves and no compatibility branch remains.

C2/C3: rename performs old/new name checks in `update_locked_without_validation_at`.
For a default-account source, it first rejects any profile referencing the destination,
then `credentials::keyring::require_absent(service, new)` reads the backend. Only
`NoEntry` permits copying; an existing password (including an equal password) or any
other read error aborts. It retrieves the source and stores at the absent destination,
then renames the block/default pointer. It decides old cleanup from the resulting
snapshot. A shared old entry survives; an unshared one is deleted after commit.
C4: an explicit account skips all keyring reads/writes during rename.

## Success

1. Unset clears only its selected credential reference; same effective surviving pairs,
   including structurally invalid survivors, prevent deletion. Different pairs do not.
2. Default-account rename preserves the source if another profile references it and
   makes the renamed profile's default-account credential usable.
3. Name collision, referenced destination, occupied destination (equal or different
   secret), unreadable destination, missing/unreadable source and failed copy leave
   config unchanged and source usable whenever it was readable before the operation.
4. A config write error preserves the source. Before replacement, old config remains
   and a copied destination may be orphaned. An error syncing the parent after replacement
   can leave the new config visible. Both cases skip source cleanup; inspect config before
   retry or orphan cleanup. No rollback deletes a destination another actor might acquire.
5. Cleanup failure propagates after commit; it never attempts to restore old config.
6. Existing JSON/output shapes and repair paths remain. Human output describes removal
   of the profile reference and whether a shared secret was retained. Installed help and
   CLI reference explain shared cleanup, destination refusal and partial failures.

## Failure model

- Actors and deployments: local operators and cooperating CLI processes using one config
  on supported platforms; identity is logical effective `(service, account)` equality.
- Invariants and assets: source credentials survive precommit failure; shared references
  preserve their credential; destination credentials are not overwritten by this command
  absent an external keyring writer. Repair snapshots retain invalid profile references.
- Accepted failure classes: an orphan copy before config replacement, a visible new config
  on post-replacement directory-sync error, and postcommit cleanup error are bounded partial
  states. No rollback is attempted. Config locks serialize cooperating config mutations,
  not absence-check/store versus external keyring writers or postcommit acquisitions.
- Covered elsewhere: Windows physical identity (#997, credential/platform maintainers);
  cross-config ownership and set-keyring/migration overwrite policy (keyring maintainers);
  postcommit races/external writers/atomic config-keyring transactions (config/keyring
  maintainers); new flags/model/backend redesign (config/platform maintainers).

## Threat model

- Boundaries: no new input entry point or widened privilege. Existing local CLI/config
  names and keyring references cross into OS credential reads, writes and deletion; config
  persistence and human/JSON errors cross back to the operator.
- Actors: the local operator controls the config path and profile references; trust the
  OS credential store and cooperating CLI lock users. Anonymous network users cannot invoke
  these local-only operations. External credential writers are outside the lock domain.
- Controls: existing config lock and unvalidated parser delimit one repair snapshot; exact
  effective-coordinate comparison protects surviving references; name/reference/absence
  checks precede copy; new refusal errors include coordinates/remedy without passwords,
  and existing backend diagnostics remain unchanged. Existing
  atomic writer/modes stay unchanged. Only successful config persistence permits cleanup.
- Out of scope: external-store races and other-config ownership need coordination beyond
  this lock; physical Windows identity is #997. No claim extends to those actors/identities.

## Validation

Use only the process-local inert keyring store. Coordinate-specific injected read/write/delete
failures must not affect other tests. Tables cover service defaults, account defaults resolved
with each survivor name, explicit overlap, differing coordinates, and invalid survivors.
Command tests cover destination-reference-before-backend error ordering, occupied equal/different
secret refusal, read/source/copy/config/cleanup failure boundaries and explicit-account bypass.
Tests use explicit config paths and clean mock credentials/faults. A shared explicit-empty
service fixture succeeds without backend access; coordinate capture never uses string emptiness. Existing remove tests guard
predicate migration. Run focused tests red then green; preserve the red evidence.

Extend config functional phase with shared unset (no keyring access), referenced-destination
refusal (no keyring access), and explicit-account rename. Assert the unset profile becomes
credentialless; existing real-container phase 02 credentialless named-server reads cover that
credential-source state. Phase 01 stays local-only for its offline config-isolation regression. Run make lint, make test and Docker make functional-test. No
operator credential or real OS keyring operation is part of validation.

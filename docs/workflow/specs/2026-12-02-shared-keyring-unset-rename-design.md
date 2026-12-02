# Shared keyring unset and rename — issue #996

## Problem

Unset deletes a credential still referenced by another profile. Rename copies before
locking, overwrites an occupied destination and deletes a shared source. ADR 0088's
removal rule already resolves both effective coordinates in the mutation snapshot.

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
4. A failed config write preserves source/config. A copied destination may remain
   orphaned: no rollback deletes a destination another actor might have acquired.
5. Cleanup failure propagates after commit; it never attempts to restore old config.
6. Existing JSON/output shapes and repair paths remain. Human output describes removal
   of the profile reference and whether a shared secret was retained. Installed help and
   CLI reference explain shared cleanup, destination refusal and partial failures.

## Failure model

Covered deployments: cooperating CLI mutations of one config on supported platforms,
using logical effective `(service, account)` identity. Invalid persisted profiles remain
references because repair commands intentionally use unvalidated config reads.

Accepted outside this repair: Windows physical alias identity (#997, credential/platform
maintainers); cross-config ownership and set-keyring/migration overwrite policy (keyring
maintainers); post-commit races, external writers and atomic config/keyring transactions
(config/keyring maintainers); new flags/model/backend redesign (config/platform maintainers).
The lock serializes config mutations; it does not make absence-check/store atomic with
external credential writers. Copied orphan and failed cleanup are disclosed partial states.

## Validation

Use only the process-local inert keyring store. Coordinate-specific injected read/write/delete
failures must not affect other tests. Tables cover service defaults, account defaults resolved
with each survivor name, explicit overlap, differing coordinates, and invalid survivors.
Command tests cover destination-reference-before-backend error ordering, occupied equal/different
secret refusal, read/source/copy/config/cleanup failure boundaries and explicit-account bypass.
Tests use explicit config paths and clean mock credentials/faults. Existing remove tests guard
predicate migration. Run focused tests red then green; preserve the red evidence.

Extend config functional phase with shared unset (no keyring access), referenced-destination
refusal (no keyring access), explicit-account rename, and a credentialless public read against
the real Bugzilla container. Run make lint, make test and Docker make functional-test. No
operator credential or real OS keyring operation is part of validation.

# Windows native keyring identity — issue #997

## Problem and authority

The application compares effective `(service, account)` strings when deciding whether
another configured server still needs a credential. The pinned Windows store addresses
credentials by a derived native target. Logical inequality therefore does not establish
physical separation. This investigation records the affected operations and a preservation
approach; it implements no runtime protection.

Authority: [WORK:SCOPE q997-6e912003][scope], including the operator's 2026-12-02 approval,
“Approve all three scopes and the rename rule”. C1 is the operation inventory; C2 is existing-data
compatibility; C3 is the preservation decision and required follow-up. [ADR 0090][adr] records
that decision. Evidence below is pinned to bzr main `a362c955e251343375f2d5d8faa51be30444c07c`
(after #996) and `windows-native-keyring-store` 1.1.0; later versions require reassessment.

## Source boundary

[The lockfile][lock] pins the Windows store at 1.1.0, and [the wrapper][wrapper] selects
`Store::new()` on Windows and constructs `Entry::new(service, account)` without modifiers.
[KeyringRef][model] supplies service/account defaults; the account default uses the referencing
server's own name. Those effective strings are application coordinates, not a native entry ID.

In the pinned backend, [`Store::new`][store] uses delimiter-based construction without enabling
its optional service restriction. [`Cred::build_from_specifiers`][cred] builds a target from the
coordinates; this construction does not uniquely encode the pair. This is a source conclusion,
not a live collision demonstration. No concrete coordinates or target strings are needed here.
The store also supports custom configuration and explicit-target modifiers, but bzr uses neither.
The implementation of `new_with_configuration` is authoritative for this analysis; its nearby
comment describes different defaults from those actually selected in that function.

[`Cred`][cred] uses the target for read, write and delete. The [native helpers][utils] pass it to
Windows generic-credential APIs; stored username metadata is not a second lookup key in these
calls. This establishes a shared target-addressing path, not the full Windows equivalence rule.
Case, Unicode, platform normalization and native string conversion require separate platform
analysis before a future implementation can claim complete physical-identity protection.

## Current operation inventory (C1)

- **Credential resolution.** [`resolve_source`][resolve] resolves explicit/default account then
  calls `retrieve`; target aliasing can select the same native entry for unequal logical pairs.
- **`config set-keyring`.** [`set`][keyring] stores before updating config. It has no
  destination-absence guard; a successful native store call can replace an existing target's
  secret.
- **`config migrate-to-keyring`.** [`handle`][migrate] stores at selected coordinates. Inline
  migration then replaces the source in config; environment migration leaves config on the
  environment source. Neither path checks destination absence. Already-keyring, command and
  token sources are refused.
- **`config remove-server`.** [`remove_locked`][remove] compares remaining profiles' effective
  pairs under the config lock, then deletes an unreferenced credential after commit. An unequal
  pair can escape this survivor check while addressing the same native target.
- **`config unset-keyring`.** [`unset`][keyring] clears the reference under lock, compares
  effective pairs, and conditionally deletes after commit. Its identity limitation is the same
  as removal.
- **Default-account `config rename-server`.** [`rename_locked`][rename] refuses a logically
  referenced destination, requires backend absence, reads/copies source, commits config and
  conditionally deletes the old credential. The destination read follows native addressing, so
  an occupied target is refused even when the logical reference check misses an alias. Old-entry
  survivor checks still compare logical pairs.
- **Explicit-account `config rename-server`.** [`rename_locked`][rename] changes the alias
  without reading, writing or deleting a credential; the explicit account stays unchanged.

`require_absent` permits only backend `NoEntry`; unreadable or occupied destinations abort.
The wrapper treats missing deletes as success. These properties do not make config and keyring
writes atomic. A copy/config failure can leave an orphan, and cleanup can fail after config
commits; [ADR 0089][prior] describes the existing ordering and partial states. This document
neither changes #996 nor extends its guarantees to native identity.

## Compatibility inventory (C2)

- Existing default and explicitly configured references depend on the current mapping to find
  stored credentials. Changing delimiters, escaping, hashing or using a new target namespace
  would change addressing unless accompanied by an independently approved compatibility design.
- Rejecting coordinate characters now could make previously accepted references unusable.
  Defaults, custom coordinates and existing stored entries need preservation consideration;
  a restriction on new references alone would not repair existing aliases.
- Target equality proves a shared address in this source path; unequal generated targets alone
  do not prove distinct Windows credentials under native comparison/conversion rules.
- Native metadata does not establish exclusive application ownership: this backend's write path
  preserves some attributes from the entry it reads, and its delete path uses the target alone.
  Equal secret contents cannot prove ownership or authorize overwriting/deletion.
- One config snapshot cannot establish ownership across other config files or external writers.
  Retaining a credential can leave an orphan; deleting an entry needed by a survivor loses access.
  The latter is the cost that a preservation-oriented follow-up must avoid.

## Decision and bounded future approach (C3)

Retain existing addressing and stored references. Select a preservation-first direction for a
separately authorized implementation: compare backend identity at the credential/platform
boundary, while config commands continue to own their locked survivor/lifetime policy and
KeyringRef continues to own default resolution. Identity comparison should be separate from
opening, reading or changing a credential. No such interface is introduced by this PR.

A future Windows cleanup decision needs to preserve an entry when a surviving reference is
known to share its native identity, or when separation cannot be established within the approved
comparison model. It must not interpret unequal logical pairs as proof of separation. This is
a proposed implementation requirement, not a statement about current bzr behavior. Merely
reproducing the backend's generated target string is an incomplete equivalence proof.

Before implementation, credential/platform maintainers and the operator must settle the native
comparison model and conservative failure behavior, then authorize a bounded runtime issue.
The same design review must cover reads, writes/replacement, absence checks and cleanup from
the inventory; fixing deletion alone does not settle set/migration overwrite policy. Keep any
future schema, target remapping, delimiter restriction or migration behind a separate decision
that demonstrates continued access to existing data. Do not auto-delete or silently relocate
existing entries as an investigation outcome. No live credential inspection is required here.

## Failure model

- Actors and deployments: documentation readers and local bzr operators using the pinned Windows
  backend. Static source analysis covers the listed entry points, not live credential-store
  behavior.
- Invariants and assets: accurately distinguish logical/native identity, preserve existing
  addressing
  in this change, expose credential-access and lifetime consequences without publishing secrets or
  operational targeting recipes. C1–C3 require this bounded explanation.
- Accepted failure classes: existing runtime aliasing and native equivalence uncertainty remain
  because this scope authorizes investigation only. No complete collision prevention is claimed.
- Covered elsewhere: runtime fixes, target remapping, schema, delimiter restrictions and migration
  (credential/platform maintainers); cross-config ownership and post-commit writers
  (config/keyring maintainers); unset/rename implementation (#996); live Windows credential testing
  and wider platform-equivalence proof (Windows maintainers); other backend redesign (respective
  platform maintainers). Operator authorization is required before implementation/follow-up filing.

## Implementation plan and validation

Expected implementation size: 150–220 changed lines across this spec and ADR 0090.
The full-spec plan is embedded here to keep the authorized document surface to two files.

1. Trace the wrapper, defaults and listed commands to the pinned backend and document C1.
2. Record existing-data constraints and the alternatives/decision for C2/C3 in ADR 0090.
3. Independently review the complete spec/ADR/embedded plan, audit scope, then review the final
   branch. Check source links and distinguish current behavior from proposed follow-up.
4. Run repository lint and mandatory commit/push hooks; compare product and default functional
   inputs to the campaign's passing baseline before reusing that proof. Open a reviewed green PR.

Verification inventory: C1/C2/C3 are `task-test-not-applicable`: this is source-backed documentation
with no executable behavior change; prose assertions or snapshot tests would not establish native
behavior. Validate the command paths and pinned citations by static reading and independent review.
No live keychain calls, secret fixtures, mock collision demonstrations or Windows runtime claims.
No ownership transfer, caller migration or obsolete runtime path is implemented. The optional CLI
reference edit is unnecessary because it already states the logical-pair limitation.

[scope]: https://github.com/randomparity/bzr/issues/997#issuecomment-7356089913
[adr]: ../../adr/0090-windows-native-keyring-identity.md
[prior]: ../../adr/0089-shared-keyring-unset-rename.md
[lock]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/Cargo.lock#L2634-L2643
[wrapper]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/src/credentials/keyring.rs#L12-L95
[model]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/src/config/model.rs#L125-L142
[resolve]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/src/credentials/mod.rs#L85-L107
[keyring]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/src/commands/config/keyring.rs#L7-L179
[migrate]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/src/commands/config/migrate.rs#L18-L127
[remove]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/src/commands/config/remove.rs#L9-L82
[rename]: https://github.com/randomparity/bzr/blob/a362c955e251343375f2d5d8faa51be30444c07c/src/commands/config/rename.rs#L9-L85
[store]: https://docs.rs/crate/windows-native-keyring-store/1.1.0/source/src/store.rs
[cred]: https://docs.rs/crate/windows-native-keyring-store/1.1.0/source/src/cred.rs
[utils]: https://docs.rs/crate/windows-native-keyring-store/1.1.0/source/src/utils.rs

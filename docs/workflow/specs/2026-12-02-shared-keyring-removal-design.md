# Preserve shared keyring entries during profile removal

Issue #977; scope q977-18ee8f98. Approved outcome and exclusions:
https://github.com/randomparity/bzr/issues/977#issuecomment-7349190337.

## Problem and scope

`remove-server` currently returns the removed profile's keyring reference from its
locked config transaction, then deletes it after commit. Another profile can still
reference the same effective service/account. This change bounds cleanup to entries
unreferenced by survivors in that removal transaction (C1–C2).

Keep cleanup in `src/commands/config/remove.rs` and default resolution in existing
`KeyringRef` methods. No ownership transition, new interface, model, dependency, or
persisted format is needed. Rename/unset cleanup and global ownership remain with
keyring maintainers; post-commit reference acquisition remains with config/keyring
maintainers; credential source/backend changes remain with credential/platform
maintainers. No migration. See [ADR 0088](../../adr/0088-shared-keyring-removal.md).

## Design

Inside `remove_locked`, remove the profile and retain its keyring reference only
when no surviving profile's `api_key_keyring` resolves to both its effective service
and account. Resolve the removed account with the removed name and each survivor's
account with that survivor's own name. Compare references directly, including those
in structurally invalid profiles: the unvalidated repair path must remain usable.

The existing transaction still decides default refusal, dangling-default repair,
write/skip, and persistence. Return the optional cleanup entry only after the write
succeeds. The handler keeps post-commit deletion, missing-entry idempotence, existing
keyring error propagation, output, and exit codes (C2–C3).

## Success

C1: Explicit and omitted coordinate spellings compare by their effective values;
matching only one coordinate does not count as sharing. Default accounts are local
to each profile name. C2: A shared inert mock secret survives removing one profile,
then disappears on last-reference removal. C3: An injected config write failure
preserves file bytes and secret; default refusal, empty-config cleanup, and invalid
survivor repair continue passing, including a shared nondefault survivor.
C4: The real CLI removes a shared-reference profile and a credentialless profile
in isolated functional config fixtures,
without creating or reading an operator credential.

## Failure model

Actors are local CLI users managing one config file, including hand-edited invalid
survivors, on supported keyring and no-keyring builds. Assets are surviving profile
credentials, persisted config, default selection, and existing command output.
Preserve config-write failure safety and coordinate distinction. A keyring deletion
failure after commit may leave an orphan entry and retains existing error behavior.
A concurrent writer acquiring a reference after commit and references from other
config files are outside this snapshot guarantee; cross-file lifecycle and that
post-commit window require the excluded owners. Backend/source semantics and
rename/unset cleanup are unchanged. These exclusions are not prerequisites for
preserving identical effective service/account pairs present in that snapshot.
This is a string-pair guarantee, not native storage identity: the Windows backend
can map distinct pairs to one physical credential through its default delimiter
mapping. Handling those aliases belongs to the excluded credential/platform owner
([pinned backend mapping]).

[pinned backend mapping]: https://docs.rs/windows-native-keyring-store/1.1.0

## Threat model

Existing boundaries are the local operator's TOML into the config transaction and
its selected cleanup coordinates into the OS keyring. This fix adds or widens no
entry point. Trust the local operator's control of the selected config; remote
Bugzilla users cannot invoke this local command. The store parses TOML and reloads
under its existing advisory lock; removal deliberately bypasses whole-config
validation for repair. The added control compares both effective coordinates on
that locked model without resolving or exposing secret material. Existing atomic
persistence guards failed writes; the keyring wrapper owns deletion errors.
No command execution, networking, new serialization, or credential logging is added.
Concurrent post-commit acquisition, cross-file ownership, and backend access-policy
threats remain with the excluded owners named above.

## Validation

Add a table-driven mock-keyring command regression for shared explicit coordinates,
both service-default directions, both account-default directions, distinct default
accounts, distinct service, and distinct account. Include an invalid shared survivor.
Run each through removal, assert config/default and secret lifetime, then remove the
last profile and assert cleanup. Test nondefault-survivor eligibility through the
locked helper; inspect removal/store transaction code to establish lock ordering.
Existing removal tests cover failed writes,
missing profiles, dangling defaults, default refusal, and invalid/credentialless
survivors. Exercise the CLI fixture in `01-config.sh`; no secret is seeded there.

Red: new shared-reference test fails with missing mock secret before production
change. Green: `make test-one T=remove_server`; then `make lint`, `make test`, and
`make functional-test` with Docker. Mutation: temporarily bypass survivor matching,
observe that regression fail, and restore. Documentation is checked by reading
against implemented behavior; prose wording has no task-specific executable test.

# Shared keyring removal implementation plan

Branch: feat/shared-keyring-removal-977. Base: main.
Scope: q977-18ee8f98, issue #977. Full-spec; M denominator 250 changed lines.
Spec: docs/workflow/specs/2026-12-02-shared-keyring-removal-design.md.
Expected implementation size: 245–270 changed lines (M). The observed four-file diff
is 251 lines: 19 removal, 185 regression, 34 functional, and 13 CLI reference.
The initial 220–250 estimate missed comment/formatting and documentation lines;
the same criteria and fixed denominator remain unchanged.

## Task 1 — preserve entries named by surviving profiles (Cast)

Tightly coupled transaction, command regression, functional fixture, and documentation
form one unit. Owner remains removal; existing KeyringRef default helpers are consumed
without migration, obsolete paths, or compatibility paths. Criteria C1–C4.

Files: modify src/commands/config/remove.rs, src/commands/config/remove_tests.rs,
docs/bzr-cli.md, tests/functional/phases/01-config.sh. No config model edit required.

Interfaces: consume existing `KeyringRef::service_or_default(&self) -> &str` and
`account_or_default<'a>(&'a self, server_name: &'a str) -> &'a str`;
`remove_locked(name: &str, path: Option<&Path>) -> Result<Option<KeyringRef>>` stays
private with unchanged signature. The handler consumes its optional cleanup entry.
`Config::update_locked_if_at` still persists only ConfigChange::Write and returns
errors before cleanup. Test fixtures use the existing process-only keyring store,
explicit config paths, and inert secrets; no environment secret variables are needed.

Verification inventory:

- C1/C2 coordinate sharing and last-reference lifetime. Mode: focused-test.
  Case `remove_server_preserves_shared_keyring_coordinates` in remove_tests.rs
  iterates eight coordinate cases including an invalid shared survivor, stores inert
  secrets at distinct fixture coordinates, and checks both profiles' effective
  entries before/after removal. Expected red: retrieval of shared secret fails.
  Green command: `make test-one T=remove_server` (all selected tests pass).
- C1 nondefault-survivor eligibility. Mode: focused-test. Case
  `remove_server_locked_snapshot_preserves_survivor_reference` calls the locked
  helper with on-disk survivors and asserts no cleanup reference is returned.
  Expected red: cleanup reference is Some. Same green command. Inspection of
  remove.rs and store.rs establishes lock ordering; this static fixture does not
  reproduce a concurrent write.
- C3 failure/repair/default safeguards. Mode: focused-test. Existing
  `remove_server_keeps_the_secret_when_the_config_write_fails`,
  `remove_server_default_with_others_refuses`,
  `remove_server_succeeds_with_other_structurally_invalid_server`, and
  `conditional_config_remove_preserves_missing_file_and_clears_dangling_default`
  cover these contracts. The dangling-default case runs in `make test` (its name
  does not match `remove_server`); other cases use the same focused green command.
  Controlled bypass of the write error
  would fail the existing file/secret assertions, so no redundant fixture is added.
- C4 real CLI behavior. Mode: focused-test. Add semantic cases
  `config-remove-server-preserves-shared-keyring-reference` and
  `config-remove-server-credentialless` in 01-config.sh. Expected red under old
  behavior: removal tries backend cleanup; unit regression is the deterministic
  red proof. Green command: `make functional-test` with reachable Docker and
  Podman excluded from PATH, all functional cases pass.
- CLI reference and design/ADR prose. Mode: task-test-not-applicable. Human-readable
  semantics have no executable consumer or meaningful wording assertion; inspect
  text against the tested cleanup behavior.

Steps:

1. Add the matrix regression using a new fixture config per case. Use unique
   services/accounts (including distinct fixture names when testing default accounts),
   install the in-memory store, and store `inert-removal-secret` for referenced
   coordinates. Set default to survivor. Include explicit/default service equivalence
   both directions, explicit/default account equivalence both directions, distinct
   default accounts, differing services, differing accounts, and invalid shared
   survivor. Verify removal reports success, removes the selected profile, preserves
   survivor/default, retains shared secrets or deletes unshared ones, and deletes the
   final entry when removing the survivor. This final removal cleans the mock fixture.
   Exact regression code (rustfmt will lay out long calls):

   ```rust
   #[cfg(feature = "keyring")]
   #[tokio::test]
   async fn remove_server_preserves_shared_keyring_coordinates() {
       use crate::config::KeyringRef;
       use crate::credentials::keyring;
   
       keyring::install_test_store();
       let cases = [
           (
               Some("q977-exact"),
               Some("account"),
               Some("q977-exact"),
               Some("account"),
               true,
           ),
           (
               None,
               Some("q977-service-omitted"),
               Some("bzr"),
               Some("q977-service-omitted"),
               true,
           ),
           (
               Some("bzr"),
               Some("q977-service-explicit"),
               None,
               Some("q977-service-explicit"),
               true,
           ),
           (
               Some("q977-account-omitted"),
               None,
               Some("q977-account-omitted"),
               Some("q977-removed"),
               true,
           ),
           (
               Some("q977-account-explicit"),
               Some("q977-survivor"),
               Some("q977-account-explicit"),
               None,
               true,
           ),
           (
               Some("q977-default-accounts"),
               None,
               Some("q977-default-accounts"),
               None,
               false,
           ),
           (
               Some("q977-service-left"),
               Some("account"),
               Some("q977-service-right"),
               Some("account"),
               false,
           ),
           (
               Some("q977-accounts"),
               Some("left"),
               Some("q977-accounts"),
               Some("right"),
               false,
           ),
       ];
       for (service, account, survivor_service, survivor_account, shared) in cases {
           let removed = KeyringRef {
               service: service.map(str::to_owned),
               account: account.map(str::to_owned),
           };
           let survivor = KeyringRef {
               service: survivor_service.map(str::to_owned),
               account: survivor_account.map(str::to_owned),
           };
           assert_keyring_reference_removal(removed, survivor, shared).await;
       }
   }
   
   #[cfg(feature = "keyring")]
   async fn assert_keyring_reference_removal(
       removed: crate::config::KeyringRef,
       survivor: crate::config::KeyringRef,
       shared: bool,
   ) {
       use crate::credentials::keyring;
   
       let (_tmp, config_path) = setup_empty_isolated_env();
       seed_inline_server_at(
           &config_path,
           "q977-survivor",
           "https://keep.invalid",
           "inert",
       )
       .await;
       seed_inline_server_at(
           &config_path,
           "q977-removed",
           "https://drop.invalid",
           "inert",
       )
       .await;
       crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
           for (name, entry) in [("q977-removed", &removed), ("q977-survivor", &survivor)] {
               let server = config.servers.get_mut(name).unwrap();
               server.api_key = None;
               server.api_key_keyring = Some(entry.clone());
           }
           // Invalid survivors still protect a reference on the repair path.
           if removed.service.as_deref() == Some("q977-exact") {
               config.servers.get_mut("q977-survivor").unwrap().api_key = Some("inert".into());
           }
           Ok(())
       })
       .unwrap();
       for (name, entry) in [("q977-removed", &removed), ("q977-survivor", &survivor)] {
           keyring::store(
               entry.service_or_default(),
               entry.account_or_default(name),
               "inert-removal-secret",
           )
           .unwrap();
       }
   
       run_config_action_json_at(
           &config_path,
           ConfigAction::RemoveServer {
               name: "q977-removed".into(),
           },
       )
       .await;
       let config = load_config_unvalidated_at(&config_path);
       assert!(!config.servers.contains_key("q977-removed"));
       assert!(config.servers.contains_key("q977-survivor"));
       assert_eq!(config.default_server.as_deref(), Some("q977-survivor"));
       let secret = keyring::retrieve(
           removed.service_or_default(),
           removed.account_or_default("q977-removed"),
       );
       if shared {
           assert_eq!(secret.unwrap(), "inert-removal-secret");
       } else {
           assert!(secret.is_err());
       }
       assert_eq!(
           keyring::retrieve(
               survivor.service_or_default(),
               survivor.account_or_default("q977-survivor")
           )
           .unwrap(),
           "inert-removal-secret"
       );
       run_config_action_json_at(
           &config_path,
           ConfigAction::RemoveServer {
               name: "q977-survivor".into(),
           },
       )
       .await;
       assert!(keyring::retrieve(
           survivor.service_or_default(),
           survivor.account_or_default("q977-survivor")
       )
       .is_err());
       let config = load_config_unvalidated_at(&config_path);
       assert!(config.servers.is_empty());
       assert!(config.default_server.is_none());
   }
   
   #[test]
   fn remove_server_locked_snapshot_preserves_survivor_reference() {
       let (tmp, _) = setup_empty_isolated_env();
       let path = crate::test_helpers::write_config_to(
           &tmp,
           "default_server = 'unrelated'\n\
            [servers.unrelated]\nurl = 'https://default.invalid'\n\
            [servers.keep]\nurl = 'https://keep.invalid'\n\
            [servers.keep.api_key_keyring]\nservice = 'q977-snapshot'\naccount = 'shared'\n\
            [servers.drop]\nurl = 'https://drop.invalid'\n\
            [servers.drop.api_key_keyring]\nservice = 'q977-snapshot'\naccount = 'shared'\n",
       );
       assert!(super::remove_locked("drop", Some(&path)).unwrap().is_none());
       let config = load_config_unvalidated_at(&path);
       assert!(!config.servers.contains_key("drop"));
       assert!(config.servers.contains_key("keep"));
   }
   ```

2. Add the locked-helper assertion on an isolated TOML fixture with shared coordinates
   held by a nondefault survivor and a separate unrelated credentialless default.
   Run `make test-one T=remove_server`; record its missing-secret/Some-entry red result.
3. Replace the unconditional removed-reference assignment with this code:

   ```rust
   keyring_entry = removed.and_then(|server| server.api_key_keyring).filter(|entry| {
       !config.servers.iter().any(|(survivor_name, server)| {
           server.api_key_keyring.as_ref().is_some_and(|survivor| {
               entry.service_or_default() == survivor.service_or_default()
                   && entry.account_or_default(name)
                       == survivor.account_or_default(survivor_name)
           })
       })
   });
   ```

   Update the handler documentation and transaction comment to explain cleanup only
   for unreferenced entries in the committed removal snapshot. Preserve the existing
   `?` after update and deletion, default guard, and unvalidated policy.
4. Run `make test-one T=remove_server` green. Temporarily replace survivor matching
   with unconditional eligibility and run the regression alone; expect failure,
   restore, and rerun green. Record both observations.
5. Extend 01-config.sh with an isolated temporary TOML containing default survivor
   and removed profile sharing unique fictitious service/account coordinates, plus
   a credentialless profile. Create no keyring entry. Remove the shared profile,
   inspect config show for survivor/reference/default, remove credentialless profile,
   and inspect again. Clean only the fixture directory created by these cases using
   `rmdir`/`unlink` or recoverable cleanup. Keep semantic test_begin IDs.
6. In docs/bzr-cli.md describe effective service/account matching per profile,
   preservation of shared entries, last-reference deletion after commit, failed-write
   safety, and the snapshot limit. No new flag, output, or error contract.
7. `cargo fmt`; `make lint`; `make test`; `make functional-test` (default bz50).
   All must exit 0. No real-keychain test is needed for process-only regression;
   functional shared path must skip backend cleanup. Review diff and commit with
   Conventional Commit `fix(config): preserve shared keyring entries on removal`.

Rollback: reverting the code commit restores previous removal behavior; config
format is unchanged. A post-commit backend failure may retain an orphan as before.
No deferrals, follow-up candidates, rejected findings, or open notes at plan creation.

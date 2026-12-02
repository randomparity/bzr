# Shared keyring lifecycle implementation plan

Issue #996; scope q996-f047989b; base main eec3c7d9.
Expected implementation size: 800–1100 changed lines (M), dominated by coordinate/failure tests
(550–750), production lifecycle/helper changes (150–250) and help/functional coverage (60–100).
The initial 400–650 estimate undercounted formatted coordinate tables, inert fault injection,
and per-boundary assertions. All added cases implement C1–C5; no scope/complexity change follows.
The fixed denominator remains 250 from WORK:SCOPE, independent of this file-map estimate.
Branch fix/shared-keyring-unset-rename-996; worktree external. Guardrails make lint,
make test, Docker make functional-test; full pre-push make test owns final candidate proof.
Cast execution: all changes share one coordinated lifecycle and mock-proof unit.
No deferred work beyond the frozen exclusions; ADR index row pending for coordinator.

## Task 1 — executable credential lifetime and destination contracts

Files: src/commands/config/{keyring,rename,remove}.rs and sibling *_tests.rs;
src/credentials/keyring.rs, keyring_tests.rs, keyring_stub.rs, keyring_stub_tests.rs.
C1–C4 consume Config::update_locked_without_validation_at(path, FnOnce(&mut Config)
-> Result<()>) -> Result<Config> and KeyringRef::{service_or_default,
account_or_default}; these exist in src/config/{store,model}.rs.

Interfaces: add command-local `pub(super) fn references_entry(config: &Config,
service: &str, account: &str) -> bool`; backend `pub(crate) fn require_absent(service: &str,
account: &str) -> Result<()>` plus disabled-feature stub; private `rename_locked(old:
&str, new: &str, path: Option<&Path>) -> Result<Option<String>>` returns only an
unreferenced source service eligible for postcommit deletion. Unset retains the
captured pair as Option<(String, String)> for output, never a nonempty-string sentinel,
and records a separate shared flag inside its mutator. Shared empty-service references must
succeed without backend access. An absent captured pair returns an internal Config error.

Verification inventory:
- C1 lifetime/defaults/invalid survivors: Mode: focused-test; keyring_tests.rs
  `unset_keyring_preserves_shared_coordinates`; red: survivor retrieval fails after
  unset. Green: `make test-one T=unset_keyring`.
- C2/C3 rename shared cleanup and destination failures: Mode: focused-test;
  rename_tests.rs `rename_server_preserves_shared_source`, destination refusal and
  failure-boundary tests; red: shared source disappears or destination overwritten.
  Green: `make test-one T=rename_server`.
- C3 backend absence/error semantics: Mode: focused-test; credentials/keyring_tests.rs
  `require_absent_*`; red: after command-level behavioral reds, introduce a compilable deliberately permissive
  helper; occupied/read-error assertions then fail. Green: `make test-one T=require_absent`.
- C5 human guidance for shared and repaired profiles: Mode: focused-test;
  keyring_tests.rs shared matrix and unset_keyring_repairs_a_target_with_conflicting_sources;
  old text fails the conditional-source and shared-owner assertions. Green:
  `make test-one T=unset_keyring` and `make test-one T=functional_runner_isolates_inherited_config`.
- C4 explicit account and remove caller migration: Mode: focused-test; existing
  explicit-account rename and removal coordinate cases; deliberately forcing the
  move/predicate false must fail. Green: `make test-one T=remove_server` plus rename run.

Steps:
1. Add compilable command-level regression cases first using existing install_test_store, explicit config paths
   and raw unvalidated config setup. Existing config::set_fail_after_temp provides
   deterministic config failure. Extend only inert test store with coordinate-scoped
   read/store/delete failure injection, removed by test guard drop; no OS backend calls.
2. Run unset/rename behavioral reds against old lifecycle paths before adding require_absent
   tests. Then add the compilable permissive helper plus helper tests; observe their reds.
   Retain actual assertion failures, not compilation failures.
3. Implement the predicate using config.servers.iter().any, each optional keyring ref,
   service_or_default equality and account_or_default(survivor_name) equality.
   Replace remove's inline any predicate with this call after target removal.
4. Unset retains its existing locked read and error checks, clears keyring reference,
   computes shared using the captured pair, then deletes postcommit only when unshared.
5. Implement require_absent by entry_for(...).get_password(): NoEntry => Ok(()),
   Ok(_) => actionable BzrError::Keyring occupied error without secret text,
   Err(error) => existing map_error. Disabled feature returns existing UNSUPPORTED.
6. rename_locked owns the locked closure: check old exists/new absent; for default
   account reject references_entry(config, service, new), require_absent, retrieve old,
   store new; remove old/insert new/update default; clear cleanup service if resulting
   config still references old. handle calls it, deletes returned source postcommit,
   then emits existing ConfigResult::renamed. Delete the obsolete pre-lock snapshot path.
7. Run focused commands green. Controlled violations: force shared result false and
   bypass require_absent independently; observe named tests fail; restore and rerun.
   Byte-for-byte old-config assertions cover only pre-replacement failures. Directory-sync
   failure after replacement may expose new config while preserving source and skipping cleanup.
   Assert both mock entries/config at each supported injected boundary.

Acceptance: all named cases pass; explicit account performs no backend mutation; last-source
cleanup remains postcommit; no rollback deletion exists. Source stays usable on every failed
precommit operation except a source already missing/unreadable before entry. Test guards clear
all injected faults and credentials. Final whole-branch review checks lock/snapshot ordering.

## Task 2 — consumer contract and real-container coverage

Files: src/cli/config.rs, docs/bzr-cli.md, tests/functional/phases/01-config.sh.
Consumes Task 1 command behavior; no public signature changes.

Verification inventory:
- Installed help and reference prose: Mode: task-test-not-applicable; prose has no
  machine consumer whose behavior changes, so inspect rendered --help and source.
- Config functional phase shared unset/refusal/explicit-account rename and credentialless state:
  Mode: focused-test; semantic IDs config-unset-keyring-preserves-shared-reference,
  config-rename-server-refuses-referenced-keyring-destination,
  config-rename-server-explicit-shared-account;
  old unset attempts a real keyring deletion and fails on container/headless hosts,
  while old rename reaches the keyring instead of returning reference refusal.
  Green: Docker `make functional-test`, with broken Podman directory excluded from PATH.

Steps:
1. Update installed help and CLI reference to describe shared-reference retention,
   destination refusal, explicit-account bypass, postcommit cleanup and orphan risk. Distinguish
   pre-replacement errors from a directory-sync error after new config becomes visible.
2. Extend existing inert shared config sandbox, never creating OS keyring secrets.
   Unset one shared profile and verify survivor/config. Rename explicit-account survivor
   and verify preserved reference. Build another config with missing source plus a
   survivor naming the default-account destination; expect exit 12/reference refusal
   before OS access. Assert unset leaves api_key_source none; existing phase 02
   credentialless-named-server-info covers that same source state against real Bugzilla.
   Keep phase 01 local-only because the config-isolation integration fixture runs it offline.
3. Run make lint (format/clippy/layout/functional IDs/no-spawn/shell), make test,
   Docker make functional-test, and inspect --help output. The phase uses harness
   test_begin/assert helpers and existing cleanup, with stable unique semantic IDs.

Acceptance: no live credentials; existing phase 02 public read reaches real Bugzilla, config output
shapes remain unchanged and each documented rule matches Task 1 behavior. Commit logical
implementation and review fixes only after relevant checks pass. No merge; deliver green
MERGEABLE PR and MERGE-READY handoff through quest publication helpers.

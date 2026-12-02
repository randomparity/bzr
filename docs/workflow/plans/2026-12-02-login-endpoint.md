# Login endpoint persistence plan (#975)

Goal: persist a login token/email only to its original named endpoint.
Architecture: retain the command's locked config mutator and existing client URL
normalization. Insert the identity predicate before mutation, leaving transport,
config ownership and caller interfaces unchanged. Stack: Rust, Tokio, wiremock, Bash.

Expected implementation size: 150–240 changed lines (M) — one predicate, deterministic race fixtures, auth functional regression and user documentation.

## Global Constraints

Rust 1.89.0; rust-version 1.89; current-thread Tokio runtime; no thread spawning;
no new dependencies; preserve declared release targets; Writers owns CLI output.

## File map

- `src/commands/auth.rs`: existing auth owner; add locked endpoint comparison.
- `src/commands/auth_tests.rs`: exercise the actual command with an inert wiremock
  responder that edits config after login request reception and before its response.
- `tests/functional/phases/02-server-auth.sh`: real-server initially credentialless
  named login, persisted email/token and logout; no live race experiment.
- `docs/bzr-cli.md`, existing auth design: document the implemented persistence rule.

## Task 1 — bind and prove login persistence

These edits form one coupled deliverable; execute directly with forge Cast.
No owner transition, public interface, caller migration or compatibility path changes.

Interfaces: existing `execute(&AuthAction, &CommandContext, &mut Writers<'_>) -> Result<()>`;
`Config::update_locked_at(Option<&Path>, impl FnOnce(&mut Config) -> Result<()>) -> Result<Config>`;
`BugzillaClient::base_url(&self) -> &str`; no new production helper interface.

Verification inventory:

- Mode: focused-test — changed/removed endpoints preserve bytes and emit no success;
  parameterized `login_rechecks_profile_before_persisting` in `auth_tests.rs`. Red:
  changed endpoint unexpectedly succeeds and replaces fields. Assert the config-error
  variant, profile name, URL-change reason and retry instruction; removal must name
  the profile and removal reason. Green command:
  `make test-one T=login_rechecks_profile_before_persisting`.
- Mode: focused-test — unchanged/trailing-slash-only endpoints still save token/email;
  same command fixture, plus existing login success tests. Red control: replace
  predicate with unconditional rejection and observe unchanged case fail.
- Mode: focused-test — credential source introduced during request remains protected;
  same deterministic responder fixture with inline/environment/keyring/command API-key
  sources; expect config error and unchanged bytes. Red control: remove locked slot
  check and observe mutation/error mismatch.
- Mode: focused-test — live command writes token/email and successfully logs out on
  initially credentialless named profile; phase02 case `login-persists-bound-profile`.
  Red control: omit token assignment and observe token assertion fail; green:
  `make functional-test` on the default real Bugzilla container.
- Mode: task-test-not-applicable — CLI reference and design prose explain the rule;
  no executable consumer interprets this prose and a wording snapshot proves no behavior.

Steps:

1. Add the responder-driven tests before production changes. The responder uses
   `Config::update_locked_at` or writes a valid inert replacement file after reception;
   capture replacement bytes for equality. Use no timing sleeps or spawned runtime tasks.
2. Run the focused command; retain its real red output. Add this exact production guard
   immediately after the locked lookup and before `ensure_token_slot`:

   ```rust
   if server.url.trim_end_matches('/') != client.base_url() {
       return Err(BzrError::config(format!(
           "server '{name}' URL changed while login was running; retry auth login"
       )));
   }
   ```

3. Re-run the focused command and the existing auth module tests. Exercise the two
   controlled violations named above and restore production behavior after red proof.
4. Extend phase02 after its `_sa_server_key` helper: configure a distinct credentialless
   profile, run real login, assert nonempty token and current email, run logout and
   assert token absent. Use existing harness helpers and fixture credentials only.
5. Update auth design and CLI documentation. Run `make lint`, `make test`, and at least
   `make functional-test` using Docker. Commit the logical fix only after green gates.

Rollback: ordinary revert restores the previous command; no persisted format changed.
Temporary config fixtures belong to TempDir or the functional harness cleanup.

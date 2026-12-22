# Implement safe server profile updates

Goal: implement #1339's partial profile edits without implicit credential/trust movement.
Architecture: new CLI args feed one config-command edit description and pure patch builder.
The handler uses the existing locked store; optional certificate capture is outside its lock,
followed by a snapshot check and patch against the reloaded profile. Existing output types carry
normal success and secret-free dry-run intent. Stack: Rust/clap/serde/Tokio and sourced Bash tests.
Expected implementation size: 1100–1800 changed lines (L) — roughly 450–650 command/CLI/dispatch,
450–750 native/schema tests, 150–250 functional cases and 50–150 docs/version references.

## Global Constraints

Rust 1.89.0 toolchain; Cargo rust-version 1.89; no new dependencies or persisted fields.
Preserve current-thread Tokio and supported macOS, Linux and Windows behavior.
Use the existing Writers/output envelope; schema contract version becomes 4.0.7 (ADR0007).
No real keychain access in tests; use synthetic credentials and isolated configuration paths.
No secret-store deletion, helper execution, credential resolution or token revocation.

## File map and contracts

- src/cli/config.rs, config_tests.rs: add UpdateServer args and clear-field enum; old action intact.
- src/commands/config/mod.rs and new update_server.rs/update_server_tests.rs: local dispatch,
  patch, preview and capture guard; reuse Config/ServerConfig validation, no resolver duplication.
- src/lib.rs, lib_tests.rs; src/commands/runtime/invocation/capabilities.rs: anonymous local
  dry-run capability and accurate supported-command inventory without changing other commands.
- src/output/mod.rs: 4.0.7. Existing output/resources/config.rs ConfigResult::configured can be
  reused with is_update=true; normal result retains its shape. Preview type is local to handler.
- schemas/config-result.json, dry-run-result.json; src/commands/schema_tests.rs: document update
  and validate preview without narrowing pre-existing generic changes objects.
- tests/functional/phases/01-config.sh: isolated profile update and real-container readback;
  existing credentialed test and credentialless public server remain usable afterward.
- docs/bzr-cli.md and content/skills/bzr-setup/SKILL.md, bzr-reference/reference/commands.md:
  new CLI syntax, scope and acknowledgement-consent boundary, remove hand-edit workaround.
- Version-only: README.md, content/skills/bzr-reference/reference/json-recipes.md,
  tests/functional/phases/{08-bugs,08e-bugs-restricted-access,18a-json-envelope,
  18d-dependency-analysis}.sh. Replace exact 4.0.6 references with 4.0.7.
- Spec and ADR0238 remain; archive and retire this plan after Forge before branch review.

No ownership moves, compatibility shims, alternate persisted formats or index changes.
The existing set-server path remains because its replacement semantics are explicitly protected.

## Task 1: partial-edit command, integration and public guidance

One tightly coupled deliverable: parsing, patching, dispatch and documentation must agree.

### Interfaces

Consume Config::read_unvalidated_at(Option<&Path>) -> Result<Config>,
Config::update_locked_at(Option<&Path>, impl FnOnce(&mut Config) -> Result<()>) -> Result<Config>,
Config::validate(), ServerConfig::validate(&str), ServerConfig::matches_endpoint(&str),
tls::tofu::probe_server_cert(&str, Duration) -> Result<(String,String,Option<String>)>,
tls::tofu::confirm_pin() -> Result<bool>, and ConfigResult::configured(...,true).
New CLI UpdateServerArgs is owned and borrowed by handle; pure patch consumes &args and
&ServerConfig and returns a validated proposed ServerConfig. Optional capture is separately
injected as data; snapshot check compares original endpoint/TLS values with the latest profile.
No later tasks depend on a new public Rust API.

### Verification inventory

- CLI grammar/conflicts and clear vocabulary — Mode: focused-test; src/cli/config_tests.rs
  update_server parser tests; red unknown subcommand, green make test-one T=update_server.
- Omission preservation, clear/set conflicts, no changes, missing name, credential replacement
  across five source kinds, TLS switching and merged validation — Mode: focused-test;
  update_server_tests.rs; red command unavailable, green make test-one T=update_server.
- Endpoint credential/TLS disposition, slash identity, discovery invalidation, explicit override
  retention — Mode: focused-test; update_server_tests.rs seeded discovery and trust profiles;
  red absent behavior, green make test-one T=update_server.
- Offline/no-write/secret-free preview including pending capture; matching validation errors —
  Mode: focused-test; update_server_tests.rs assert bytes and absence of lock creation;
  red unsupported action/preview, green make test-one T=update_server.
- Capture success/cancel/error/no-input and concurrent endpoint/trust changes vs unrelated edits —
  Mode: focused-test; update_server_tests.rs injected async capture/confirmation boundary;
  red stale commit accepted or missing command, green make test-one T=update_server.
- Global anonymous dry-run dispatch and inventory — Mode: focused-test; src/lib_tests.rs;
  red global refusal, green make test-one T=dry_run.
- New preview schema and unchanged success shape — Mode: focused-test; schema_tests.rs;
  red absent typed preview fields/schema expectations, green make test-one T=schema.
- Real profile update remains usable, credentialless update, endpoint guard, no-write preview,
  clear and output — Mode: focused-test; phases/01-config.sh; red unknown subcommand before
  implementation, green full sequential functional-test-bz50/bz52/bz53 with approved images.
- Embedded agent guidance — Mode: focused-test; fresh evaluator cases in spec, red old guidance
  chooses replacement/manual edit, green changed guidance chooses update and preserves consent.
- Human CLI docs and ADR prose — Mode: task-test-not-applicable; no executable consumer of the
  explanation exists. CLI grammar/schema/embedded-skill checks prove their respective contracts.
- Version references — Mode: focused-test; existing phase18a/schema drift assertions reject
  mismatched envelope; green make test-one T=schema plus full functional matrix.

### Ordered execution

1. Add owned CLI args/clear enum and parser/command/dispatch tests first. Keep options explicit;
   no Debug derivation on secret-bearing args. Demonstrate focused test failures before routing
   and pure patch implementation. Use sibling test modules and isolated config paths.
2. Implement structural conflict validation and parse helper JSON without resolving credentials.
   For each field: omitted retains; set replaces; clear resets. Check endpoint preconditions
   against old values before clearing. Source replacement clears five fields; TLS replacement
   clears three exclusive modes and stale metadata/ack before setting the requested mode.
   Preserve explicit overrides; clear discovery only on changed endpoint. Validate proposed data.
3. Route real non-capture updates through update_locked_at and produce existing ConfigResult.
   Build dry-run from read_unvalidated_at plus identical patch and Config::validate, without
   calling the store update helper. Emit only field names and the two boolean intent markers.
4. Add a small testable capture boundary around the existing async probe and confirmation.
   Prevalidate before probing; on no-input return InputValidation first. Copy endpoint and six
   trust fields for comparison. After capture/confirmation, under the existing lock require
   matching snapshot, reapply patch, add captured pin/issuer fields, validate and persist.
   Use synthetic injected capture results/errors/cancellation to test orchestration and race
   outcomes without changing public interfaces, accessing secrets or contacting real servers.
5. Add anonymous local dry-run capability to the supported inventory without marking config
   mutations credential-required. Separate inventory expectations for this local command from
   the existing authenticated network mutations. Preserve unsupported-command refusal paths.
6. Extend schema tests using the normal serializer/result and published schemas; keep the shared
   schema permissive for old resources. Bump 4.0.6→4.0.7 in output constant and approved references.
   Verify actual payload fields/array contents and rejection or acceptance properties, not prose.
7. Extend phase01 using isolated temp configs and named synthetic profiles. Apply email edit to
   an existing authenticated profile and prove a real server read still works; exercise a
   credentialless profile; compare config bytes before/after dry-run, and test clear/missing/
   endpoint rejection. Keep main harness profile/default restored. Run expected-failure CLI
   case before implementation where it can be done without a container.
8. Update CLI and embedded setup/reference prose. Evaluate spec cases once in a fresh worker;
   correct defensible instruction findings, at most one confirming evaluation. No prose snapshots.
9. Run scoped tests, cargo fmt -- --check and applicable lint. Deliberately remove an endpoint
   credential guard and observe the matching test fail, then restore; remove the capture stale
   state guard and observe the race test fail, then restore. Save concise red/green proof privately.
10. Review diff for readable names, functions<=100 lines, complexity<=8, lines<=100 and no new
    secrets. Run make check-commit, make lint, make skills-test sequentially; commit green logical
    changes with protected hooks. Record first real run findings and complete native evidence.
11. Build fixed committed release binary; record HEAD/digest. Run approved bz50, bz52, bz53
    matrix sequentially, with digest/HEAD comparison and successful container-absence listing
    after each. Preserve original long-command handles; release exclusive VM explicitly.
12. Archive this reviewed plan privately and retire it without dangling links before whole-branch
    review. Record Forge contract proof, reviewed commits and full guard evidence in private ledger.

Rollback: abort before persistence on validation/capture/snapshot errors; store owns atomic-write
cleanup. Restore temporary controlled mutations immediately and verify restoration. Test fixtures
own their temp directories. Do not delete another run's files/containers or invoke secret stores.
Deferrals: none.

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

- src/cli/mod.rs: only the D222 Config help paragraph, explaining explicit capture/offline preview.
- src/cli/config.rs, config_tests.rs: add inline UpdateServer fields and constrained clear strings; old action intact.
- src/commands/config/mod.rs and new update_server.rs/update_server_tests.rs: local dispatch,
  patch, preview and capture guard; reuse Config/ServerConfig validation, no resolver duplication.
- src/lib.rs, lib_tests.rs; src/commands/runtime/invocation/capabilities.rs: anonymous local
  dry-run capability and accurate supported-command inventory without changing other commands.
- src/output/mod.rs: 4.0.7. Existing output/resources/config.rs ConfigResult::configured can be
  reused with is_update=true; normal result retains its shape. Preview type is local to handler.
- schemas/config-result.json, dry-run-result.json; src/commands/schema_tests.rs: document update
  and validate preview without narrowing pre-existing generic changes objects.
- tests/functional/phases/01-config.sh: local update/config readback, clear, preview and error cases;
  preserve its offline-isolation contract. tests/functional/phases/02-server-auth.sh: isolated
  credentialed/credentialless profile edits followed by real server reads, runner-owned cleanup.
  No skip or new fixture gate (D223).
- content/skills/bzr-reference/reference/commands.yml: D224 update-server token in config row
  only; existing verb/flag/skills checks remain unchanged.
- docs/bzr-cli.md and content/skills/bzr-setup/SKILL.md, bzr-reference/reference/commands.md:
  new CLI syntax, scope and acknowledgement-consent boundary, remove hand-edit workaround.
- Version-only: README.md, content/skills/bzr-reference/reference/json-recipes.md,
  tests/functional/phases/{08-bugs,08e-bugs-restricted-access,18a-json-envelope,
  18d-dependency-analysis}.sh. Replace exact 4.0.6 references with 4.0.7.
- src/server_url.rs and server_url_tests.rs; tools/http-diagnostics/server-urls.tsv and tools/http-diagnostics/policy.tsv;
  docs/development/url-consumers.md: D221 capture-origin helper, tests and reviewed operations.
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
New command-owned UpdateServerArgs borrows destructured inline ConfigAction::UpdateServer
fields through the same mapping as SetServerArgs; no cli/mod.rs export is needed. Its clear
member borrows validated strings. Pure patch consumes &UpdateServerArgs and &ServerConfig and
returns a validated proposed ServerConfig. Consume the new shared
server_url::certificate_probe_origin(&str) -> Result<String> for D221 capture targeting. Optional capture is separately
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
- Capture URL/display and HTTPS-only eligibility — Mode: focused-test; server_url_tests.rs
  plus injected update_server_tests.rs; red missing helper/incorrect raw target or display,
  green make test-one T=certificate_probe_origin and make test-one T=update_server.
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

1. Add inline CLI variant fields/constrained clear strings and command-owned borrowed arguments and parser/command/dispatch tests first. Keep options explicit;
   no Debug derivation on secret-bearing args. Demonstrate focused test failures before routing
   and pure patch implementation. Use sibling test modules and isolated config paths.
2. Implement structural conflict validation and parse helper JSON without resolving credentials.
   For each field: omitted retains; set replaces; clear resets. Check endpoint preconditions
   against old values before clearing. Source replacement clears five fields; TLS replacement
   clears three exclusive modes and stale issuer metadata before setting the requested mode.
   Clear acknowledgement on changed endpoint, clear insecure or leaving insecure; retain an
   omitted acknowledgement when merely restating insecure at the same endpoint (including
   slash-only URL edits). Apply explicit acknowledgement afterward. Set/clear auth method and
   its pinned provenance together; clearing the explicit override retains same-endpoint
   detected auth. Test save/reload with a different detected method underneath.
   Preserve explicit overrides; clear discovery only on changed endpoint. Validate proposed data.
3. Route real non-capture updates through update_locked_at and produce existing ConfigResult.
   Build dry-run from read_unvalidated_at plus identical patch and Config::validate, without
   calling the store update helper. Emit sorted unique explicit setter names (tls-pin-now stays
   tls-pin-now) and explicit clear names only; omit implicit metadata removals from arrays.
   Endpoint change alone sets discovery_invalidated even without cache. Pin-now sets
   pending_pin_capture. Assert exact token→api-key-env and cache-free repoint examples.
4. Add a small testable capture boundary around the existing async probe and confirmation.
   Add certificate_probe_origin in server_url using URL parsing, HTTPS+host eligibility and
   tuple-origin serialization only. Test userinfo/path/query/fragment removal, port and IPv6
   retention, invalid and non-HTTPS refusal; register operations and document the consumer.
   Prevalidate and derive the proposed origin offline (including dry-run); on no-input return
   InputValidation before probe/confirmation. Probe the proposed origin B, while copying the
   original endpoint A and six trust fields for the under-lock comparison. Before confirmation
   write escaped origin and escaped fingerprint through Writers, omitting issuer text; the
   existing helper owns its generic terminal prompt. Verify the injected B argument and
   displayed destination, synthetic control-bearing issuer omission, and A→C stale refusal. After capture/confirmation, under the existing lock require
   matching snapshot, reapply patch, add captured pin/issuer fields, validate and persist.
   Use synthetic injected capture results/errors/cancellation to test orchestration and race
   outcomes without changing public interfaces, accessing secrets or contacting real servers.
5. Add anonymous local dry-run capability to the supported inventory without marking config
   mutations credential-required. Separate inventory expectations for this local command from
   the existing authenticated network mutations. Preserve unsupported-command refusal paths.
6. Extend schema tests using the normal serializer/result and published schemas; keep the shared
   schema permissive for old resources. Bump 4.0.6→4.0.7 in output constant and approved references.
   Verify actual payload fields/array contents and rejection or acceptance properties, not prose.
7. Keep phase01 local using isolated temp configs and config readback; compare bytes before/after
   dry-run and test clear/missing/endpoint rejection. Add isolated profile edits and real
   authenticated/credentialless server reads in existing phase02, with runner-owned temp cleanup
   on normal and early exit. Verify make test-one T=functional_runner_isolates_inherited_config
   first, then the full native guards and matrix. Keep main harness profile/default restored. Run expected-failure CLI
   case before implementation where it can be done without a container.
8. Update CLI and embedded setup/reference prose, exact Command Tree flags and the approved
   commands.yml token. Reconcile the existing verb/flag/skills consumer checklist once. Evaluate spec cases once in a fresh worker;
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

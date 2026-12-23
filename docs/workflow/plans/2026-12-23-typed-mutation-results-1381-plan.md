# Typed mutation results implementation plan (#1381)

Goal: satisfy C1-C4 in the approved typed-mutation-results specification.
Architecture: commands retain validation, execution and human messages. Resource output
modules own typed serializable payloads; the shared saved writer owns its common shape.
Tech stack: Rust, serde, existing schema validator, wiremock and shell functional phases.
Expected implementation size: 1800–2800 changed lines (L) — result/caller, schema, test and documentation file map.
Basis: approximately 350 result/caller edits, 350 schema/registration edits,
800–1400 tests and 300 documentation/phase edits.
The fixed L denominator is 1000, independent of this estimate.

## Global Constraints

Rust 1.89.0, matching the project MSRV; current-thread Tokio; no new dependencies.
Preserve existing public Rust interfaces, command arguments, error behavior and table output.
Preserve existing JSON keys/values, action strings including install, requested bug-tag
deltas, nested per-item statuses, and NDJSON record boundaries.
Supported release targets remain x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc and aarch64-pc-windows-msvc.

## File and ownership map

| Files | Existing and intended responsibility; criterion |
| --- | --- |
| src/output/result_types.rs and sibling tests | Shared discriminators and typed SavedResult; C1/C4 |
| src/output/resources/{auth,bug,component,config,skills,attachment}.rs and sibling tests | Resource-owned result serialization; new auth module only; C1/C2/C4 |
| src/output/resources/mod.rs | Register auth resource owner; C2 |
| src/commands/auth.rs, bug/{tag,external_bug}.rs, component/update.rs | Replace inline payloads with output constructors; C2 |
| src/commands/config/import_bugzillarc.rs | Move private ImportResult to output config owner; C1 |
| src/commands/skills.rs, attachment/download.rs | Populate typed resource/action markers in internal literals; C1 |
| src/output/resources/{template,query}.rs | Pass respective resource into write_saved; C1 |
| src/commands/schema.rs and schema_tests.rs | Sorted schema publication and real-type drift coverage; C3 |
| schemas/{auth-result,saved-result,config-import-result,skills-install-result,bug-tag-result}.json | New contracts for existing output families; C3 |
| schemas/attachment-download-batch-result.json | Add bulk markers; C3 |
| src/output/mod.rs and approved literal version references | 4.0.9 patch; C3 |
| docs/bzr-cli.md, README.md, content/skills/bzr-reference/reference/{commands,json-recipes}.md | Explain implemented contract/version; C3 |
| approved tests/functional/phases/*.sh | Extend directly affected paths, schema listing and version assertions; C1-C4 |

Import presentation is the only owner transition: from the command-local private struct
to the existing config output module; migrate its one handle caller and remove the old
struct/import. New auth output has one command caller. Other owners are extensions.
Retain no duplicate/compatibility path; crate-private batch literals are updated directly.
No unrelated public API migration or accepted architecture decision changes.

## Task 1: Compatible markers and owned mutation payloads (C1-C4)

1. Extend existing auth/saved/import/skills/bulk command/output tests to assert markers,
   preserved exact keys and JSON/NDJSON shapes; run focused cases and record red.
2. Add the typed payload owners and migrate their direct command/writer callers.
3. Convert success/preview schema fixtures to serialized types; add the new schemas and
   marker validation, preserving existing external/component schemas and comment-tag schema.
4. Add negative schema tests for missing/wrong markers and extra fields. Update 4.0.9
   production/version references and approved documentation. Keep collector sync #1343.
5. Extend functional paths, run focused tests and guardrails, then commit the logical fix.

Interfaces consumed/produced within this coupled task:
- Existing write_result(value: &impl Serialize, human_message: &str, format: OutputFormat,
  out: &mut W) remains unchanged.
- SavedResult::new(name: &str, verb: &str, resource: ResourceKind) returns SavedResult<'_>.
  write_saved(result: &SavedResult<'_>, human_message: &str, format: OutputFormat,
  out: &mut W); its template/query wrappers construct their respective typed resource.
- AuthResult::logged_in(server: &str) and logged_out(server: &str) return AuthResult<'_>.
- BugTagResult::new(bug_id: u64, added: &[String], removed: &[String]) returns
  BugTagResult<'_>; ExternalBugResult::new(bug_id: u64, tracker_id: u64,
  external_id: &str, action: ActionKind) returns ExternalBugResult<'_>.
- ComponentUpdateResult::new(product: &str, component: &str) and
  ComponentUpdateDryRunResult::new(params: &UpdateComponentParams<'_>) retain the
  target names and three nullable changes.
- ImportResult::new(imported: usize, unsupported_password_credentials: usize,
  unsupported_certificates: usize, config_file: &str) returns ImportResult<'_>.
- Existing bulk/skills result structs gain internal resource fields; bulk also gains
  action. Existing write_attachment_batch and write_skills_install signatures stay.

Verification inventory:
- Mode: focused-test src/commands/auth_tests.rs plus new output/resources/auth_tests.rs;
  expected red missing resource for existing login/logout; green make test-one T=auth;
  assert exact server/action/resource keys and synthetic secret absence in both formats.
- Mode: focused-test output/resources/{template,query}_tests.rs and result_types_tests.rs;
  red missing resource in saved outputs; green make test-one T=saved; preserve lowercased
  verbs and table strings, one bare NDJSON record.
- Mode: focused-test commands/config/import_bugzillarc_tests.rs; red missing config/imported;
  green make test-one T=import_bugzillarc; preserve counts/config_file and credentialless use.
- Mode: focused-test output/resources/skills_tests.rs and attachment_tests.rs;
  red missing resource/action markers; green make test-one T=skills and
  make test-one T=batch; preserve global/project, empty/mixed/error details and record count.
- Mode: focused-test commands/bug/{tag,external_bug}_tests.rs and component/update_tests.rs,
  with schema_tests.rs serialized typed fixtures; controlled discriminator/field mutation
  must fail; green make test-one T=mutation, make test-one T=tag,
  make test-one T=external_bug and make test-one T=component.
- Mode: focused-test commands/schema_tests.rs; red missing schema/invalid new discriminator;
  green make test-one T=schema; cover real serialized types and negative contracts.
- Mode: focused-test approved existing functional phases for config/auth/component/bug/template/
  query/attachment/skills/schema/envelope; green make functional-test-all against stock
  bz50/bz52/bz53, including credentialless paths, component refusal and added external-bug capability
  refusal. Account separately for make functional-compare-rhbz, whose existing catalogue
  exercises successful external-bug and component mutations.
- Mode: task-test-not-applicable explanatory documentation and version-example prose have no
  standalone behavioral test; real schema/envelope and packaged-skill checks verify the
  compiled artifacts. Do not snapshot prose.

## Assembly and delivery

BASE_BRANCH main; pinned base a98f02bfbb0804296de928165145d597b0e5dba3.
Run make check-commit, make lint, make skills-test; retain original background handles.
Run make functional-test-all with dispatcher-coordinated private VM/image identities.
Coordinate make functional-compare-rhbz separately; record a concrete prerequisite/blocker
if this existing live extension arm cannot run, without crediting stock runs for it.
Use red observations as the bite proof; if adding a later independent regression test,
deliberately break its behavior, observe failure and restore.
Review architecture/code/tests/performance and preserve bounded branch-review budget.
Archive this full reviewed plan into private .agent/sdd, then delete this newly created
plan after Forge and before first branch review; check no dangling plan links.
Retain spec and private phase ledger, run independent branch/security reviews, simplify
without adding scope, then create and verify a green PR for handoff only. No merge.
Deferrals and open findings: none at authoring.

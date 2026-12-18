# Compound bug recovery results
Goal: publish successful bug IDs and failed follow-ups with exit 11 for issue #1368.
Architecture: commands retain write ownership; output/resource types serialize recovery bodies.
Reuse compound create for clone; add corresponding update result without changing success paths.
Tech stack: existing Rust, serde, wiremock, Bash functional harness and MariaDB fixtures.
Expected implementation size: 550–750 changed lines (M) — two command branches, output/schema,
cross-format dispatch tests, real-write fixtures, pinned references and their harness assertions.
The initial 180–350 estimate undercounted required tests and version references. The implemented
diff is 616 added/deleted lines excluding design: dispatch tests contribute 173, the functional
phase contributes 179 including its required formatting, and the remaining 264 cover the two
branches, serializer/schema, unit/drift tests, documentation and direct references/harness checks.
This is an estimate correction within the approved criteria, including Decision 80's three-line
harness repair. No new behavior or ownership is proposed. The fixed design denominator stays 250.

## Global Constraints
Rust 1.89.0 MSRV. No new dependencies, flags, persistence formats, or runtime threading.
Preserve declared release targets: x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc, aarch64-pc-windows-msvc.
Use Writers, sibling tests, existing client policy and JSON envelope version 4.0.3.

## File map
- src/commands/bug/clone.rs and clone_tests.rs: capture supplementary comment failure and emit
  existing compound create body; retain source resolution, dry run, no-comment and success.
- src/commands/bug/update/execute.rs and execute_tests.rs: replace only single-update early
  return after successful update with structured compound update output and exit 11.
- src/output/resources/bug.rs and bug_tests.rs: own CompoundUpdateResult and serialization tests.
- schemas/compound-update-result.json (new), schemas/compound-create-result.json,
  src/commands/schema.rs and schema_tests.rs: own publication, description and drift assertions.
- tests/integration.rs: exercise CLI dispatch across the two recovery contracts.
- tests/functional/phases/10-bug-clone.sh: real partial-write fixtures and readback of both paths.
  Decision 86 reuses unchanged tests/functional/retry-status-proxy.py and existing
  stop_fixture_process for update's controlled failed lookup; no helper file changes.
- tools/functional-phase-tests.sh: two skip-total assertions and their comment only, approved
  by Decision 80. Its no-BUG3 fixture must account for four added phase10 skip results.
- docs/bzr-cli.md: describe recovery payload, exit 11 and published update schema.
- src/output/mod.rs: SCHEMA_VERSION=4.0.3 per operator Decision 77; direct pinned reference
  updates in src/commands/schema_tests.rs, functional phases 08-bugs.sh,
  08e-bugs-restricted-access.sh, 18a-json-envelope.sh, 18d-dependency-analysis.sh,
  README.md, docs/bzr-cli.md, content/skills/bzr-reference/reference/commands.md and
  content/skills/bzr-reference/reference/json-recipes.md. Preserve the historical 4.0.2 --web note.
No move, obsolete path or compatibility shim is required; extend the current owners directly.

## Task 1 — Structured single-update recovery
Interfaces: existing update_single(client: &BugzillaClient, id: u64, params: &UpdateBugParams,
format: OutputFormat, w: &mut Writers<'_>) -> Result<()> stays async/private. New output
CompoundUpdateResult::new(id: u64, failed: Vec<SubStepFailure>) -> Self; no later task consumes it.
Verification:
- Mode: focused-test. execute_tests.rs single_update_tag_lookup_failure regression plus
  single_update_tag_write_failure cases for JSON/NDJSON/table. Red: lookup error is NotFound
  rather than BatchPartialFailure and no successful ID/failed body. Confirm exactly one
  primary PUT; no tag call after empty lookup. Command: make test-one T=single_update_tag.
- Mode: focused-test. schema_tests.rs compound_update_result_schema validates serialized type
  and rejects missing id/error, wrong types, unknown step and empty failed. Red: absent type/schema or
  malformed schema accepts a negative sample. Command: make test-one T=compound_update_result.
- Mode: focused-test. tests/integration.rs compound_update_recovery dispatches JSON and NDJSON,
  captures stdout/stderr, asserts exit_code()==11 and one primary PUT; separate primary failure
  and full success cases. Red: no recovery body/inner exit. Command:
  make test-one T=compound_update_recovery.
- Mode: task-test-not-applicable. CLI guide wording is human prose with no executable consumer;
  validate behavior through the tests above, not prose search assertions.
Steps:
1. Extend the regression cases and run their focused commands, recording expected red outcomes.
2. Add Serialize-derived, non_exhaustive output struct with fields resource: ResourceKind,
   action: ActionKind, id: u64, failed: Vec<SubStepFailure>; constructor body:
```rust
Self { resource: ResourceKind::Bug, action: ActionKind::Updated, id, failed }
```
3. Import CompoundUpdateResult and SubStepFailure into execute.rs. Replace return Err(e) only
   inside update_single's post-update apply_comment_tags error branch, after its existing warning:
```rust
write_result(
    &CompoundUpdateResult::new(id, vec![SubStepFailure::comment_tags(e.to_string())]),
    &format!("Updated bug #{id}{}", comment_suffix(params.comment.is_some())),
    format,
    w.out,
);
return ensure_batch_complete(1, 1);
```
4. Publish compound-update-result using the existing schema body conventions: object, closed,
   required resource/action/id/failed; resource enum [bug], action enum [updated], id integer
   minimum0; failed array with minItems1 of closed objects with required step/error, step enum [comment_tags],
   error string. Register sorted after compound-create-result with include_str. Add schema
   samples and negative mutations. Set SCHEMA_VERSION to "4.0.3" in src/output/mod.rs and
   update directly pinned assertions/examples in the approved file map. Preserve historical
   4.0.2 --web compatibility wording. Document partial update body and exit11 in CLI guide.
   Run make test-one T=schema and make skills-test; the schema constant assertion first
   expects4.0.3 against unchanged4.0.2 to prove red, then passes after implementation.
5. Run focused green commands and existing single_update tests, cargo fmt -- --check and
   make clippy. Commit fix(bug): report committed updates when comment tagging fails.

## Task 2 — Structured clone recovery and real-write proof
Interfaces: existing clone handle(args: &CloneArgs, ctx: &CommandContext, w: &mut Writers<'_>)
-> Result<()> remains async. Reuse confirmed CompoundCreateResult::new(id, Vec<SubStepFailure>),
SubStepFailure::comment(error), write_result and ensure_batch_complete; no new public API.
Private write_clone_result(source_id: u64, new_id: u64, failures: Vec<SubStepFailure>,
format: OutputFormat, w: &mut Writers<'_>) -> Result<()> owns the final output branches,
keeping the existing handle within the project's 100-line limit.
Verification:
- Mode: focused-test. clone_tests.rs existing comment-failure test gains failed step/error and
  stream assertions, plus JSON/NDJSON/table and primary/full-success cases. Red: failed field
  absent; assert one create and one supplementary POST. Command: make test-one T=bug_clone.
- Mode: focused-test. tests/integration.rs compound_clone_recovery dispatches clone with
  failing comment, primary failure and full success; assert recovery shape and exactly one
  primary create. Command: make test-one T=compound_clone_recovery.
- Mode: focused-test. phase10 new semantic IDs compound-update-tag-failure-preserves-write and
  compound-clone-comment-failure-preserves-write run on real containers. Red: failed body
  missing/update inner exit. After VM grant use make functional-test-bz53, then
  make functional-test-bz50, then make functional-test-bz52, one at a time with step 3's
  matching candidate/image verification and confirmed removal between versions.
- Mode: focused-test. tools/functional-phase-tests.sh checks phase isolation and absent-fixture
  accounting. Red observed at the old SKIPPED:7 assertion after four added checks; expected total
  is now11. Command: bash tools/functional-phase-tests.sh. Preserve two PASS and the existing
  failure-count assertions; only the two skip totals and comment change under Decision 80.
Steps:
1. Add/extend clone regression and dispatch cases, record expected red from absent failed body.
2. Import CompoundCreateResult and SubStepFailure into clone.rs. Replace comment_failed bool
   with Vec<SubStepFailure>; in existing comment error branch push comment(e.to_string()) after
   the unchanged warning. Finish handle with
   write_clone_result(source.id, new_id, failures, format, w). In that private helper:
```rust
let message = format!("Cloned bug #{source_id} → #{new_id}");
if !failures.is_empty() {
    let failed_count = failures.len();
    write_result(&CompoundCreateResult::new(new_id, failures),
        &message, format, w.out);
    return crate::commands::runtime::mutation::ensure_batch_complete(1, failed_count);
}
write_result(&ActionResult::created(new_id, ResourceKind::Bug),
    &message, format, w.out);
Ok(())
```
3. Update compound-create schema/type documentation to include clone. Keep its serialized shape.
   Extend phase10: give the update a unique whiteboard/comment and valid tag q1368. Launch
   unchanged retry-status-proxy.py with upstream BZ_URL, method GET, exact path
   /rest/bug/<BUG3>/comment and owned port/count files under FUNC_CONFIG_DIR. Follow phase17c's
   bounded plain-port readiness loop (50 checks,0.1s, stop if child dies). Use an inline REST
   server URL at that loopback port, fixture-key environment source and --retry 0. The helper
   forwards the primary PUT, then returns429 after the successful targeted lookup. Assert11,
   ID/step/error containing429, stderr warning and counts-file exact [200]. Stop and reap the
   owned proxy through stop_fixture_process before direct-server readback; chain phase_cleanup
   in the early-exit trap and restore the phase trap afterward. Read the field and exactly one
   marked comment from the real server; do not assert absent tags, since5.3 may honor the
   primary tag hint. Keep the existing test IDs, four-check count and live schema proof.
   First real bz53 red (exit4/API127 on old invalid-tag fixture) supplies the failure evidence;
   rerun bz53 first, then bz50 and bz52 sequentially using explicit rebuilt BZR_BIN and the
   approved image IDs, verifying deployed identities and removal before the next version.
   This is validation-only under Decision 86; do not change production tag serialization.
   For clone, use run_bugzilla_sql_file to create a named temporary
   BEFORE INSERT trigger on longdescs rejecting only NEW.thetext equal to the exact expected
   Cloned from bug #<source ID> text using SIGNAL SQLSTATE '45000'. Clone still creates normally;
   pass a unique --summary marker; assert11, ID/step/error and warning, then query that exact
   summary and assert the matching ID list equals the one reported ID. Read bug and comments
   to prove the created bug persists,
   explicit description persisted once and absent back-reference. Drop the trigger through an
   EXIT cleanup trap and explicitly after the probe, propagating cleanup failures.
   Run full-success controls after
   cleanup. Preserve harness-owned cleanup and remove only owned temporary fixture files.
4. Update the two harness skip totals7→11 and their comment; run the focused harness guard
   and make lint, requiring green before commit. Update CLI clone recovery text; run focused
   tests green and cargo fmt -- --check, make clippy;
   commit fix(bug): publish failed clone back-reference steps.

## Integration and delivery
Run assembled make check-commit, make lint and make skills-test; final mandatory pre-push hook
owns final full local tests. Functional matrix waits for campaign VM grant and must pass before
opening a PR. Do not overlap gates or retry a yielded command; retain the original handle.
Each shell exports assigned TMPDIR, CONTAINER_HOST and GH_HOST and prepends private shfmt3.14.1.
Record focused red/green evidence per contract; schema mutation tests must reject bad samples.
Fixtures clean up their SQL trigger even after failure. Rollback is git revert of logical commits;
there is no persisted migration. Whole design review and scope audit precede implementation.
Branch review covers exact candidate HEAD; no merge or cleanup at the MERGE-READY handoff.

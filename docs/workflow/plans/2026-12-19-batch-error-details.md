# Batch failure error identity implementation — #1372

Base: main, 41abe8e8a0f9c71685588cc941b5c4913147faeb.
Branch: feat/batch-error-details-1372.
Scope: https://github.com/randomparity/bzr/issues/1372#issuecomment-7876091020.
Spec: ../specs/2026-12-19-batch-error-details-design.md.
Expected implementation size: 250–650 changed lines across the file map below.
Fixed design denominator: 1000 (L), live #1372 assessment at BatchFailure ownership and producers.
Review depth iterating; design bounded independent. No deferrals.

## File map and retained owners

- New `src/output/resources/batch_error.rs` and sibling tests own shared identity extraction;
  `resources/mod.rs` declares it. Resource output types remain in bug.rs/attachment.rs.
- `src/output/resources/bug.rs` adds optional flattened pair to BatchFailure/CreateFailure/
  BugViewFailure; adds a nonserialized optional carrier to SubStepFailure. Existing constructors
  initialize None. Attachment UploadFailure gains the same optional pair, None for not_attempted.
- `src/commands/bug/update/execute.rs`, `bug/update_json.rs`, `bug/view.rs` and
  `attachment/upload.rs` capture typed
  identity before error ownership ends. `bug/compound.rs` captures sub-step identity;
  `bug/create_json.rs` transfers it to batch failures and captures ordinary create failures.
  Direct sibling tests and `src/commands/schema_tests.rs` cover the corresponding boundaries.
- `schemas/{batch-result,batch-create-result,multi-bug-view,attachment-upload-batch-result}.json`
  add the optional pair without changing old required fields. `src/output/mod.rs` bumps to4.0.5.
- `tests/functional/phases/` extends existing update/view/upload/JSON-create proof and updates
  exact current version pins in08-bugs,08e-bugs-restricted-access,18a-json-envelope,
  18d-dependency-analysis; extend08d mixed-result identity proof. Existing harness entry points/order remain.
- README.md, docs/bzr-cli.md and content/skills/bzr-reference/reference/{commands,json-recipes}.md
  update current output examples and explain the item fields. Historical records are untouched.
- No ownership move, obsolete path, compatibility shim, dependency or new command is introduced.

## Task 1 — Preserve batch identity at the output boundary

### Verification inventory

- Identity serialization/omission. Mode: focused-test. Add tests named `batch_error_details_` in
  output sibling tests and producer siblings. Expected red: typed failures omit expected keys.
  Green command `make test-one T=batch_error_details_`.
- Compound-to-batch transfer and unchanged single output. Mode: focused-test. The focused
  create_json cases cover direct create and comment failures; the output carrier case guards
  unchanged single output. Phase 08c-bugs-create-fields covers attachment and initial-comment
  tagging failures against a real server, retaining landed IDs.
  Expected red: typed substeps lose the pair; a controlled exposed carrier changes single output.
  Green commands: `make test-one T=batch_error_details_` and coordinated functional arms below.
- Mixed producer outcomes, aliases/projection, privacy stop and original exits. Mode: focused-test.
  Extend existing producer tests; add prefixed assertions for all four families and not_attempted.
  Include update_json direct/tag errors and a stale expect_unchanged_since collision: item exit14,
  batch exit11, zero writes.
  Expected red: pair missing while old correlation/exit assertions pass.
  Green command `make test-one T=batch_error_details_`, then the affected producer substrings.
- Schema compatibility and malformed-pair rejection. Mode: focused-test. Add `batch_error_details_`
  cases to schema_tests using schema_accepts/assert_conforms already defined there. Old shapes
  accepted; pair accepted; missing partner, null/wrong types/out-of-range exits/unknown keys
  rejected. An untyped not_attempted upload item stays valid; adding the pair must be rejected.
  Expected red: new valid pair rejected by the old schema, or a skipped target accepts identity.
  Green command `make test-one T=batch_error_details_`.
- Live JSON for four families and credentialless JSON/NDJSON view. Mode: focused-test. Phases 08,
  08c, 08d, 08i and 16 assert item identity and unchanged exit/step/correlation. Only phase 08
  checks the new pair on bare NDJSON stdout; progress NDJSON is a separate stderr stream.
  The shared-serialization contract goes red in focused tests before implementation; live arms
  establish real-server conformance.
  Green commands: coordinated `make functional-test-bz50`, `make functional-test-bz52` and
  `make functional-test-bz53`. A schema-only review correction gets a fresh exact-head default
  arm; earlier transport results remain attributed to their original commit.
- Embedded reference/current-version packaging. Mode: focused-test. Existing version assertion
  and `make skills-test` validate the changed installed payload. Expected red: version assertion
  requests4.0.5 while source reports4.0.4; green after version and reader updates.
- Human explanation/design companions. Mode: task-test-not-applicable. These passages have no
  executable wording contract; review their accuracy against source and the real output.

### Steps

1. Add behavioral assertions first to existing sibling tests using wiremock fixtures and CapturedIo;
   run the prefixed focused tests and record actual red assertions before implementation. Keep
   compile failures distinct from behavioral red. Do not change unrelated tests.
2. Define `BatchErrorDetails` deriving Debug/Serialize with nonoptional `error_type: &'static str`
   and `exit_code: i32`; `From<&BzrError>` copies its confirmed existing methods. Add no error
   text, raw variant map or fallback classification. Register the internal resource module.
3. Add `details: Option<BatchErrorDetails>` to the four batch failure types with serde flatten;
   initialize None in their existing constructors. Provide small typed attachment helpers or
   assign the pair directly at producers; retain string-only construction for unavailable evidence.
   BugViewFailure literals in direct readers/tests must initialize the field explicitly.
4. Add `details` to SubStepFailure with serde(skip), initialize None, then attach typed details in
   compound::run_sub_steps at its three error branches. Keep clone and single-update paths
   behavior unchanged. JSON create must move sub.details to CreateFailure together with existing
   sub.step/sub.file/sub.error. No serializer should expose the carrier on single compound output.
5. Capture typed pairs in positional and JSON-array batch update (update/comment_tags),
   update_json::preflight_expect_unchanged_since errors, view permissive get_bug error,
   upload (upload/comment_private) and direct JSON create error branches. Preserve existing
   e.to_string() Display formatting; do not parse prose or attach the blocking error to skipped
   upload targets. Do not alter loop order, progress, confirmation, counts, output writers or exit.
6. Extend each named schema failure item's properties with string error_type and integer exit_code
   bounded1..16. Require mutual presence with two reciprocal allOf/if/then rules using required on both
   sides (the existing checker supports these keywords). When upload identity is present, step
   may be absent or comment_private; not_attempted must omit identity. Leave legacy required
   fields and additionalProperties unchanged. Validate old, typed, unavailable and invalid forms; run
   `make test-one T=every_schema_is_wellformed_and_named_draft_2020_12`.
7. Change current version constant and exact readers to4.0.5; extend functional phases and current
   user/reference docs within the file map. Regenerate embedded skills through cargo build via
   make skills-test. Preserve historical version mentions and existing stdout/stderr split.
8. Re-run focused prefixed tests, affected producer regression tests, then make check-commit and
   make lint before committing. Run make skills-test for the modified embedded references.
   Request coordinated real-container execution before invoking functional tests; no VM is
   authorized until transferred. Record exact binary/source identity and actual exercised phases.
9. Review diff complexity/naming. Commit logical implementation after green gates as
   `feat(output): preserve typed identity in batch failures`. Independent whole-branch review,
   defensive static security conformance where triggered, simplification and verified delivery
   follow quest; do not merge. If behavior changes after review, exact-head review is renewed.

## Operational evidence and recovery

Fresh base guardrail make check-commit + make lint passed226seconds after make setup in isolated
worktree; no reusable prior baseline adopted. Branch setup uses make setup; precommit hooks run
fmt/clippy/layout/functional IDs and prepush runs make test on the clean pushed candidate.
Full gates are sequential under the campaign reservation. Focused checks select behavior rather
than rebuilding unrelated suites. A red gate follows quest diagnosis rules; no blind rerun.
Roll back this feature by reverting its authored commits; no migration or persisted state change.
Leave branch/worktree for author handoff; issue claim remains managed by quest delivery.

# Consistent command validation fields (#1371)

Goal: emit existing structured field metadata for uniquely attributable command input failures.
Architecture: retain each command/shared validator as validation owner and use existing
`BzrError::input_field`; existing dispatch serialization publishes the metadata. No new layer.
Stack: Rust, Tokio, serde_json, existing test_helpers and wiremock; Bash functional harness.
Expected implementation size: 500–1100 changed lines (L) — local conversions plus validator, envelope and functional regression coverage

## Global Constraints

Rust/Cargo 1.89.0; current-thread Tokio runtime; no dependency or toolchain changes.
Preserve established field names, human messages, exit codes, categories and schema.
New attribution omits rejected values; explicit JSON members use exact keys.
Support declared release targets x86_64, arm64, ppc64le and s390x; add no host assumptions.
Do not edit tests/functional/phases/08b-bugs-paging.sh or #1390 transport, fixtures or images.

Authority: [WORK:SCOPE](https://github.com/randomparity/bzr/issues/1371#issuecomment-7869050334)
and [design](../specs/2026-12-19-validation-error-fields-design.md).

## File and ownership map

No files move or change ownership. These existing validators retain their responsibilities:

- src/lib.rs and src/lib_tests.rs: unsupported --dry-run validation in the direct dispatcher;
  keep early rejection, exit 7 and text. Keep server-selector pair conflict unassigned.
- src/commands/bug/view.rs: permissive validation; sibling view_tests.rs.
- src/commands/bug/create.rs: required fields, comment tags and comment body; create_tests.rs.
- src/commands/bug/verbs.rs and external_bug.rs: status and text validation; matching siblings.
- src/commands/component/update.rs: empty named update fields; update_tests.rs.
- src/commands/bug/update/payload.rs, validate.rs and execute.rs: lists and alias arity; matching siblings.
- src/commands/bug/create_json.rs and update_json.rs: explicit JSON member/array checks;
  create_json_tests.rs and update_json_tests.rs.
- src/commands/runtime/input/from_json.rs: common JSON source shape and required members;
  from_json_tests.rs. Existing callers retain signatures.
- src/commands/runtime/shared/body_source.rs: file-input flag validation and context-sensitive
  comment source validation; body_source_tests.rs. Keep source conflicts unassigned.
- src/commands/runtime/input/extra_fields.rs: audit existing field policy; retain existing values.
- src/commands/runtime/input/url_parser.rs: inspect caller context before source attribution;
  url_parser_tests.rs. Retain existing URL redaction behavior.
- src/commands/runtime/search/fields.rs and paging.rs: inspect uniquely attributable flags;
  sibling tests; preserve cross-input arithmetic errors and #1390-owned behavior.
- src/commands/template/mod.rs, save.rs and update.rs; src/commands/query/update.rs:
  invalid clear/source validation; matching siblings.
- src/commands/auth.rs, config/set_server.rs, config/import_bugzillarc.rs,
  config/migrate.rs, skills.rs, schema.rs, attachment/mod.rs, bug/search.rs:
  inspect explicit-input validation and convert only where one named flag/member is at fault;
  matching siblings. Environment/editor/process and multi-source failures stay generic.
- tests/integration.rs:
  executable machine-envelope coverage using existing integration conventions.
- tests/functional/phases/17b-arg-validation.sh: extend real CLI coverage with the
  existing harness; check semantic IDs before selecting new identifiers.

Read the mapped files and direct callers before each conversion; non-converted errors retain
their existing contract. Record the full classified command-validation inventory in private
progress notes for final review; it is evidence, not a new runtime registry.

## Task 1: attribute command validators and verify local contracts

Interfaces (confirmed in src/error.rs):
`BzrError::input(message: String) -> Self`;
`BzrError::input_field(message: String, field: impl Into<String>, value: Option<String>) -> Self`;
`BzrError::structured_detail(&self) -> serde_json::Map<String, serde_json::Value>`;
`BzrError::exit_code(&self) -> i32`.
Consume current command arguments; produce the same InputValidation with optional field.
Callers and output formatter require no signature or behavior migration.

Verification inventory:

- Mode: focused-test. Equivalent validators expose the same field: sibling tests for bug view
  and comment list; expected red is absent `field` for bug view; command
  `make test-one T=validation_field` exits zero after conversion.
- Mode: focused-test. Named CLI/JSON member attribution with no added value: table-driven
  sibling validation_field cases for each converted validator, including empty/whitespace,
  invalid status, missing fields, invalid source shape and explicit JSON member checks;
  expected red is missing field; `make test-one T=validation_field` exits zero after conversion.
- Mode: focused-test. Ambiguous conflicts and no-change paths stay unassigned: sibling
  validation_field negative cases for dupe/status conflict, JSON positional-ID alternatives,
  no-change and mixed projection; same focused command stays green. These are compatibility
  controls accompanying positive tests, not a substitute for failing positive evidence.

Steps:

1. Write tests in the listed sibling files using existing test fixtures. Prepare the real-binary
   integration matrix in tests/integration.rs now, using CARGO_BIN_EXE_bzr and its direct
   subprocess pattern. Supply usable mock connectivity for bug view, which connects before
   permissive validation; use pre-connect validators for credentialless cases. Run this matrix
   red with the local tests before conversions, retaining missing-field failures. Assert complete
   structured detail (field present/value absent), input category and unchanged exit code;
   retain exact existing message assertions where provided. Sensitive cases use synthetic
   body/key/URL sentinels, never actual credentials. Execute focused cases before changing
   production code and retain expected missing-field failures.
2. At unambiguous sites whose owner retains the responsible source, replace the constructor.
   Where source was consumed, retain explicit body choice before materialization; fallback
   body errors stay generic. Where merged scalar/list data lost origin, remap newly added
   field metadata at the JSON boundary using existing CLI override arguments. Include alias,
   comment, comment_file and expect_unchanged_since, covering returned apply_checked errors
   as well as draft-building errors. Search callers use --from-url for imported source, the
   explicit flag for its override, and no field for a saved-only setting; use existing args
   before consumption or adjust returned new metadata. Do not parse English messages.
   Add paired explicit/fallback body, JSON/scalar-overlay, URL/CLI-override and saved-only tests.
   Preserve validation order and existing structured fields. No new public type is needed. The complete replacement
   expression is `BzrError::input_field(message, field, None)` (retain the original qualified
   type prefix, exact existing message expression and naming decision). Existing helper
   parameters supply `field` where already exact; literal flags are used at command sites.
   For newly attributed shared-list errors in JSON create/update, the JSON boundary maps
   the known list name to its exact member key only when the corresponding CLI repeatable
   override was absent. Use the existing args and InputValidation field; keep other error
   variants and already-structured fields untouched. Test JSON-only, CLI-only and overlay
   precedence for comment_tags, keywords_add/remove, cc_add/remove, groups_add/remove and
   see_also_add/remove. This needs no new public signature, model or source state.
   In bug view use `"permissive"`; explicit JSON validation uses its member key; an invalid
   JSON document uses `"--from-json"`. Missing required product/component/summary follows
   JSON-create's established logical names product/component/summary. Add no new values or message parsing.
3. Execute `make test-one T=validation_field`, then affected existing sibling suites with
   `make test-one T=<module-name>` using actual module names. Run `cargo fmt -- --check`
   and `make clippy`. Expected exit zero, no warnings. Confirm tests bite from the original
   red run; restore after any deliberate mutation. Review diff before committing.

Acceptance: converted validators identify the precise source; equivalent names match; ambiguous
errors, messages/exits/categories and existing structured values remain unchanged.
Rollback: revert the logical commit, preserving separate design history; tests own tempfiles.

## Task 2: prove serialized and functional behavior

Interfaces: existing CLI `--output json|ndjson`; integration CARGO_BIN_EXE_bzr subprocess conventions;
existing functional harness bzr invocation/assertion functions as discovered in adjacent phases.
No new production interface. Consume Task1's metadata and verify actual stderr envelopes.

Verification inventory:

- Mode: focused-test. Integration validation_field_machine_formats runs both formats for
  permissive/required/empty/JSON-member failures and ambiguity controls; expected original
  red is missing field in the parsed envelope; `make test-one T=validation_field` exits zero.
- Mode: focused-test. Integration sensitive inputs produce no new error.value and unchanged
  exit/message behavior; same command, original red from missing expected field.
- Mode: focused-test. New functional phase asserts these representative envelopes and
  credentialless pre-network behavior against the actual binary in real Bugzilla harness;
  `make functional-test` exits zero. Equivalent sibling permissive commands must agree.

Steps:

1. Follow existing integration test layout in tests/integration.rs using its real-binary
   subprocess pattern and isolated temporary config. Write concrete synthetic invocations
   after inspecting clap definitions, parse stderr into serde_json::Value, and compare field,
   missing value, message and input exit. Reuse Task1's original red evidence and run green.
2. Extend functional coverage in the existing argument-validation phase, reusing the harness's supported
   assertion and invocation helpers after reading them. JSON and ndjson each parse as one
   envelope. Test configured and credentialless contexts without changing fixtures/images.
   Run `make check-functional-test-ids`, shellcheck and shfmt on the changed script.
3. Run `make check-commit` and `make lint` sequentially under the root's reservation; expected
   zero exits and warnings. Run `make functional-test` with root-coordinated private images;
   do not initiate a VM. If unavailable, verify using the operator tool and report exact limit.
4. Review final diff for naming, complexity, policy and unwanted values; commit each logical
   fix only after green applicable checks. Mandatory pre-push `make test` verifies the exact
   pushed candidate. No duplicated full rerun without new changes or an uncovered obligation.

Acceptance: both machine formats expose matching metadata; sensitive inputs add no values;
credentialless validation paths work; actual container functional tier passes before PR.
Rollback: revert logical commits; remove only temporary files created by these tests.

# Bug body inputs implementation plan

Expected implementation size: 979 changed lines (M; measured required work).
File basis: source/CLI192, sibling/parser/schema tests83, subprocess fixture468,
registration3, functional phases/pins180, runner fixture6, docs/payload47.
The final committed Forge measurement remains separate from this planning estimate.
Fixed design denominator:250, live #1374 assessment at a77768b8 (not this estimate).
Branch `feat/bug-comment-stdin-1374`; BASE_BRANCH `main`; token `q1374-3cbaf4bd`.
Spec: `docs/workflow/specs/2026-12-21-bug-body-inputs-design.md`.
No deferrals. Repository Rust1.89/current-thread runtime/sibling tests/Writers apply.

## Task 1 — CLI and local inputs

Files: `src/cli/bug/create.rs`, `clone.rs`, their `_tests.rs` siblings;
`src/commands/bug/create.rs`, `clone.rs`, `compound.rs`, their `_tests.rs`
siblings plus `create_json.rs`, `create_json_tests.rs`,
`src/commands/runtime/shared/mod.rs` and directly required struct-literal callers.

Interfaces: consume existing shared `classify_body_source(Option<&str>,
Option<&Path>, &str, &str) -> Result<BodySource>`,
`materialize_body_source(BodySource, &str) -> Result<Option<String>>`,
`materialize_comment_body(BodySource, &str, CommentBodyRequirement)
-> Result<Option<String>>`; existing `AddCommentParams { text, is_private }`.
Produce `CreateArgs.with_comment_private: bool`,
`CloneArgs.description_file: Option<PathBuf>` and a local
`validate_stdin_sources(args: &CreateArgs, stdin_is_tty: bool,
no_input: bool) -> Result<()>` before create body reads.

Verification:
- Mode: focused-test; parser comment-source requirement/exclusivity and clone file
  support: `src/cli/bug/{create,clone}_tests.rs`, cases prefixed `body_inputs`.
  Expected red: unknown new flags or wrong ErrorKind. Green:
  `make test-one T=body_inputs`.
- Mode: focused-test; direct private-without-source rejection and stdin conflict
  predicate/no-input/TTY boundaries: command sibling cases prefixed `body_inputs`.
  Expected red: accepted missing body or wrong stdin predicate. Green
  `make test-one T=body_inputs`.

Implementation:
1. Add optional mutually exclusive comment-source group using clap ArgGroup and
   require it from `--with-comment-private`, conflicting with `from_json`.
   Add clone file source mutually exclusive with description. Update help/examples
   to preserve literal inline dashes and explain file dash behavior.
2. In create, replace the field-json-only conflict call with its local full
   consumer check. Build the five explicit booleans plus the implicit predicate
   from the spec; remember the first true source, error on a second with both names
   and explicit-description/file remedy. Call before JSON delegation/body reads.
3. Re-export BodySource crate-privately from the existing shared helper export;
   remove its obsolete test-only import. Preserve literal comment input by
   classifying inline as None for file/stdin
   resolution, and wrapping an actual inline value as BodySource::Literal. Use
   shared `materialize_comment_body(..., "--with-comment-file", Optional)`;
   validate private-without-source for direct command callers with input_field.
   Return `AddCommentParams { text, is_private: args.with_comment_private }`.
4. Clone classifies only the file with inline None, validates direct-call conflicting
   sources, materializes it before connect, then chooses file value or literal
   inline value. Pass chosen Option<&str> to existing resolve_source_description.
5. Add optional private-only boolean `comment_private: Option<bool>` to
   CompoundDryRunChanges, omitted on None; populate Some(true) only for a private
   plan comment. Existing public previews remain byte-shape compatible.
6. Give CompoundPlan a bounded `validate_extra_fields(&ExtraBugFields) -> Result<()>`
   method rejecting `comment_private` only when comment.is_some(), using input_field
   exit7 and --field. Call for flag plan and JSON take_plan before writes/previews,
   including every batch entry. Add public-true/private-false extra-key tests for
   flag and JSON modes. No rejection is introduced without a follow-up comment.
7. Compute existing explicit_description once in create_json::handle; pass resolved
   Option<&str> to overlay_cli, replacing its per-entry I/O. Change overlay_cli to
   return JsonCreateBug directly if its last fallible operation disappears. Update
   its direct tests. Cover stdin/file/empty/omitted overrides for multiple entries.
8. Add false/None to directly affected test constructors. Add focused tests first,
   capture intended red, implement, run green and `cargo fmt -- --check`.

Tasks 1–3 form one atomic implementation commit: preview behavior and schema4.0.6
constant, matching assertion, live functional pins and examples land together.
Acceptance: spec behavior succeeds; invalid local inputs cannot issue mutation;
no new dependency or runtime/thread assumption. Run `make check-commit` and
`make lint` before the logical implementation commit.

## Task 2 — subprocess and functional evidence

Files: new `tests/integration/bug_input_sources.rs`, registration in
`tests/integration.rs`; `tests/functional/phases/08c-bugs-create-fields.sh`,
`tests/functional/phases/10-bug-clone.sh`; only the explanatory comment and both
skip-summary assertions in `tools/functional-phase-tests.sh`.
Interfaces: existing tokio process command, wiremock setup_isolated_env,
CARGO_BIN_EXE_bzr, fixture config path; existing functional run_bzr/run_bzr_raw,
BZR_EXIT/BZR_STDOUT and synthetic admin/public servers.

Verification:
- Mode: focused-test; stdin bodies/privacy, clone overrides, JSON batch uniformity,
  reserved-key rejection and pre-read conflict no-write behavior:
  subprocess cases `body_inputs_process_*`; for body reads send bytes and close
  input; for conflict cases keep the detached writer open through bounded child
  completion so a misplaced read times out, then close it. Expected red: file '-'
  is opened or clone flag is
  unknown, wrong privacy/body or an unexpected request. Green
  `make test-one T=body_inputs_process`.
- Mode: focused-test; real server body storage/privacy and no-write validation:
  phase08c/10 stable IDs `body-inputs-*`. Expected red: absent new flags/incorrect
  body/private visibility or a bug carrying the invalid/dry-run marker exists.
  Green `make functional-test` (full supported set preferred).

Implementation:
1. Subprocess fixture isolates HOME/config/env without mutating parent environment;
   child process stdout/stderr and request counts prove dry-run/no-write behavior.
   Cases: file/stdin comment; file/stdin clone; literal clone dash and empty file;
   whitespace comment, unreadable and nonUTF8 file/stdin; explicit/implicit stdin
   conflicts including field-json and no-input; source exclusivity before reads.
   For batch-file create test --description -, --description-file -, ordinary
   file and empty override; assert each prepared description equals the override.
2. Extend 08c with reusable local temporary input files and unique markers; redirect
   stdin to run_bzr rather than pipe (preserve its exit capture). Check private
   comment text/is_private as admin and absence as public. Confirm dry run preview
   privacy and zero matching marker bugs after rejected/dry-run invocation.
3. Extend 10 with file/stdin description readback and empty-override preview, literal inline
   dash and conflict/error/dry-run no-write checks. Clean only newly created fixtures
   with existing harness cleanup; no keyring/real credentials or server faults.
4. Keep the seven added no-source skips visible; update only the runner fixture's
   explanatory comment and both expected skip totals from11 to18 before `make lint`.

Acceptance: synthetic real-container private visibility and stdin bodies verified;
subprocess tests bite on changed implementation. Run focused tests, functional IDs,
ShellCheck through `make lint`, direct `shfmt -d -ln bash -i 2` on both touched
phase scripts (distinguish baseline formatting), then `make check-commit`; commit logical tests
with the implementation if their behavior must land atomically.

## Task 3 — documentation, payload and final verification

Files: `docs/bzr-cli.md`,
`content/skills/bzr-reference/reference/commands.md`,
`content/skills/bzr-file-bug/SKILL.md`.
Also `src/output/mod.rs`, `src/commands/schema_tests.rs`, README.md,
`content/skills/bzr-reference/reference/json-recipes.md`, and schema-version pins in
functional phases 08-bugs,08e-bugs-restricted-access,18a-json-envelope,
18d-dependency-analysis (all .sh).
Interfaces: compiled help, embedded payload generated by build.rs.
Verification:
- Mode: task-test-not-applicable; prose examples describe implemented CLI behavior;
  executable parser/input cases above test those invocations. No prose snapshot.
- Mode: focused-test; embedded packaging/drift/installer/lint via `make skills-test`;
  expected red is stale/invalid skill packaging when applicable, otherwise document
  red-not-separable because prose only changes no consumer-validation rule.
- Mode: focused-test; schema version pin `mutation_schema_version` expects4.0.6;
  red current4.0.5, green `make test-one T=mutation_schema_version`. Functional
  pins are covered by mandatory `make functional-test`.
Implementation: update documented flags, command-specific literal/file dash distinction
(including the general stdin summary), explicit
separate description requirement and private example; regenerate via cargo build.
Run `make skills-test`, `make check-commit`, `make lint`, mandatory functional tier.
Record exact commits/inputs, duration and results privately. Independent whole-branch
review and defensive specified-control verification precede PR publication/CI handoff.
No merge. Branch/worktree remain for the operator. Rollback uses revert, no rewrite.

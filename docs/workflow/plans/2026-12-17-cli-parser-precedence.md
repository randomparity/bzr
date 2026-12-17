# CLI parser repair implementation plan

Branch: feat/cli-parser-precedence-1334; BASE_BRANCH: main.
Scope: https://github.com/randomparity/bzr/issues/1334#issuecomment-7808420658.
Artifact lane: full-spec; design denominator: 250 changed lines (M), live #1334 four repairs plus operator-approved private global guards.
Expected implementation size: 220–600 changed lines (M).
Estimate includes three definitions, two consumers and dispatcher, direct constructor migration,
parser matrix, command evidence, functional phases and CLI reference. No design files counted.
Mode: Cast; definitions and constructors must migrate together to compile.
Guardrails: make setup, make lint, make test, make functional-test-all.
Review depth: iterating; prior rounds 0/0. Open findings/deferrals: none.

## Task 1: Repair parser ownership and direct consumers

Files: src/main.rs, src/main_tests.rs, src/lib.rs, src/lib_tests.rs; src/cli/config.rs, src/cli/query.rs, src/cli/bug/list.rs;
src/commands/config/mod.rs, migrate.rs and direct *_tests.rs;
src/commands/query/run.rs and run_tests.rs; sibling parser tests under src/cli/.

Interfaces: consume Cli.yes: bool, Cli.server: Option<String>, CommandContext::assume_yes()
-> bool, with_server_selection(flag: Option<&str>, inferred: Option<&str>,
origin: InferredServer) -> Self. Keep the latter signature for bug/search.rs.
MigrateSpec and persisted SavedQuery stay unchanged. No downstream interface added.

### Verification inventory

Mode: focused-test — confirmation placements: cli parser regression named
parser_precedence_confirmation; before fix global yes differs from local yes.
Green: make test-one T=parser_precedence.
Mode: focused-test — query server and server-url conflicts: parser_precedence_server;
expect the current local override to bypass same-level server-url conflict before repair.
Raw clap does not enforce cross-level conflicts; binary/library guards cover those.
Green: make test-one T=parser_precedence.
Mode: focused-test — ID syntax: parser_precedence_ids, expect comma parse failure red.
Green: make test-one T=parser_precedence.
Mode: focused-test — mode conflicts and retained dates: parser_precedence_modes;
expect tag/save and structured/update conflicts accepted red.
Green: make test-one T=parser_precedence.
Mode: focused-test — migration refusal/approval uses context, existing migrate_to_keyring
suite with confirmation moved to ctx.with_assume_yes; green make test-one T=migrate_to_keyring.
Mode: focused-test — server fallback/override through command context, existing
query_run_with_server_override and saved fallback tests; green make test-one T=query_run.

Mode: focused-test — global pair across commands at private binary boundary and library dispatch:
main test global_server_selection returns ArgumentConflict/exit_code2 for split placements;
lib test global_server_selection rejects constructed Cli values on local/network commands with
exit_code7 before config I/O. Green: make test-one T=global_server_selection.
Initial binary helper evidence uses a temporary no-op Result stub to compile then observe red;
replace the stub with the guard below. Library dispatch tests fail against the current dispatch.

### Steps and exact production changes

Write the parser matrix first using Cli::try_parse_from; check success/error kinds and
parsed global values/ID vectors (not merely help snapshots). Run the four focused cases
against the unmodified source; retain failures. Positive date controls must pass.

In ConfigAction::MigrateToKeyring remove the entire local yes field and its docs/attribute.
In the config dispatcher remove yes from the destructure and call:
```rust
migrate::handle(spec, ctx, w)
```
Remove yes: bool from migrate::handle parameters; replace its initial condition with:
```rust
if !ctx.assume_yes() {
```
Keep the existing error and remaining body. Move direct test confirmations to
CommandContext::with_assume_yes and remove obsolete action-constructor arguments/fields.

Remove RunArgs.server and its docs/attribute. Remove server_override from run destructure.
Use the unchanged server-selection helper with:
```rust
let run_ctx = ctx.with_server_selection(
    None,
    saved.server.as_deref(),
    InferredServer::SavedQuery(name.clone()),
);
```
Remove server fields from direct RunArgs constructors; migrate the one override test to
CommandContext::new(Some("test"), OutputFormat::Json, None), using its existing alias.

Replace ListArgs.id attribute with:
```rust
#[arg(long, value_delimiter = ',')]
```
Change FILTER_FLAG_ARGS length from 15 to 16 and append "tag". Replace UpdateArgs.search
attribute with:
```rust
#[arg(long, conflicts_with_all = FILTER_FLAG_ARGS)]
```
In main.rs import clap::CommandFactory; immediately after Cli::parse call the private helper
and call error.exit() on Err. Define:
```rust
fn validate_global_server_selection(cli: &Cli) -> Result<(), clap::Error> {
    if cli.server.is_some() && cli.server_url.is_some() {
        return Err(Cli::command().error(
            clap::error::ErrorKind::ArgumentConflict,
            "--server cannot be used with --server-url",
        ));
    }
    Ok(())
}
```
At the start of existing ensure_dispatch_allowed in lib.rs add:
```rust
if cli.server.is_some() && cli.server_url.is_some() {
    return Err(error::BzrError::input(
        "--server cannot be used with --server-url".into(),
    ));
}
```
Keep existing dry-run check afterward. Move ensure_dispatch_allowed before context construction,
so malformed global selection cannot reach environment processing or connection setup.
Run the focused commands above. No cleanup of unrelated constructors or helper API.

## Task 2: Verify live CLI and documentation

Files: existing tests/functional/phases/01-config.sh, 08-bugs.sh, 14-queries.sh and
17b-arg-validation.sh as appropriate; docs/bzr-cli.md.
Interfaces: existing run_bzr, run_bzr_raw, test_begin/test_pass/test_fail and assertion helpers;
BUG1/BUG2, BZ_URL, test server and credentialless inline-server invocations from harness.

Mode: focused-test — run real CLI matrix for confirmation placements against missing profile,
server precedence/fallback and server-url conflict across query/local commands and split placements, ID syntax with real fixture IDs including
credentialless access, query conflicts before config access and successful date modifiers.
Green: make functional-test-all (CONTAINER_HOST supplied by operator).
Mode: task-test-not-applicable — CLI prose clarifies the restored existing behavior; no executable
consumer depends on prose wording, no prose-search test.

Use unique test IDs, isolated temporary config where needed and existing harness cleanup.
Run shellcheck/shfmt via make lint. Run make test before committing code. First full functional
run must be retained with its actual findings; diagnose any failures from current evidence.
Rollback: revert this logical fix; no migrations, real keychain writes or new dependencies.

## Completion

Compare each spec Success entry to the inventory; no uncovered contract or outstanding deferral.
Run assembled checks once. Record build result, exact reviewed head and all review dispositions.
Push/open PR only after functional green; independent whole-branch and security review then
publication and MERGE-READY handoff; no merge or cleanup.

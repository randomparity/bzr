# Implement environment server selection

Goal: expose supported environment settings and select the intended server.
Architecture: invocation context owns explicit/inferred selection plus a captured
OS-string fallback; fallible selected_server resolves that fallback lazily.
The existing connector and local consumers keep config/default/error ownership.
Tech stack: Rust, clap, Tokio, existing shell functional harness; no new dependencies.
Historical implementation size at `b0f319358dededccf7bd8139e07960a60347b7b9`:
1013 changed lines (M) — 771 tests and support, 217 other source, 25 guide lines.

That snapshot sums added plus deleted lines against main, excluding docs/adr/,
docs/workflow/specs/ and docs/workflow/plans/. Test/support paths are tests/,
*_tests.rs, src/test_helpers.rs and tools/functional-runtime-env-tests.sh.
Guides are docs/bzr-cli.md and the two embedded SKILL.md files in the file map.
The remaining changed source paths form other source. The fixed design denominator
remains M250; this measured result replaces the forecast. Later review corrections
are outside that historical measurement.

## Global Constraints

Rust/Cargo 1.89.0; current-thread Tokio runtime. No dependency or toolchain changes.
Release targets: x86_64/aarch64 Linux, powerpc64le Linux, s390x Linux,
aarch64 macOS, x86_64/aarch64 Windows. User output uses Writers. Tests use sibling
files and synthetic credentials only; no real keychain access. No ADR index edit.

Branch feat/environment-server-1375; BASE_BRANCH main at
f67485ebe19aac1353b608a649bb897598a9ddd5. Guards: make check-commit, make lint,
make skills-test, coordinated make functional-test-all. Focused: make test-one T=environment_server.
Tasks are coupled through the same selection contract and execute directly in order.

## File map

- src/commands/runtime/invocation/context.rs and context_tests.rs: extend selection
  owner; retain raw explicit/inferred getter/provenance and remove unused flag input.
- src/lib.rs: capture env once using std::env::var_os; private shared dispatch
  implementation accepts Option<OsString>. src/test_helpers.rs exposes test-only
  dispatch with the existing public dispatch signature, forwarding None.
  src/lib_tests.rs, tests/integration.rs and tests/credential_command.rs use it,
  retaining inference/default semantics without global environment mutation.
- tests/environment_server.rs: isolated dispatch capture, precedence and root help proof.
- src/commands/query/run.rs and src/commands/bug/search.rs: migrate inference callers.
- src/commands/bug/search_tests.rs: inline hostname, matching silence and default
  destination warning assertions.
- src/commands/query/mod.rs and src/lib.rs cfg(fuzzing) wrapper: migrate imports to
  parse_bugzilla_url(url_str: &str, config: &Config) -> Result<ParsedUrl>.
- src/commands/runtime/search/execution_tests.rs and src/commands/schema_tests.rs:
  migrate their in-process dispatch calls through the test-only façade.
- tests/no_input.rs and tests/integration/bug_input_sources.rs: clear ambient
  BZR_SERVER in default-dependent child builders.
- src/commands/runtime/input/url_parser.rs and url_parser_tests.rs: extract shared
  URL-to-query parsing; keep query-import destination policy in its existing entry
  point and add a search-only entry point that defers destination validation.
  Search applies context selection before lookup/warning; saved metadata remains
  inferred from hostname and trusted no-match verification remains intact.
- docs/adr/0027-inline-server-aware-url-import.md: Status qualification only; ADR0230
  governs the search-only exception approved by D183.
- src/commands/runtime/shared/connection/mod.rs and shared/mod.rs: one private
  resolved-target observer before connection, with no second configuration read.
  Search warning controls cover failed setup for inline/default/explicit/environment.
- src/commands/runtime/shared/connection/target.rs and target_tests.rs: selected
  name before credential loading, reusing name through trusted helper validation.
  Existing target_tests.rs remains regression coverage; environment cases live in
  tests/environment_server.rs and tests/credential_command.rs.
- src/commands/auth.rs: selected name before auth's config lookup; new auth cases
  in tests/environment_server.rs, with auth_tests.rs retained as regression coverage.
- src/commands/bug/update/execute.rs and sibling tests: best-effort cache lookup
  uses selected name; actual connection remains authoritative for selection failure.
- src/commands/bug/view.rs and existing view web sibling tests: inline before profile;
  named path uses fallible resolver. Existing URL/output/browser functions and
  view_tests.rs regressions retained; new inline web cases use tests/environment_server.rs.
  Reject non-HTTP(S), missing-host, query and fragment inline bases with exit 7;
  preserve valid ports/subpaths, aliases and named-profile behavior (D188–189).
  Use the parsed URL serialization (D193); cover ASCII whitespace including tab/newline,
  normalized host/default ports, installation paths and encoded alias round trips.
- src/cli/mod.rs: literal env help annotations, tested in tests/environment_server.rs;
  existing CLI siblings retain parser regression coverage.
- docs/bzr-cli.md, content/skills/bzr-reference/SKILL.md and
  content/skills/bzr-setup/SKILL.md: selection and environment guidance.
- tests/functional/run-tests.sh, tools/functional-runtime-env-tests.sh: ambient
  BZR_SERVER isolation and fixture proving explicit per-phase override.
- tests/functional/phases/08-bugs.sh: extend config/search/query/web coverage for
  named/env/inline precedence and public reads against real Bugzilla.

## Task 1: Shared selection and consumers

Interfaces: existing CommandContext::new unchanged; add crate-private
with_environment_server(self, Option<std::ffi::OsString>) -> Self and
selected_server(&self) -> Result<Option<&str>>. Consume existing Config::resolve_server,
verify_inferred_server and InlineServer. Change with_server_selection to
(&self, inferred: Option<&str>, origin: InferredServer) -> Self.
Public server() retains its explicit/inferred meaning; no persisted model changes.

Verification inventory:
- Selection matrix and malformed input: Mode: focused-test; context_tests.rs and
  tests/environment_server.rs environment_server cases; red missing method/incorrect precedence; green
  make test-one T=environment_server.
- Inferred provenance including saved None: Mode: focused-test; context_tests.rs
  environment_server_selection_preserves_provenance case; red env compares as inferred name or helper
  mapping drift passes; green make test-one T=environment_server.
- Local inline web independence and established ordering/encoding: Mode: focused-test;
  tests/environment_server.rs inline web cases; red broken profile is read or wrong
  URL emitted; green make test-one T=environment_server and make test-one T=web.
- Actual dispatch/auth/connection selection: Mode: focused-test; subprocess
  tests/environment_server.rs and tests/credential_command.rs helper case; red env
  ignored, malformed value falls through, or explicit choice loses; green
  make test-one T=environment_server.

Steps:
1. Add focused tests above, inject env fallback directly for context tests; use child
   process environment for dispatch tests to avoid global mutation. Confirm red.
2. Add environment_server: Option<OsString> initialized None. The setter stores it.
   selected_server returns self.server.as_deref() first, returns None for inline,
   then validates a nonempty captured OS string via to_str; input_field error uses
   BZR_SERVER and remedy 'unset it or use --server or --server-url'. Return None
   for absent/empty, Some(name) for valid nonempty. Config owns unknown-name errors.
3. Add the approved test-only bzr::test_helpers::dispatch façade with the existing
   dispatch signature and no env fallback; public dispatch captures var_os and both
   delegate to the same private dispatch_with_environment_server implementation.
   Update in-process callers; keep real environment proof in subprocesses.
   with_server_selection returns clone for inline, otherwise chooses self.server
   before inferred, calls with_server, and sets origin only if explicit was absent.
   Keep trusted comparisons against raw self.server rather than fallback.
4. Dispatch chains with_environment_server(environment_server), using the captured input; migrate
   both callers removing the first None. Search uses parse_bugzilla_search_url
   (url_str: &str, config: &Config) -> Result<ParsedUrl> over shared parsing, then
   applies context selection before validating the actual named/default destination
   and emitting an accurate hostname mismatch warning. Import entry point retains
   its routing/error policy. Verify matched/unmatched hosts with/without default,
   explicit/environment/inline choices, selected malformed fallback and matched
   host bypass of malformed fallback. Connection target binds selected_server()?
   once before config lookup; auth/view likewise. Cached warning returns early on
   invalid selection and otherwise looks up that selected name.
5. Local web resolution branches on inline_server before config read and reuses
   bug_web_url. Retain its map over ids and emit_web implementation unchanged.
6. Run focused commands; deliberately bypass selection or inline short-circuit,
   observe corresponding failures, restore and confirm green. Commit after guards.

## Task 2: Discoverability and functional coverage

Interfaces: existing help generation and phase run_bzr/run_bzr_raw; no new flags.

Verification inventory:
- Four visible env names and preserved override/error policy: Mode: focused-test;
  integration environment_server help/precedence cases; red missing BZR_SERVER
  or warning/precedence regression; green make test-one T=environment_server.
- Runner isolation/phase override: Mode: focused-test;
  tools/functional-runtime-env-tests.sh inherits BZR_SERVER and checks it absent
  in ordinary phase, then sets explicit override; red inherited value arrives;
  green bash tools/functional-runtime-env-tests.sh.
- Live selected routing/public reads: Mode: focused-test; phase cases for env,
  explicit named/inline overrides, saved and URL inference, unknown name and web;
  red wrong endpoint/error; green make functional-test-all under coordinated VM.
- Guides: Mode: task-test-not-applicable; human-readable precedence guidance has
  no executable consumer; inspect against implemented behavior and skills checks.

Steps:
1. Extend help/integration cases and runner fixture; observe intended red outcomes.
2. Add literal env annotations to server/output/config/timeout help without clap env
   attributes. Reconcile the root configuration paragraph and saved-query/web
   reference passages so the configured default is described as the last fallback. Extend the two embedded guides and CLI guide with precedence and
   lazy malformed/empty behavior. Preserve existing manual resolution code.
3. Add unset BZR_SERVER beside runner's existing BZR_CONFIG/BZR_NO_INPUT cleanup;
   existing default-dependent subprocess fixtures remove BZR_SERVER. Verify them
   with a synthetic ambient sentinel without process-global mutation. The runner
   fixture exports an inherited sentinel and verifies ordinary-phase absence plus
   explicit phase override. Extend existing functional phase scripts with isolated
   config fixtures using existing helpers and unique test IDs; cleanup own fixtures.
4. Run focused tests and runner fixture; prove mutations bite; regenerate embedded
   payload with cargo build before make skills-test. Run make check-commit and
   make lint sequentially, then coordinated functional suite. Commit after green.

## Completion

Review against the spec and frozen failure model. Keep test inputs synthetic,
profiles temporary and subprocess env explicit. Commit each logical fix after
checks; preserve private review artifacts and deliver reviewed green PR handoff.
Deferrals and follow-up candidates: none recorded at authoring.

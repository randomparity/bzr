# Machine-readable bug output plan
Goal: restore predictable search and web-view machine output for #1329.
Architecture: extend search persistence policy and the existing bug output owner. Migrate the
single web dispatch caller; reuse JSON-family serialization and URL encoding.
Tech stack: Rust/clap/serde, wiremock, existing shell functional harness.
Expected implementation size: 350–650 changed lines (M) — two output paths and their schema, unit, dispatch, functional and documentation companions.

## Global Constraints
Rust 1.89.0 MSRV. No new dependencies, flags, persistence formats, or runtime threading.
Preserve declared release targets: x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc, aarch64-pc-windows-msvc.
Use Writers, sibling tests, existing percent encoding and JSON envelope version 4.0.2.

## File map
- `src/commands/runtime/search/execution.rs`: keep saving/ordering; Table-only confirmation.
- `src/commands/runtime/search/execution_tests.rs`, `src/commands/bug/search_tests.rs`: save,
  list/count parsing and errors. `tests/integration.rs`: parsed CLI dispatch regressions.
- `src/commands/bug/mod.rs`, `src/commands/bug/view.rs`: migrate caller/handler format input;
  replace machine bare URL writes while retaining table opening/fallback and local resolution.
- `src/output/resources/bug.rs`, `src/output/resources/bug_tests.rs`: add URL record and writer.
- `src/commands/bug/view_tests.rs`: browser, ordering, encoding and quiet regressions.
- `schemas/bug-web-url.json`, `src/commands/schema.rs`, `src/commands/schema_tests.rs`:
  additive closed record contract, registry and positive/negative drift checks.
- `tests/functional/phases/08-bugs.sh`, `18-completion-schema.sh` and ID declarations as needed:
  real list/count saves and public web records/schema; `docs/bzr-cli.md`: resulting usage.
No files move; no generic URL abstraction. ADR index remains campaign-owned.

## Task 1 — Search stdout and save integrity
Interfaces: existing `persist_saved_query(save: Option<SearchSaveAction>,
config_path: Option<&Path>, format: OutputFormat, out: &mut dyn Write) -> Result<()>` stays.
Existing execute list/count callers keep ordering; task 2 consumes no new search interface.
Verification:
- Mode: focused-test. `search_tests.rs` case `saved_search_machine_output` parses JSON/list,
  JSON/count, NDJSON/list and NDJSON/count; asserts saved state and no confirmation. Red: extra
  document/record from baseline. Command: `make test-one T=saved_search_machine_output`.
- Mode: focused-test. `execution_tests.rs` case `saved_query_confirmation_policy` covers
  create/update Table, JSON, NDJSON, None and invalid config destination; errors propagate,
  no machine confirmation. Red: JSON confirmation nonempty. Command:
  `make test-one T=saved_query_confirmation_policy`.
- Mode: task-test-not-applicable. CLI prose: human documentation has no executable consumer.
Steps:
1. Add the named tests and run the two commands; require expected red before implementation.
2. After successful locked save, replace confirmation tail with:
```rust
if format == OutputFormat::Table {
    let verb = if is_update { "Updated" } else { "Saved" };
    write_query_saved(&name, verb, format, out);
}
Ok(())
```
3. Parse CLI dispatch output in integration tests for --from-url/--save-as with both machine
   modes and --count; confirm config contains the saved query. Include empty list and update.
4. Extend phase08 with machine list/count save checks for test/public server entries; use
   jq slurp to require exactly one JSON document, check saved-query replay and no confirmation.
5. Update CLI guide save-as paragraph, run focused checks plus fmt/clippy and commit fix.

## Task 2 — Structured web URLs
Interfaces: new `BugWebUrl { pub id: String, pub url: String }` derives Serialize in bug output;
new `write_bug_web_urls(urls: &[BugWebUrl], format: OutputFormat, out: &mut dyn Write)` uses
existing `write_json_family`. Change `handle_web(ids, ctx, format, w)` and `emit_web(urls,
format, interactive, open_fn, w)`; direct caller passes the selected format. Resolve helper
returns `Vec<BugWebUrl>` in original input order; Table loop opens/writes `record.url`.
Verification:
- Mode: focused-test. `view_tests.rs` case `web_machine_output` covers one/many original IDs,
  aliases with reserved characters, repeated IDs, JSON/NDJSON, interactive/noninteractive and
  quiet. Inject opener panic to prove no invocation. Red: bare URL parse or signature gap.
  Command: `make test-one T=web_machine_output`.
- Mode: focused-test. `schema_tests.rs` case `bug_web_url_schema` validates actual serialized
  output; rejects missing id/url, wrong types and extra properties. Red: absent schema or
  writer. Command: `make test-one T=bug_web_url_schema`.
- Mode: focused-test. `tests/integration.rs` web dispatch regression proves --json/ndjson and
  --quiet with credentialless config, one/many aliases and versioned array/individual records.
  Red: raw URL output. Command: `make test-one T=web_machine_cli`.
- Mode: task-test-not-applicable. CLI prose: human documentation has no executable consumer.
Steps:
1. Add tests above; run focused commands to establish red; migrate existing table opener tests
   to records/format without weakening assertions.
2. Add record type and writer, keeping JSON-family envelope ownership. Construct records with
   `ids.iter().map(|id| BugWebUrl { id: id.clone(), url: bug_web_url(&srv.url, id) }).collect()`.
   In emit_web, after quiet return, use this machine branch before the table browser loop:
```rust
if format.is_json_family() {
    write_bug_web_urls(urls, format, w.out);
    return;
}
```
3. Register bug-web-url between bug-update-input and classification using include_str; schema
   is an object, string id/url properties, required [id,url], additionalProperties false.
4. Extend phase08 for test/public web view JSON, NDJSON, aliases, order, quiet; phase18 publishes
   the schema and verifies closed required keys. Use semantic IDs and existing raw-output
   helpers. Add CLI guide description and schema list entry.
5. Run focused green commands, existing emit_web tests, schema registry tests and integration;
   then fmt/clippy and commit the logical fix.

## Integration and delivery
Run `make test` once after both tasks, `make lint`, and affected functional phases through
full supported-version runs after VM grant. Final mandatory pre-push hook owns final full
local tests; do not duplicate it solely for shipping. All commands export assigned TMPDIR,
CONTAINER_HOST and GH_HOST. Setup is `make setup`. No dependency or toolchain changes.
For each task prove tests bite with baseline red and green; mutations of new schema/branch
behavior may supply structural red when a compile failure alone cannot prove it.
Rollback is git revert of the relevant logical commit; fixtures use temp configs and harness
cleanup. No migration. No deferrals or follow-up candidates currently recorded.

# Multi-bug history and field filter: implementation plan

**Goal:** `bzr bug history` reads several bugs in one run and filters changes by field.

**Architecture:** the handler loops over IDs on the shared client, as `comment list`
does, using skip bookkeeping moved out of `comment list`. The client checks each
response's bug identity. A crate-private wrapper adds `bug_id` to multi-bug records.

**Stack:** existing Rust 1.89 crate; clap, serde, wiremock. No new dependency.

Expected implementation size: 1100–1200 changed lines (M) — corrected after the build from
the measured diff; the first estimate of 550–700 undercounted the test bodies, the moved
skip rule (counted as deletion and addition) and the per-bug handler changes. Scope is
unchanged.

## Global constraints

- Spec: `docs/workflow/specs/2026-12-23-bug-history-multi-id-design.md`; ADR 0255.
- `SCHEMA_VERSION` is exactly `4.0.13`. `collect.py`, its test constant and
  `recording_runner.py` stay at 4.0.12.
- Tests live in sibling `*_tests.rs` files. No `println!` in `src/`.
- Never run bare `cargo test`; use `make test-one T=<name>` while iterating.
- Do not touch `docs/adr/README.md`.

## File map

| File | Change |
|---|---|
| `src/commands/runtime/shared/multi_bug.rs`, `_tests.rs` | new, declared in `shared/mod.rs`; owns the permissive check and skip bookkeeping |
| `src/commands/comment/list.rs` | sole existing owner; migrates, private copies removed |
| `src/client/resources/bug.rs`, `_tests.rs` | identity check |
| `tools/http-diagnostics/policy.tsv` | two new diagnostic records |
| `src/types/field.rs`, `_tests.rs`, `src/types/mod.rs` | `history_field_key` |
| `src/output/resources/bug.rs`, `_tests.rs` | `BugHistoryRecord`, writer |
| `src/cli/bug/{history,mod}.rs`, `history_tests.rs`, `src/cli/mod_tests.rs` | arguments and help |
| `src/commands/bug/{history,mod}.rs`, `history_tests.rs` | filter, loop, early validation |
| `schemas/history.json`, `src/output/mod.rs`, `src/commands/schema_tests.rs` | contract |
| `docs/bzr-cli.md`, `README.md`, three skills, phases 08, 08e, 18a, 18c, 18d | companions |

`write_comment_bug_header` keeps its public path and name because the library exposes it.

## Task 1: Move the skip rule to a shared module

**Interfaces produced** (in `crate::commands::runtime::shared`):

```rust
pub(crate) fn validate_permissive(bug_ids: &[u64], permissive: bool) -> Result<()>;
pub(crate) struct PermissiveReads { /* permissive, skipped */ }
impl PermissiveReads {
    pub(crate) fn new(permissive: bool) -> Self;
    /// `Ok(None)` means the bug was skipped and reported on `err`.
    pub(crate) fn accept<T>(&mut self, bug_id: u64, read: Result<T>, err: &mut dyn Write)
        -> Result<Option<T>>;
    pub(crate) fn report(&self, total: usize, err: &mut dyn Write);
}
```

**Verification**

- `comment list` output and exits — Mode: focused-test. The existing
  `src/commands/comment/list_tests.rs` permissive and multi-ID cases are the contract;
  expected red: none, this is a behavior-preserving move. Green: `make test-one T=permissive`.
- Skip rule — Mode: focused-test. `multi_bug_tests.rs`: `accept` skips `NotFound` and API
  100/101/102, returns `Auth`, `DataIntegrity` and non-permissive errors, and escapes
  control characters. Red: module missing. Green: `make test-one T=multi_bug`.

**Steps:** write the tests; move the code from `list.rs:62-72,97-103,109-118` verbatim into
the module; call it from `list.rs`; run both commands; commit
`refactor(comment): share the multi-bug skip rule`.

## Task 2: Check history identity in the client

`HistoryBugEntry` gains `#[serde(default)] id: Option<u64>`. After the request:

```rust
let Some(row) = data.bugs.into_iter().next() else {
    return Err(BzrError::NotFound { resource: "bug", id: bug_id.to_string() });
};
match row.id {
    Some(id) if id != bug_id => Err(BzrError::DataIntegrity(format!(
        "server returned history for bug {id} when bug {bug_id} was requested"
    ))),
    _ => Ok(row.history),
}
```

**Verification**

- Identity — Mode: focused-test. `src/client/resources/bug_tests.rs`: empty `bugs` gives
  `NotFound`; id 7 for request 42 gives exit code 10; absent `id` succeeds. Red: the first
  two return `Ok`. Green: `make test-one T=get_bug_history`.
- Diagnostic policy — Mode: focused-test. Red: `make check-http-diagnostics` reports two
  unreviewed sites. Add two `get_bug_history_since` records whose rationale says they carry
  only integer bug IDs. Green: the same command.

Commit `fix(client): reject history for a different bug`.

## Task 3: Name matching

In `src/types/field.rs`, re-exported `pub(crate)` from `src/types/mod.rs`:

```rust
/// Key under which two spellings of one history field compare equal (ADR 0255).
pub(crate) fn history_field_key(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    let rest_name = match resolve_field_alias(&lower).as_ref() {
        "bug_file_loc" => "url",
        "bug_group" => "groups",
        "bug_id" => "id",
        "bug_severity" => "severity",
        "bug_status" => "status",
        "bug_type" => "type",
        other => other,
    }
    .to_string();
    resolve_bug_field(&rest_name).map_or(rest_name, |field| field.canonical().to_string())
}
```

(`resolve_bug_field(&str) -> Option<BugField>` is at `src/types/bug/fields.rs:247`.)

**Verification** — Mode: focused-test. `src/types/field_tests.rs`: every row of the spec's
name table, and each `FIELD_ALIASES` pair has equal keys. Red: function missing. Green:
`make test-one T=history_field_key`. Commit with Task 4.

## Task 4: Command, output and contract

**Consumes** Tasks 1–3. **Arguments:** `HistoryArgs { ids: Vec<u64>, since: Option<String>,
fields: Vec<String>, permissive: bool }`, with `#[arg(required = true, num_args = 1..)]` on
`ids` and `#[arg(long = "field", value_name = "NAME")]` on `fields`.

**Output** (`src/output/resources/bug.rs`):

```rust
#[derive(Debug, Serialize)]
pub(crate) struct BugHistoryRecord {
    pub(crate) bug_id: u64,
    #[serde(flatten)]
    pub(crate) record: HistoryRecord,
}
pub(crate) fn write_bug_history_json<W: Write + ?Sized>(
    records: &[BugHistoryRecord], format: OutputFormat, out: &mut W);
```

**Handler** (`src/commands/bug/history.rs`): `validate(args)` runs in `bug::execute` beside
`adjacency::validate`, calling `validate_permissive` and rejecting blank `--field` with
`BzrError::input_field(.., "field", None)`. `handle` computes the filter keys, then per ID:

1. `reads.accept(id, client.get_bug_history_since(id, since).await, w.err)?`, else continue;
2. when keys are given, retain matching changes, then entries with changes left;
3. table: header when several IDs (blank line before all but the first written), then
   `No history for bug #N.` or `write_history_table`;
4. JSON family: when entries remain, fetch comments and flatten; collect `(id, records)`.

After the loop, the JSON family writes `write_history_json` for one ID or
`write_bug_history_json` for several; then `reads.report(ids.len(), w.err)`.

**Contract:** `bug_id` in `schemas/history.json` (`integer`, `minimum: 0`, not required);
`SCHEMA_VERSION` 4.0.13 in `src/output/mod.rs`, `schema_tests.rs`, README, CLI reference,
bzr-reference files and phases 08, 08e, 18a, 18c, 18d.

**Verification**

- Parsing — Mode: focused-test. `src/cli/bug/history_tests.rs`: several IDs with repeated
  `--field`; missing ID still fails. Green: `make test-one T=history`.
- Command — Mode: focused-test. `src/commands/bug/history_tests.rs`: `9 7 9` gives records
  in that order with `bug_id`; single-ID records have exactly the six existing keys; NDJSON
  lines carry `bug_id`; aliases and custom fields filter with original names kept; a fully
  filtered bug triggers no comment request; table headers and empty bugs; permissive skip,
  all skipped, exit 7 with no request, abort on 401, 500 and wrong identity with empty
  JSON stdout. Red: does not compile, then fails. Green: `make test-one T=history`.
- Schema — Mode: focused-test. `schema_tests.rs`: `BugHistoryRecord` passes
  `assert_conforms`; the single-ID `HistoryRecord` passes `schema_accepts`. Green: `make test-one T=history_record`.
- Help, CLI reference and skill text — Mode: focused-test for flag and command drift
  (`make skills-test`); Mode: task-test-not-applicable for the explanatory wording, which no
  program reads.

Commit `feat(bug): read history for multiple bugs and filter by field`.

## Task 5: Live coverage

- Phase 08: two fresh bugs with status and severity edits; order with a duplicate; table
  headers; `--field BUG_STATUS --field assignee`; missing ID with and without
  `--permissive`; exit 7 for one ID; credentialless multi-ID read; an unchanged bug exits 0;
  an empty `bugs` answer exits 2, through a mode of `tests/functional/redhat-shape-proxy.py`.
- Phase 08e: public plus restricted bug with and without `--permissive`; all skipped.

**Verification** — Mode: focused-test. Green: `make functional-test`; the
other versions return the same history shape. Red: the phases fail against the base binary, which rejects a
second ID. Commit `test(functional): cover multi-bug history`.

## Finish

Run `make lint`, `make test`, `make skills-test` and the functional runs on the final
head. Remove this plan in the last commit. Rollback is a revert; nothing is persisted.

# Search filter normalization (#1053) implementation plan

Spec: [2026-12-08-search-filter-normalization-1053-design](../specs/2026-12-08-search-filter-normalization-1053-design.md).

**Goal:** validate and compile `SearchParams` once into `NormalizedBugSearch`, which the REST and
XML-RPC `Bug.search` adapters only serialize.

**Architecture:** a crate-private module `src/types/bug/normalized_search.rs` owns validation and
filter compilation. `BugSearch::execute` builds it once; `search_bugs_rest`, `search_bugs_hybrid`
and `XmlRpcClient::search_bugs` take `&NormalizedBugSearch`. `force_id_fields` moves into
the new module (search normalization and `get_bug` both use it), so it lands first with callers.

**Tech stack:** Rust 1.89 (MSRV, `rust-toolchain.toml`), tokio current-thread, reqwest, wiremock.

Expected implementation size: 650–800 changed lines (M) — gross (added + removed) from the file
map: new module ~130 + tests ~150; adapters ~150 removed + ~110 added; Task 1 move ~170
(85 out, 85 in); XML-RPC test call-site rewrites and deletions ~70; functional ~15. Net growth is
about +250.

## Global Constraints

- No new dependency, CLI flag, output shape, exit code, or schema.
- Unit tests live in sibling `<name>_tests.rs` files (`make check-test-layout`).
- `cargo clippy --all-targets --features test-helpers -- -D warnings` must pass; lib dead code is
  denied, so a producer lands in the same commit as its first caller.
- Run every `make test*` with `< /dev/null`. Never bare `cargo test`.
- XML-RPC must not send `order` (#1017 owns that). Quicksearch routing unchanged (#1105).
- Conventional Commits with a non-infra scope for product commits (`refactor(search): ...`).

## File map

| File | Change |
| --- | --- |
| `src/types/bug/normalized_search.rs`, `_tests.rs` | new: `force_id_fields` (moved, Task 1), `NormalizedBugSearch`, `ChartTerm`, `PositiveFilter` |
| `src/types/bug.rs` | `mod normalized_search;` + `pub(crate) use` of the three types and `force_id_fields` |
| `src/client/resources/bug.rs`, `bug_tests.rs` | REST serializer from normalized form; shared-order tests |
| `src/xmlrpc/resources/bug.rs`, `bug_tests.rs` | XML-RPC serializer from normalized form |
| `tests/functional/phases/08-bugs.sh` | `bug-list-mixed-charts-all-api-modes` |

## Task 1: Move `force_id_fields` into the new `types/bug/normalized_search.rs`

**Verification**
- Contract: `force_id_fields` behavior. Mode: focused-test. The 8 moved tests
  (`force_id_fields_*`) in `src/types/bug/normalized_search_tests.rs`. Red: with the tests moved
  and the function not yet moved, the build fails (`cannot find function force_id_fields`).
  Green: `make test-one T=force_id_fields < /dev/null` → 8 passed.

Steps:
1. Create `src/types/bug/normalized_search_tests.rs` with `use super::*;` and cut the 8
   `force_id_fields_*` tests from `src/client/resources/bug_tests.rs` (section
   `// ── force_id_fields (F1)`) into it.
2. Create `src/types/bug/normalized_search.rs` with a module doc line, `fn force_id_fields` cut
   from `src/client/resources/bug.rs` as `pub(crate)`, body and doc unchanged, and the
   `#[cfg(test)] #[path = "normalized_search_tests.rs"] mod tests;` footer.
3. In `src/types/bug.rs` add `mod normalized_search;` and
   `pub(crate) use normalized_search::force_id_fields;`; import it in
   `src/client/resources/bug.rs`'s `crate::types::bug::{...}` list.
4. `make test-one T=force_id_fields < /dev/null`; `make lint`; commit
   `refactor(search): move force_id_fields into search normalization module`.

## Task 2: Normalize once and migrate both adapters

Interfaces (consumed by Task 3 tests and later work such as #1017):

```rust
pub(crate) struct ChartTerm<'a> { pub(crate) field: &'static str, pub(crate) operator: &'static str, pub(crate) value: &'a str }
pub(crate) struct PositiveFilter<'a> { pub(crate) key: &'static str, pub(crate) values: Vec<&'a str> }
pub(crate) struct NormalizedBugSearch<'a> {
    pub(crate) positive: Vec<PositiveFilter<'a>>,
    pub(crate) charts: Vec<ChartTerm<'a>>,
    pub(crate) scalar_filters: Vec<(&'static str, &'a str)>,
    pub(crate) include_fields: String,
    pub(crate) exclude_fields: Option<String>,
    pub(crate) ids: &'a [u64],
    pub(crate) limit: Option<u32>,
    pub(crate) offset: Option<u32>,
    pub(crate) sharer_id: Option<u64>,
    pub(crate) quicksearch: Option<&'a str>,
    pub(crate) order: Option<&'a str>,
    pub(crate) raw_params: &'a [(String, String)],
    has_quicksearch: bool,        // SearchParams::has_quicksearch (typed or raw)
    has_structured_filters: bool, // SearchParams::has_structured_filters
}
impl<'a> NormalizedBugSearch<'a> {
    pub(crate) fn new(params: &'a SearchParams) -> Result<Self>;
    pub(crate) const fn has_quicksearch(&self) -> bool;
    pub(crate) const fn has_structured_filters(&self) -> bool;
}
// client: async fn search_bugs_rest(&self, search: &NormalizedBugSearch<'_>) -> Result<Vec<Bug>>
// client: pub(crate) async fn search_bugs_hybrid(&self, search: &NormalizedBugSearch<'_>, fallback_timeout: Duration)
// xmlrpc: pub async fn search_bugs(&self, search: &NormalizedBugSearch<'_>) -> Result<Vec<Bug>>
```

**Verification**
- Contract: canonical chart order, positive grouping, scalar list, field lists. Mode:
  focused-test, `src/types/bug/normalized_search_tests.rs`
  (`charts_put_explicit_match_types_before_negations`, `positive_filters_group_per_field`,
  `scalar_filters_exclude_quicksearch_and_order`, `include_fields_defaults_and_forces_id`,
  `exclude_fields_drop_id`). Red: after green, swap the `chart_terms` chain (negated first) and observe this test and `shared_chart_order_*` fail, then restore. Green:
  `make test-one T=normalized_search < /dev/null`.
- Contract: validation (explicit type + `!`, zero-word role negation, negation + raw chart).
  Mode: focused-test, same file (`rejects_negation_with_explicit_match_type`,
  `rejects_zero_word_role_negation`, `rejects_negation_with_raw_boolean_chart`), each asserting
  `BzrError::InputValidation` and the existing message text. Green: as above.
- Contract: REST, XML-RPC mode and Hybrid fallback send the same chart order; XML-RPC omits
  `order`. Mode: focused-test, `src/client/resources/bug_tests.rs`
  (`shared_chart_order_rest`, `shared_chart_order_xmlrpc_without_order`,
  `shared_chart_order_hybrid_fallback`). Red: on main XML-RPC sends `f1=bug_status`, so
  `shared_chart_order_xmlrpc_without_order` fails (mock unmatched, 0 bugs/error). Green:
  `make test-one T=shared_chart_order < /dev/null` → 3 passed.
- Contract: existing REST/XML-RPC search behavior. Mode: focused-test, existing suites. Green:
  `make test-one T=search < /dev/null`.

Steps:
1. Write `src/types/bug/normalized_search_tests.rs` and the three `shared_chart_order_*` tests
   (fixture below); confirm red.
2. Extend `src/types/bug/normalized_search.rs` (Task 1 created it):

```rust
//! Transport-neutral `Bug.search` request, validated and compiled once (#1053).
use crate::error::{BzrError, Result};
use super::fields::BUG_SEARCH_DEFAULT_FIELDS;
use super::search::{partition_filters, SearchParams, FIELD_MAPPINGS};

// structs as in Interfaces, deriving Debug (+ Clone, Copy, PartialEq, Eq for ChartTerm)

impl<'a> NormalizedBugSearch<'a> {
    pub(crate) fn new(params: &'a SearchParams) -> Result<Self> {
        validate(params)?;
        let (include, exclude) = force_id_fields(
            params.include_fields.as_deref(), params.exclude_fields.as_deref());
        Ok(Self {
            positive: positive_filters(params),
            charts: chart_terms(params),
            scalar_filters: scalar_filters(params),
            include_fields: include.unwrap_or_else(|| BUG_SEARCH_DEFAULT_FIELDS.to_owned()),
            exclude_fields: exclude,
            ids: &params.id,
            limit: params.limit,
            offset: params.offset,
            sharer_id: params.sharer_id,
            quicksearch: params.quicksearch.as_deref(),
            order: params.order.as_deref(),
            raw_params: &params.raw_params,
            has_quicksearch: params.has_quicksearch(),
            has_structured_filters: params.has_structured_filters(),
        })
    }
}
// validate: invalid_explicit_match_type → "{flag} cannot be combined with negated value
//   '{value}'; select a negating match type instead"; invalid_role_negation → "{flag} negation
//   '{value}' must contain a role substring after '!'"; has_negated_filters &&
//   has_raw_boolean_chart_params → the existing "cannot combine negated filters ..." text.
// positive_filters: FIELD_MAPPINGS without a match type, non-empty positive partition,
//   key = mapping.struct_field.
// chart_terms: explicit (match_type_for(field), every value) chained with negated
//   (partition_filters(..).1, mapping.negation_operator), both in FIELD_MAPPINGS order.
// scalar_filters: cc, alias, summary, savedsearch (saved_search), creation_time,
//   last_change_time — Some values only, in that order.
// has_negated_filters / has_raw_boolean_chart_params: moved verbatim from client bug.rs.
```

3. `src/types/bug.rs`: extend the re-export to
   `pub(crate) use normalized_search::{force_id_fields, NormalizedBugSearch};`
   (drop any name clippy reports unused).
4. REST (`src/client/resources/bug.rs`): delete the four `append_*` helpers, `append_raw_params`,
   `has_negated_filters`, `has_raw_boolean_chart_params`, `validate_role_negations`; add
   `fn rest_search_query(search: &NormalizedBugSearch<'_>) -> Vec<(String, String)>` emitting:
   each positive value as `(key, value)`; charts as `f{i}`/`o{i}`/`v{i}` from 1; scalar filters;
   `quicksearch`; `include_fields`; `exclude_fields`; `order`; `limit`; `offset`; `sharer_id`;
   each `id`; raw params verbatim. `search_bugs_rest` sends `self.http.get(self.url("bug"))
   .query(&rest_search_query(search))`, keeping the auth, label and read/non-read send choice
   (`search.raw_params.is_empty()`).
5. `BugSearch::execute`: `let search = NormalizedBugSearch::new(params)?;` first, then the existing
   debug log and warning, then `search_bugs_rest(&search)` or `search_bugs_configured(&search)`;
   remove the `SearchParams` clone. `search_bugs_configured`/`search_bugs_hybrid` take
   `&NormalizedBugSearch` and read the predicates from `search.has_quicksearch()` / `search.has_structured_filters()`.
6. XML-RPC (`src/xmlrpc/resources/bug.rs`): `search_bugs(&self, search)` keeps the quicksearch
   refusal (on `search.has_quicksearch()`), then inserts positive arrays, chart triples
   numbered from 1, scalar filters, `ids`/`limit`/`offset`/`sharer_id` as today, and
   `include_fields`/`exclude_fields` through one `field_list(list: &str) -> Value` helper (split
   on `,`, trim) that `add_field_lists_for_get` also uses. Comment: `order` is not forwarded
   here; #1017 owns it. Delete `validate_role_negations`, `add_vec_filters`, `add_field_lists`.
7. XML-RPC tests: add
   `async fn search(client: &XmlRpcClient, params: &SearchParams) -> crate::error::Result<Vec<Bug>>`
   that normalizes then calls `search_bugs`; replace `client.search_bugs(&params)` calls with
   `search(&client, &params)`; delete `add_vec_filters_increments_chart_index_per_negation`,
   `search_bugs_xmlrpc_rejects_negation_with_explicit_match_type_before_request` and
   `search_bugs_xmlrpc_rejects_zero_word_role_negation_before_request` (now pure duplicates of
   the normalized validation tests; client-level tests keep proving no request is sent). Client tests: move the `has_negated_filters_*` and
   `has_raw_boolean_chart_params_*` tests to `normalized_search_tests.rs`; update the two
   `search_bugs_hybrid(&params, …)` calls to pass `&NormalizedBugSearch::new(&params).unwrap()`.
8. Green: `make test-one T=normalized_search`, `T=shared_chart_order`, `T=search`; `make lint`;
   commit `refactor(search): normalize Bug.search filters once for REST and XML-RPC`.

Shared fixture (client `bug_tests.rs`):

```rust
fn mixed_chart_params() -> SearchParams {
    SearchParams {
        product: vec!["P".into()],
        status: vec!["!CLOSED".into()],
        whiteboard: vec!["wip".into()],
        whiteboard_type: Some(crate::types::bug::MatchType::Substring),
        order: Some("bug_id".into()),
        ..Default::default()
    }
}
const MIXED_CHARTS: [(&str, &str, &str); 2] =
    [("status_whiteboard", "substring", "wip"), ("bug_status", "notequals", "CLOSED")];
```

XML-RPC body expectation per chart `n`: `<member><name>f{n}</name><value><string>{field}</string></value></member>`
(and `o{n}`, `v{n}`), plus no `<name>order</name>`. The Hybrid test mounts REST `/rest/bug`
returning `{"bugs": []}` (matching the REST `f1`..`v2` query params) and `/xmlrpc.cgi` matching the
same members, returning `xmlrpc_bug_response(7, "found")`; `test_client_hybrid(..).search_bugs`
returns one bug.

## Task 3: Functional coverage across API modes

**Verification**
- Contract: the mixed-chart filter returns the same ids under `rest`, `xmlrpc`, `hybrid` on real
  servers. Mode: focused-test, `tests/functional/phases/08-bugs.sh`
  `bug-list-mixed-charts-all-api-modes`. Red: n/a on main (results already agree); the test
  bites if any mode drops a chart (assert fails when ids differ from `[BUG1]`). Green:
  `make functional-test < /dev/null` then `make functional-test-all < /dev/null`.

Steps:
1. After `bug-update-priority-severity-whiteboard` (BUG1 whiteboard `wip`), add:

```bash
test_begin "bug-list-mixed-charts-all-api-modes" "explicit and negated charts agree across API modes"
if [[ -n "$BUG1" && -n "$BUG2" ]]; then
    _MC_OK=1
    for _MC_API in rest xmlrpc hybrid; do
        run_bzr --api "$_MC_API" bug list --id "$BUG1" --id "$BUG2" --status '!CLOSED' \
            --whiteboard wip --status-whiteboard-type substring --fields id
        # Stop at the first failing mode: test_fail is not idempotent.
        if ! { assert_success && assert_json "[.[].id] == [$BUG1]" true; }; then
            _MC_OK=0
            break
        fi
    done
    if [[ $_MC_OK -eq 1 ]]; then test_pass; fi
    unset _MC_OK _MC_API
else test_skip "no BUG1/BUG2"; fi
```

2. `make check-shell`, `make check-functional-test-ids`, `make functional-test-all < /dev/null`;
   commit `test(search): cover mixed chart filters across API modes`.

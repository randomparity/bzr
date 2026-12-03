# Quicksearch routing implementation (#1105)

Expected implementation size: 280–580 changed lines, primarily request-boundary
and real-server tests. The final range accounts for the reviewed raw-query and
explicit-selection matrix, which exceeded the initial 460-line estimate; the
code was not compressed to meet the estimate. Fixed denominator: M = 250 changed lines from approved
#1105 scope; this estimate does not change it. Branch:
`fix/xmlrpc-quicksearch-1105`; base `main`. Full-spec, direct Cast implementation:
all tasks concern the same query invocation and are tightly coupled.

## Task 1: Protect and implement transport policy

Files: `src/client/resources/bug.rs`, `src/client/resources/bug_tests.rs`,
`src/xmlrpc/resources/bug.rs`, `src/xmlrpc/resources/bug_tests.rs`,
`src/types/bug/search.rs`, `src/client/mod.rs`,
`src/commands/runtime/shared/connection/target.rs` and its `target_tests.rs`.

Interfaces: consume existing `SearchParams.quicksearch: Option<String>`,
`ApiMode::{Rest,XmlRpc,Hybrid}`, `BugzillaClient::search_bugs(&SearchParams)` and
`XmlRpcClient::search_bugs(&SearchParams)`. Retain those signatures. Later paging
and CLI tests rely on `BugSearch::execute` selecting one transport per invocation.

Verification:
- Mode: focused-test. `quicksearch_routes_xmlrpc_and_hybrid_to_rest` covers
  numeric, ID-list, text, field, missing and empty terms with REST mocks requiring
  exact quicksearch, limit, offset, include/exclude fields and product. Require the configured API-key header on authenticated GETs and no credential
  header or query key on anonymous GETs. Every XML-RPC endpoint expects zero calls. Red: XmlRpc issues POST instead of GET.
  Green: `make test-one T=quicksearch`.
- Mode: focused-test. `quicksearch_hybrid_empty_with_structured_filters_stays_empty`
  covers both the shared entry and direct Hybrid fallback helper. Red: an empty
  REST result retries XML-RPC. Also test a raw-only imported quicksearch pair with product, which must not
  fallback. Same focused green command.
- Mode: focused-test. `quicksearch_rest_errors_never_fall_back` covers REST 404
  and a Bugzilla error in XML-RPC and Hybrid modes, asserts original errors and
  zero XML-RPC calls. Red: XmlRpc uses POST or direct Hybrid retries. Same command.
- Mode: focused-test. `quicksearch_xmlrpc_adapter_rejects_before_network` requires
  InputValidation with REST remedy and zero requests. Red: adapter sends Bug.search.
  Same focused green command. Include raw-only imported quicksearch and an empty
  typed string. Existing XML-RPC filter tests protect other searches.
- Mode: focused-test. `quicksearch_connection_preserves_explicit_selection`
  exercises central `ConnectContext::build_client` with no override and explicit
  XML-RPC override, runs the resulting client against REST and checks warning
  absent/present. Red: default constructor wrongly warns for detected selection.
  Green: `make test-one T=quicksearch`.

- Mode: focused-test. `quicksearch_transport_error_omits_query_from_error_and_retry_warning`
  uses a delayed response and one retry for typed/raw queries. Red: transport
  error and retry reason contain the private marker. Green: `make test-one T=quicksearch`.
  Use the existing `send_with_diagnostic_label` with `REST bug quicksearch` only
  for quicksearch; preserve other REST diagnostics and all error classifications.

1. Write those tests against current code, run focused command, retain red output.
2. Replace only the relevant production blocks with the following behavior.

`BugSearch` keeps `client` and `force_rest`; replace `warning_pending: bool` with
`warning: Option<&'static str>`. `begin_bug_search` becomes:

```rust
pub(crate) fn begin_bug_search(&self, params: &SearchParams) -> BugSearch<'_> {
    let raw = params.raw_params.iter().any(|(key, _)| key != "quicksearch");
    let quicksearch = params.has_quicksearch();
    let force_rest = (raw || quicksearch) && self.api_mode != ApiMode::Rest;
    let warning = if raw && self.api_mode != ApiMode::Rest {
        Some("query contains raw URL parameters that require REST API")
    } else if quicksearch && self.api_mode == ApiMode::XmlRpc && self.api_mode_explicit {
        Some("quicksearch requires REST API")
    } else {
        None
    };
    BugSearch { client: self, force_rest, warning }
}
```

Replace the warning block in `BugSearch::execute`:

```rust
if let Some(reason) = self.warning.take() {
    tracing::warn!("{reason}; ignoring configured {} mode", self.client.api_mode);
}
```

Keep the existing force-REST execution branch. After fetching REST in
`search_bugs_hybrid`, extend its existing early-return condition:

```rust
if !rest_bugs.is_empty()
    || params.has_quicksearch()
    || !params.has_structured_filters()
{
    return Ok(rest_bugs);
}
```

Correct the nearby comment that claims quicksearch is evaluated identically over
XML-RPC. In `XmlRpcClient::search_bugs`, before validation/network activity:

```rust
if params.has_quicksearch() {
    return Err(BzrError::input(
        "quicksearch requires REST API; use --api rest".into(),
    ));
}
```

Remove `("quicksearch", &params.quicksearch)` from that adapter's option list.
Implement the shared crate-private predicate in `SearchParams`:

```rust
pub(crate) fn has_quicksearch(&self) -> bool {
    self.quicksearch.is_some()
        || self.raw_params.iter().any(|(key, _)| key == "quicksearch")
}
```

Add `pub(crate) api_mode_explicit: bool` to `BugzillaClient`, initialized true
in `new`, because the public constructor requires a mode. In the central
`ConnectContext::build_client`, after `new` and before return, set:

```rust
client.api_mode_explicit = self.api_override.is_some();
```

Keep ServerConfig transport/cache values and all public signatures unchanged.
No general filter normalization, unrelated cleanup, or sort change.
3. Run focused tests green and relevant existing XML-RPC filter tests. No rollback
   side effects exist; this changes only read requests and warning output.

## Task 2: Prove invocation-wide warning and paging behavior

File: `src/commands/runtime/search/paging_tests.rs`.
Interfaces: consume unchanged `fetch_all_pages_with_cap` and
`BugzillaClient::begin_bug_search`; use existing `TracingCapture` and XML-RPC
client fixture. No new API. The CLI's `--paginate` paging path uses this function.

Verification:
- Mode: focused-test. `fetch_all_pages_quicksearch_warns_once_and_uses_rest`
  expects three GET pages, exact predicate, normalized projection, offsets and
  one warning; no POST. Red: POST or no quicksearch warning. Green:
  `make test-one T=quicksearch`.
- Mode: focused-test. `fetch_page_quicksearch_rest_and_hybrid_are_silent` checks
  matching results without the override warning under Rest and Hybrid.
  Red: warning deliberately enabled for Hybrid. Same focused green command.

Implement by adapting the existing raw-parameter paging tests: use
`quicksearch=summary:marker`, no raw parameters, limit2 and include_fields summary,
exclude_fields id. Three REST pages at offsets0,2,3 yield IDs1,2,3. For explicit
XML-RPC count the substring `quicksearch requires REST API` once. For REST and
Hybrid count it zero. Repeat for raw-only `quicksearch` in REST, Hybrid,
automatically resolved XML-RPC and explicit XML-RPC. A mixed raw chart plus
quicksearch keeps one generic raw warning. The generic raw warning requires an
independent raw key other than `quicksearch`. Received requests must all be GET /rest/bug. Deliberately
break the warning policy after the initial green run, observe the focused test
failure, and restore. Run `cargo fmt -- --check` and focused tests green.

## Task 3: Verify real server semantics and document routing

Files: `tests/functional/phases/08-bugs.sh`, `docs/bzr-cli.md`.
Interfaces: existing `run_bzr`, `assert_json`, `observe_bzr_transport`,
`test_begin`, BUG1/BUG2 fixtures, test/public server names. No harness API change.
The existing run-tests orchestrator sources phase08; do not modify other phases.

Verification:
- Mode: focused-test. Phase08 `bug-quicksearch-exact-and-empty` checks modes
  rest/xmlrpc/hybrid and test/public servers, exact target ID arrays for numeric,
  numeric list, text `two searchable`, field `summary:searchable`, no-match
  emptiness, literal empty argument exit4/api_code1000, limit1 offset1 and
  `--paginate --limit 1` for numeric lists, with exactly one XML-RPC warning,
  and preserved default/open semantics.
  Create an unrelated bug before BUG1 so numeric/projection tests cannot pass
  because the target happens to be the first bug. Use a per-run unique query
  marker when needed to avoid depending on existing fixture corpus.
  Expected red: current XML-RPC returns the earlier unrelated bug; wire-level
  reproduction has already observed this on Bugzilla5.0.6. A live REST CLI probe
  of literal empty input returned exit4 and api_code1000; preserve it separately
  from successful no-match `[]`. Green:
  `PATH=<Docker-only tool path plus required build tools> make functional-test`.
- Mode: focused-test. Existing `bug-alias-see-also-read-projection` now requires
  one result and changes expected search transport to REST for every mode,
  leaving bug-view assertions in their existing modes. Extends coverage to
  Hybrid search and asserts the warning for XML-RPC only.
- Mode: task-test-not-applicable. CLI reference/ADR/spec/plan prose: no executable
  consumer parses these paragraphs; review the documented policy against source.

Place the unrelated creation first and use a local fixture ID, leaving global
BUG1/BUG2 behavior intact. Ensure text matches are unique to BUG2 (update its
summary with a per-run marker if needed); preserve consumers expecting the
existing summary prefix. Exact matching uses `map(.id)` arrays, never a row-zero
assumption. Update CLI search reference with REST routing, single XML-RPC warning,
no Hybrid fallback and REST-unavailable error behavior. No new flags or examples
that promise changed filtering or sort semantics. Missing, ambiguous, or wrong
transport observations explicitly call `test_fail`. A controlled local harness
probe with a missing observation must return nonzero (before the fix it returned
zero with no recorded case); retain the probe evidence outside the checkout.

## Integration and delivery

Run `make lint`, `make test` and real default-version `make functional-test`.
Use Docker by selecting a PATH without the unavailable Podman binary; retain
Cargo, jq, rg, shellcheck and shfmt. Record first actual run and failures.
Native Rust1.89 matches the pinned MSRV; host aarch64 Darwin is a declared target.
Do not claim other release architectures were built locally; hosted CI checks
its declared matrix. Existing precommit hooks run fmt/clippy/layout/functional
IDs and pre-push runs `make test` on this checkout. Review code/security and
simplify, bounded to two branch-review passes. Commit logical changes with
Conventional Commits; push branch and open PR only after local functional green.
If unrelated functional failures appear, diagnose and report/file with ownership
instead of changing sibling work. Root controls merge and ADR index ordering.
Deferrals: none introduced; approved exclusions #1053 and #1017 remain unchanged.

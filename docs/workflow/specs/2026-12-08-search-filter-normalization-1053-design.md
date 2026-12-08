# Normalize `Bug.search` filters once for REST and XML-RPC (#1053)

Plan: [2026-12-08-search-filter-normalization-1053](../plans/2026-12-08-search-filter-normalization-1053.md).
No ADR: the parent epic (#1002, remediation 2) already selects the shape; the alternatives
below are recorded here.

## Problem

At main `c2e96fcf` each transport adapter validates and encodes `SearchParams` itself:

- Validation: `validate_role_negations` is copied verbatim in `src/client/resources/bug.rs:370`
  and `src/xmlrpc/resources/bug.rs:205`; the negated-filter/raw-chart collision check lives only
  in REST `search_bugs_rest` (`bug.rs:419`).
- Encoding: REST builds positive filters, explicit match-type charts, negated charts and options
  in four `append_*` helpers (`bug.rs:100-215`); XML-RPC rebuilds them in `add_vec_filters`, an
  inline option list and `add_field_lists` (`xmlrpc/resources/bug.rs:101-267`).
- Drift already present: chart numbering differs. REST numbers all explicit match-type charts
  first, then negated charts; XML-RPC interleaves them per field. XML-RPC's option list also lacks
  `order` (#1017).
- `id` forcing and the default include list are applied in `BugSearch::execute` and again in
  each adapter, so a direct adapter call sees different field lists.

## Scope

Ownership transition [criteria 1, 2]:

| Responsibility | Current owner | Intended owner |
| --- | --- | --- |
| Search validation (3 rules) | both adapters + REST-only check | `NormalizedBugSearch::new` |
| Positive filters, chart terms, scalar filters | `append_*` (REST), `add_vec_filters` + inline list (XML-RPC) | `NormalizedBugSearch` fields |
| `id` forcing | `force_id_fields` in `client/resources/bug.rs` | `types/bug/normalized_search.rs` (also used by `get_bug`) |
| Default include list | REST tail append; XML-RPC `add_field_lists` | `NormalizedBugSearch::include_fields` |

New module `src/types/bug/normalized_search.rs` (crate-private) holds
`NormalizedBugSearch<'a>`, which keeps no reference to `SearchParams`, so an adapter cannot
re-derive filters from it. `pub(crate)` data fields: `positive: Vec<PositiveFilter>`,
`charts: Vec<ChartTerm>` (canonical order), `scalar_filters` (`cc`, `alias`, `summary`,
`savedsearch`, `creation_time`, `last_change_time`), `include_fields: String`,
`exclude_fields: Option<String>`, and the pass-through scalars `ids`, `limit`, `offset`,
`sharer_id`, `quicksearch`, `order`, `raw_params` (encodings stay protocol-specific:
`xmlrpc_id` range checks, REST repetition). Two private fields hold the Hybrid predicates
(`has_quicksearch()`, `has_structured_filters()` accessors); being private, they also make
`NormalizedBugSearch::new` the only constructor outside the module.

Callers migrated: `BugSearch::execute` builds the normalized search once and passes it to
`search_bugs_rest`, `search_bugs_hybrid` and `XmlRpcClient::search_bugs`, which now take
`&NormalizedBugSearch`. Obsolete paths removed: both `validate_role_negations`, the four
`append_*` helpers, `has_negated_filters`/`has_raw_boolean_chart_params` (moved),
`add_vec_filters`, `add_field_lists`, the inline XML-RPC option list. No compatibility path.

**Canonical chart order** [criterion 3]: explicit match-type charts in `FIELD_MAPPINGS` order,
then negated charts in `FIELD_MAPPINGS` order; term *i* is sent as `f{i}`/`o{i}`/`v{i}`, i ≥ 1
(REST's current order).

**Wire deltas** [criterion 4]:

1. REST: the multiset of query pairs is unchanged for every input; only parameter positions
   within the query string change (`quicksearch`, `include_fields`, `exclude_fields` and the
   defaulted `include_fields` move). Bugzilla does not read meaning from parameter position.
2. XML-RPC: when one search has both an explicit match-type chart and a negated value on a field
   that precedes it in `FIELD_MAPPINGS`, chart indices are renumbered (e.g. `--status '!CLOSED'
   --whiteboard wip --status-whiteboard-type substring` was `f1=bug_status`, `f2=status_whiteboard`;
   now the reverse). No `j_top`/`jN`/`nN` is ever sent, so all charts are ANDed and the matched
   set is unchanged.
3. Direct `XmlRpcClient::search_bugs` callers (tests only) now get `id` forced into
   `include_fields`, as every production path already did.
4. A negated-filter/raw-chart collision now fails before the "ignoring configured mode"
   warning is logged rather than after; the error and exit code are unchanged.

Unchanged: XML-RPC does not send `order` (#1017 owns it); quicksearch keeps REST routing and the
XML-RPC adapter's refusal (#1105); transport retry/refusal (#1052, ADR 0147); the Hybrid
empty-result retry predicate; CLI flags, output, exit codes, schemas.

**Considered & rejected.**

- **Keep per-adapter encoders, share only validation.** judgment: leaves chart numbering and
  option lists duplicated, the drift the issue names.
- **Normalize into wire pairs (`Vec<(String, String)>`) used by both.** judgment: XML-RPC needs
  arrays and integer types, so it would re-parse strings.
- **Keep `XmlRpcClient::search_bugs(&SearchParams)` as a wrapper.** judgment: a second entry point
  that skips the single normalization step.
- **Adopt XML-RPC's interleaved chart order.** judgment: REST is the default path; changing its
  wire form for no result change adds risk on the common path.

## Failure model

1. Actors and deployments: a local operator or CI job running `bzr` against the Bugzilla versions
   `make functional-test-all` covers in `rest`, `xmlrpc` or `hybrid` API mode.
2. Invariants and assets at stake: the set of bugs a search returns per mode; `InputValidation` errors
   raised before any request; REST wire multiset; quicksearch never sent via XML-RPC.
3. Accepted failure classes: XML-RPC chart index renumbering (delta 2, result-neutral);
   warning/error ordering (delta 4, log only).
4. Covered elsewhere: XML-RPC/Hybrid `order` forwarding (#1017); transport retries (#1052);
   quicksearch routing (#1105).

## Success

- Both adapters take `&NormalizedBugSearch`; `rg -n "fn validate_role_negations|fn add_vec_filters|fn append_negated_params" src`
  returns nothing.
- One fixture (positive product, negated status, explicit-substring whiteboard, `order`) yields
  `[status_whiteboard/substring/wip, bug_status/notequals/CLOSED]` from `NormalizedBugSearch`,
  REST query pairs, the XML-RPC body in `xmlrpc` mode, and the Hybrid REST-empty→XML-RPC retry;
  the XML-RPC bodies carry no `order` member.
- Functional phase 08 returns the same id set for that filter shape under `--api rest`,
  `xmlrpc` and `hybrid`. The hybrid arm takes the REST path (non-empty result); the
  REST-empty→XML-RPC retry is observable only in the unit test above.

## Validation

Unit: `src/types/bug/normalized_search_tests.rs` (order, grouping, validation, field lists);
`src/client/resources/bug_tests.rs` (shared fixture across REST, XML-RPC mode, Hybrid fallback);
existing REST/XML-RPC search tests keep passing. Functional: `08-bugs.sh` test
`bug-list-mixed-charts-all-api-modes`; `make functional-test-all`.

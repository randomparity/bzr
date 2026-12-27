# Share saved-query test setup (#1543)

## Problem

Five query test files repeat twelve definitions of four save actions.
Repeated context setup also obscures what each command tests.

## Scope

Use one test-only helper module under `src/commands/query`. Save and update
import the four constructors. Run imports the Firefox and product constructors,
list the Firefox constructor and delete the product constructor. Remove local
copies. Keep Firefox/NEW with limit 25, product with caller limit and no status,
optional search with no filters, and URL import distinct. Default empty filter
fields, including actor fields, in constructors and inline fixtures. Keep nonempty
values explicit. Building these inputs through the save logic would couple
fixtures to the implementation.

In these files and show, use #1541's `json_context` with the same explicit path
for default-server, default-API JSON calls (ADR-0002). Keep table, variable
format and explicit server contexts. Leave calls and captured writers local.
No production, dependency, toolchain, CI or functional coverage changes (#1540).

### Failure model

- Actors and deployments — local and CI Rust tests, including parallel runs.
- Invariants and assets at stake — isolated configs, distinct inputs and independent assertions.
- Accepted failure classes — none.
- Covered elsewhere — the functional suite checks real Bugzilla behavior.

## Success

Reduce maintained test lines including helpers. Retain the query cases separately
with unchanged names, platform gates, searches, URLs, filters, overrides, limits,
entry points, formats, request matchers and counts, stdout, stderr and errors.

## Validation

- Mode: focused-test. For saved filters and isolated JSON save/show, clear
  `query.product` after writing non-URL filters in `save.rs`. Require
  `make test-one T=query_save_and_show` to fail the Firefox assertion on base
  and candidate. Restore each fault and require the same command green.
  Report paired failing names with no lost detections.
- Mode: focused-test. For setup and case preservation, compare each affected
  function before and after substituting equivalent contexts, constructors
  and empty filter fields. Reject missing calls or changed cases, options,
  names, gates, matchers, counts or assertions. Require
  `make test-one T=commands::query::` green. Report the mapping and net lines.
- Compare `cargo llvm-cov --locked --workspace --all-features --lcov` on base
  and head using separate reports on the same platform and toolchain.
  Require no lost production file and line hits and green `make lint`,
  `make test` and `make functional-test`.

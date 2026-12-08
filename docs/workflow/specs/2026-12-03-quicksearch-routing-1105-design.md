# Quicksearch transport semantics (#1105)

## Authority and scope

Frozen scope: #1105, token `q1105-8fc507c6`, campaign
`d858813feb6b-85641256-71f7-4a09-8115-fab9c973a1bb`.
Operator approved the scope and exclusions, then decided:
“Route quicksearch to REST with a warning”. ADR 0132 records the decision.
General filter normalization is excluded and owned by #1053; sort by #1017.
No new flags, persisted state, migration, or dependencies.

## Problem

Bugzilla 5.0.6 XML-RPC quicksearch returns unrelated earlier bugs for numeric,
text, field-prefixed, and missing terms; paging can also be ignored. A result
whose first row happens to match masked this in alias/see-also projection tests.

## Architecture and data flow

Extend the existing `BugSearch` invocation routing boundary, which already
forces raw URL parameters through REST. `begin_bug_search(&SearchParams)`
selects REST for typed quicksearch or a raw `quicksearch` URL parameter,
including an empty value, without
rewriting the query or any REST parameters. Store a pending warning reason on
that invocation and consume it once across pages. Only XML-RPC mode gains a
quicksearch warning; raw-only quicksearch follows that same policy. Other raw keys retain the
existing generic warning and its precedence, once per invocation.
`BugSearch::execute(&SearchParams)` keeps projection normalization and invokes
`search_bugs_rest` directly for these searches. Hybrid's fallback also refuses
to retry any quicksearch, even when called directly with structured filters.
The XML-RPC adapter rejects quicksearch before issuing a request and removes
its obsolete quicksearch encoding. All existing structured-search routing stays.
`SearchParams::has_quicksearch()` owns the shared presence check across typed
and raw representations. A crate-private `BugzillaClient.api_mode_explicit` bit
is true for public constructor callers (which supply a mode); the central
`ConnectContext::build_client` sets it from its existing `api_override` for CLI
connections, including early-return paths. Thus endpoint-bound detected/cached
modes stay silent while `--api xmlrpc` or a profile's top-level
`api_mode = 'xmlrpc'` preference warns. Config values retain their transport behavior.
No ownership move or public interface change is needed: CLI search, saved query
execution, and paging already use this shared search boundary.

## Success criteria

1. Numeric, comma-separated IDs, plain text, field text, and no-match quicksearch
   return REST results in Rest, XmlRpc, and Hybrid modes, using API-key profiles
   or public requests that pass connection validation.
   Login-token requests retain ADR 0076 mode restrictions.
2. Explicit XML-RPC mode warns once per invocation, including `--paginate`
   paging; ordinary
   REST and Hybrid quicksearch do not warn. No query contents enter the warning.
3. REST empty results remain empty with structured filters; REST errors remain
   errors and never trigger an XML-RPC quicksearch request.
4. Projection and paging parameters reach REST unchanged except existing required
   `id` normalization. A deliberately earlier unrelated fixture cannot match
   the numeric target or conceal a wrong first row in projection coverage.
5. Structured XML-RPC searches still issue `Bug.search` as before; the low-level
   XML-RPC adapter rejects quicksearch before network I/O.

## Failure model

Accepted: REST unavailable, malformed query, server validation and visibility
failures propagate through existing REST error handling; no fallback broadens
results. Every supported Bugzilla version uses its own REST parser, including
site-defined quicksearch syntax. Existing REST filter precedence and sort
semantics are preserved, not normalized by this change (#1053, #1017).
Rejected: reimplementing server parsing, probing/caching quicksearch capability,
transport fallback after a REST error, or post-filtering a broad XML-RPC response.
Deployment scope: repository-supported Bugzilla containers; no promise that
REST-disabled servers can execute quicksearch.

## Validation

Focused wiremock tests cover route choice, untouched predicates/paging/projection,
Hybrid empty and failed REST, warning cardinality across pages, explicit versus
detected selection, credential presence/absence on routed requests, empty-query
API errors, silence in other
modes, and low-level rejection. Existing structured XML-RPC tests protect its
unmodified path. Real Bugzilla phase 08 creates an unrelated earlier bug and
checks exact ID arrays, no-match emptiness, ordinary text syntax, aliases,
projection, and paging under all modes and both credential configurations.
Run focused tests red before production edits, restore behavior to demonstrate
those tests bite, and run `make lint`, `make test`, and the real default-version
functional suite before publication. Pre-push repeats the full quiet suite on
the committed head. Hosted CI supplies declared cross-host checks.

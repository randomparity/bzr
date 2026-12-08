# Honor `--retry` across XML-RPC transport calls (#1027)

Plan: [2026-12-08-xmlrpc-retry-budget-1027](../plans/2026-12-08-xmlrpc-retry-budget-1027.md).
Decision: [ADR 0153](../../adr/0153-xmlrpc-replay-safety-by-method-name.md), which completes
the XML-RPC half that [ADR 0147](../../adr/0147-shared-http-transport-policy.md) left to #1027.

## Problem

At main `2159ac2a` the global `--retry <N>` budget reaches only REST. `BugzillaClient` stores
`retry_max` (`src/client/mod.rs:131`) and REST sends run `crate::http::send_with_retry_budget`
(`src/client/transport.rs:136`). `XmlRpcClient` (`src/xmlrpc/protocol/client.rs:9`) has no
budget, and `send_call` sends once (`client.rs:74-81`, comment "XML-RPC retries are #1027's
decision"). So every XML-RPC call ignores `--retry`, whatever the API mode: XML-RPC mode,
Hybrid in either fallback direction (XML-RPC-first `comment`/`attachment`; REST-first `bug
view`, `group`, `login`/`logout`, the structured-search fallback), and XML-RPC-only operations
in REST mode (`bug tag`, `component update`, `bug external-bug`, the `Group.get` 32610
fallback).

Every XML-RPC call is an HTTP POST. The shared loop decides replay safety from the HTTP method
(`method.is_some_and(Method::is_safe)`, `src/http.rs:260`), so passing XML-RPC's POST would make
every XML-RPC read unsafe: only connect errors would ever retry.

## Scope

Ownership: no transition. `src/http.rs` keeps the one retry loop (ADR 0147); this change makes
its replay-safety input protocol-neutral and gives XML-RPC a caller of it.

1. **Loop input** [criteria 1, 2]. `send_with_retry_budget(builder, safe: bool, retry_max,
   attempt)` replaces the `method: Option<&Method>` parameter. REST derives
   `safe = method.as_ref().is_some_and(Method::is_safe)` in `send_with_retries`, unchanged in
   effect (an undeterminable method stays unsafe). Classification (`should_retry_status`,
   `should_retry_transport`, `Retry-After`, `backoff_delay`) is untouched.
2. **XML-RPC budget** [criteria 1, 4]. `XmlRpcClient` gains `retry_max: u32`, `0` from
   `XmlRpcClient::new` (signature unchanged), set by a new
   `pub(crate) fn set_retry_max(&mut self, retry_max: u32)`. `BugzillaClient::new` sets the
   client's `retry_max` on `xmlrpc`; the test-only `BugzillaClient::set_retry_max` forwards to
   it too, so existing retry tests see production wiring. `strict_xmlrpc` keeps `0`.
3. **Method-aware replay** [criteria 1, 2]. A private constant `READ_ONLY_METHODS` in
   `src/xmlrpc/protocol/client.rs` lists exactly the read methods bzr sends: `Bug.attachments`,
   `Bug.comments`, `Bug.get`, `Bug.search`, `Bugzilla.extensions`, `Group.get`. `send_call`
   computes `safe = !strict && READ_ONLY_METHODS.contains(&method)`. Any other method name
   (`Bug.update_tags`, `Component.update`, `ExternalBugs.*`, `User.create`, `User.login`,
   `User.logout`, and any method added later) is unsafe: it retries only a connect error, the
   REST rule for POST/PUT.
4. **Strict calls** [criterion 3]. `send_call(.., require_success = true)` (reached only through
   `call_strict`) keeps its direct single `send()` outside the loop, as ADR 0147 states. That
   branch carries criterion 3; `strict_xmlrpc`'s unset budget is incidental.
5. **Per-attempt work.** Each attempt builds nothing new: the XML body is a `String`, so
   `RequestBuilder::try_clone` succeeds and the same bytes are resent. The attempt logs the
   `safe_url` response line; the status check and `read_refused_body` run once, on the final
   response, exactly as today.
6. **Docs** [criterion 5]. `docs/bzr-cli.md` `--retry` row and the paragraph after the global
   flag table describe XML-RPC in any API mode: read methods retry like REST GET; other
   XML-RPC methods retry only connect failures; strict lookups never retry; the Hybrid search
   fallback's retries stay inside its 8-second cap.

Out of scope: `Bugzilla.version` and auth-detection probes (sent before a client exists, ADR
0147). Hybrid fallback predicates (`is_transport_failure`) are unchanged; the Hybrid
structured-search fallback keeps its 8-second `XMLRPC_FALLBACK_TIMEOUT` cap, which now bounds
that call's retries too (failure model, entry 3).

## Failure model

1. **Actors and deployments**
   - local operator or agent running `bzr` with `--retry N` against a Bugzilla 5.0–5.3 / RHBZ
     server, over XML-RPC or Hybrid.
2. **Invariants and assets at stake**
   - a mutation is never re-sent after the server may have applied it (429/5xx/read timeout);
   - `call_strict` adjacency reads stay single-attempt;
   - `--retry 0` sends each XML-RPC call exactly once.
3. **Accepted failure classes**
   - connect-error replay of an XML-RPC write: same rule and same residual as REST POST
     (`should_retry_transport`, ADR 0147); a connect error precedes dispatch of that hop.
   - a Hybrid read that exhausts one protocol's budget then falls back to the other, which has
     its own budget: up to `2 × (N + 1)` attempts, bounded by `N ≤ 10` and the backoff cap.
   - Hybrid structured-search fallback (REST returned no rows): its `Bug.search` retries run
     inside the existing 8-second cap, so a backoff or `Retry-After` past the cap ends in the
     existing "fallback timed out" warning and REST's empty answer (exit 0) where `--retry 0`
     reports the XML-RPC status. Accepted: REST already answered authoritatively, the cap's
     cap-out path predates this change, and the warning names it.
   - a read method missing from `READ_ONLY_METHODS` loses status retries (fails closed).
4. **Covered elsewhere**
   - REST 429 policy — #1016 (closed); search normalization — #1002/#1053.
   - classification and backoff — ADR 0147 tests in `src/http_tests.rs`.

## Success

- With `retry_max = 1`, a read method answered 503 then 200 succeeds after two POSTs.
- With `retry_max = 1`, `Bug.update_tags` answered 503 fails `HttpStatus { status: 503 }`
  after one POST.
- With `retry_max = 1`, `call_strict("Bug.get")` answered 503 fails after one POST.
- With `retry_max = 0`, a read method answered 503 fails after one POST.
- A `BugzillaClient` built in XML-RPC mode from `BugzillaClientConfig { retry_max: 1, .. }`
  retries `Group.get` once (production wiring, not the test setter).
- Functional: through a 429-injecting proxy, `--api xmlrpc --retry 1` recovers a credentialless
  `bug view` (two `Bug.get` POSTs) and does not replay an applied `bug tag` (one
  `Bug.update_tags` POST, exit 5).

## Validation

- focused-test: `src/xmlrpc/protocol/client_tests.rs` cases for each unit Success line;
  `src/client/resources/group_tests.rs` case for the client wiring.
- focused-test: `src/http_tests.rs` retry-engine tests migrate to `safe: bool`.
- functional: `tests/functional/phases/17c-safe-status-retries.sh` gains two XML-RPC cases;
  `tests/functional/retry-status-proxy.py` learns to match an XML-RPC `methodName`.
- task-test-not-applicable: `docs/bzr-cli.md` prose — no executable consumer reads it.

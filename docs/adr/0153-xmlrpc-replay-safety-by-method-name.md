# ADR 0153: Key XML-RPC replay safety on the XML-RPC method name

## Status

Accepted (2026-12-08), for #1027 under q1027-aebaa615. Completes the XML-RPC retry decision
that [ADR 0147](0147-shared-http-transport-policy.md) deferred to #1027.

## Context

ADR 0147 made `crate::http::send_with_retry_budget` the one transient-retry loop and left
XML-RPC single-attempt, naming "wiring XML-RPC into the loop, and choosing which XML-RPC calls
get a budget" as #1027's decision. The loop judges replay safety from the HTTP method. Every
XML-RPC call is a POST to `xmlrpc.cgi`, so the HTTP method says nothing about whether the call
reads or writes; only the XML-RPC `methodName` does. `call_strict` shares the send path and must
stay single-attempt.

## Decision

- The loop takes `safe: bool` instead of an HTTP method. REST passes
  `Method::is_safe` of its request (unknown method: unsafe), so REST behavior is unchanged.
- `XmlRpcClient` carries the invocation's `retry_max` and runs every non-strict `send_call`
  through the loop. `safe` is true only for a method in a closed allow-list of the read methods
  bzr sends (`Bug.attachments`, `Bug.comments`, `Bug.get`, `Bug.search`,
  `Bugzilla.extensions`, `Group.get`). Any other method, including one added later, is unsafe:
  it retries only a connect error, the REST POST rule.
- A strict call (`call_strict`) keeps its single direct send outside the loop, as ADR 0147
  states.

## Consequences

`--retry` now applies to XML-RPC reads in every API mode with the REST classes, backoff and
the `Retry-After` cap. XML-RPC writes may now be re-sent after a connect error, the residual
ADR 0147 already accepts for REST writes. A Hybrid read that falls back between protocols
spends both budgets: at most `2 × (N + 1)` attempts. The Hybrid structured-search fallback keeps its 8-second cap, so a long backoff there
ends in that cap's existing warning and REST's empty answer instead of the XML-RPC status. A new
read method gets status retries only when added to the list; forgetting it fails closed.

## Considered & rejected

- **Keep XML-RPC single-attempt (do nothing).** verified: issue #1027 and the operator's
  recorded direction require `--retry` to reach XML-RPC reads.
- **Pass the POST method, so all XML-RPC is unsafe.** verified: at `2159ac2a`,
  `sed -n 176,187p src/http.rs` shows `should_retry_status` is `safe && …` and read timeouts
  need `safe`, so reads would retry connect errors only — not the 429/5xx the issue names.
- **Treat every XML-RPC call as safe.** judgment: replays `Bug.update_tags`,
  `Component.update`, `ExternalBugs.*` and `User.create` after a 5xx the server may have
  applied, the #1016 hazard.
- **Let each resource pass its own safety flag.** judgment: sixteen call sites each choosing,
  with a default someone picks wrong; one allow-list next to the send fails closed.
- **A deny-list of write methods.** judgment: a forgotten new write would be replayed; an
  allow-list's omission only loses a retry.
- **A separate XML-RPC retry loop.** judgment: re-creates the duplication ADR 0147 removed.

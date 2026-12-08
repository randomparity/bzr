# Shared HTTP transport policy for REST and XML-RPC (#1052)

Decision record: [ADR 0147](../../adr/0147-shared-http-transport-policy.md).

## Problem

At main `5112c465`, REST and XML-RPC send through two stacks:

- REST: `BugzillaClient::send_with_retries` (`src/client/transport.rs:117-170`) runs the
  transient-retry loop, then `check_response_status` (`src/client/response.rs:474-487`) treats
  4xx/5xx as refusals and reads the body through `error_from_body_read_failure`
  (`src/client/response.rs:498-519`).
- XML-RPC: `XmlRpcClient::send_call` (`src/xmlrpc/protocol/client.rs:60-119`) sends once, has its
  own refusal predicate (`require_success`), and a hand-written copy of the same body-read
  failure mapping (`client.rs:91-110`).
- Debug logging differs: REST logs `safe_url` (origin + path, `transport.rs:329-331`); XML-RPC
  logs `self.base_url` verbatim (`client.rs:73-77`), so userinfo in a configured URL reaches
  `-vv` output.

The parent remediation (#1002, item 1) asks for one retry/timeout/redaction transport helper.
#1027 (open) will need XML-RPC to reuse the retry loop.

## Scope

Ownership transition. Intended owner: `src/http.rs` (already the home of retry classification,
backoff, bounded body reads and diagnostic previews). Each item serves the completion criterion
named in brackets (WORK:SCOPE criteria 1-6).

| Operation | Current owner | Intended owner | Callers migrated | Obsolete path removed |
| --- | --- | --- | --- | --- |
| Retry loop [1,3] | `BugzillaClient::send_with_retries` body, `is_transient`, `sleep_before_retry` | `http::send_with_retry_budget` | REST `send_with_retries` (XML-RPC wiring is #1027's) | the loop body, `is_transient`, `sleep_before_retry` in `transport.rs` |
| Refusal predicate [1,2] | inline in `check_response_status`; `require_success` expression in `send_call` | `http::is_error_status` | both | both inline 4xx/5xx expressions |
| Refused-body read [1] | `BugzillaClient::error_from_body_read_failure`; XML-RPC copy | `http::read_refused_body` | `check_response_status`, `send_raw`, `send_call` | `error_from_body_read_failure`, XML-RPC copy |
| Log URL redaction [1] | `BugzillaClient::safe_url` | `http::safe_url` | `transport.rs`, `transport_tests.rs`, `response.rs`, `resources/attachment.rs`, `auth/mod.rs`, XML-RPC `send_call` | `BugzillaClient::safe_url` |

Unchanged and staying with their protocol: REST auth application, the 401 alternate-auth attempt
(ADR 0057, ADR 0139), diagnostic labels, JSON error-envelope classification
(`error_from_status_body`); XML-RPC body credential and `HttpStatus` refusal classification.
`send_strict_once` and `call_strict` stay single-attempt and do not enter the loop [2].
XML-RPC keeps its direct single `send()`; it does not call the loop, so it is single-attempt by
construction [4] (routing it at a zero budget is rejected in ADR 0147). No retained
compatibility path, no new dependency, no CLI, output, schema or exit-code change.

### Interfaces (all `pub(crate)` in `src/http.rs`)

```rust
pub(crate) async fn send_with_retry_budget<F>(
    builder: reqwest::RequestBuilder,
    method: Option<&reqwest::Method>,
    retry_max: u32,
    attempt: F,
) -> crate::error::Result<reqwest::Response>
where
    F: AsyncFnMut(reqwest::RequestBuilder) -> crate::error::Result<reqwest::Response>;

pub(crate) fn is_error_status(status: reqwest::StatusCode) -> bool; // 4xx or 5xx

pub(crate) async fn read_refused_body(
    response: reqwest::Response,
    operation: &str,
) -> crate::error::Result<String>;

pub(crate) fn safe_url(url: &reqwest::Url) -> String;
```

`send_with_retry_budget` semantics are exactly today's REST loop: `safe = method.is_some_and(
Method::is_safe)`; a non-cloneable builder gets one attempt; a response is retried while
`retries < retry_max && should_retry_status(status, safe)`, honoring `Retry-After` through
`backoff_delay`; an error is retried while `retries < retry_max` and it is `BzrError::Http(e)`
with `should_retry_transport(e, safe)`; otherwise the attempt's result is returned unchecked. The
warning log line and its fields are unchanged.

`read_refused_body` reads with `read_body_bounded(response, operation)`; `TooLarge` maps to
`ResponseTooLarge { status: Some(status) }`; `Transport(e)` maps to `HttpStatus { status, body:
diagnostic_body_preview("<failed to read response body: {e}>") }`. The `operation` strings stay
`"error response"` (REST) and `"XML-RPC error response"` (XML-RPC), because they appear in the
`ResponseTooLarge` message.

## Failure model

1. Actors and deployments
   - A local operator or CI job running `bzr` against a Bugzilla 5.0-5.3 server over REST,
     XML-RPC or Hybrid mode, optionally behind a proxy.
2. Invariants and assets at stake
   - Unsafe methods (POST, PUT, undeterminable) are never replayed after 429/5xx/read timeout
     (#1016); connect errors keep their per-hop rule.
   - The alternate-auth attempt happens at most once per REST read (ADR 0139) and classification
     of the initial refusal (#1070, ADR 0123) is unchanged.
   - XML-RPC (`call`, `call_strict`, `send_call`) makes one send attempt per call, including on
     a connect error, whatever `--retry` is (#1027 boundary).
   - Error variants, exit codes, `ResponseTooLarge` operation text and status are unchanged for
     both protocols; Hybrid `is_transport_failure` decisions are unchanged.
   - Credentials stay out of transport logs: the XML-RPC request body is never logged, and the
     URLs the REST send path and XML-RPC `send_call` log carry origin and path only.
3. Accepted failure classes
   - XML-RPC debug output changes shape (pre-send line loses the URL, a response line is added):
     `-vv` output is diagnostic, not a contract.
   - On an unreadable XML-RPC refusal body the debug `XML-RPC HTTP error` trace is no longer
     emitted; the returned error is identical, matching REST.
   - The configured base URL still appears in the client-construction debug log
     (`src/client/mod.rs`) and the plaintext-HTTP warning (`src/client/auth/mod.rs`); neither is
     a transport send log, and both are outside the frozen surface (follow-up candidate).
4. Covered elsewhere
   - TLS client reuse and trust profiles: #1091, ADR 0141.
   - Auth-detection, version and TLS probes keep their own single `send()`; outside this change.
   - XML-RPC retries: #1027. `post_json_id` retry policy: #1108 (ADR 0133).

### Threat model

- Boundaries: server responses (status, headers, body) enter the shared loop and refusal reader;
  no boundary is added or widened. The XML-RPC send log of the configured base URL is narrowed
  to origin and path; the two residual base-URL logs in failure model 3 are unchanged.
- Actor: a Bugzilla server or intermediary returning hostile statuses, `Retry-After` values or
  oversized bodies; a local log reader at `-vv`.
- Controls: `backoff_delay` caps `Retry-After` at 30 s; `read_body_bounded` caps bodies at
  64 MiB; `diagnostic_body_preview` / `redact_api_key` redact previews; `safe_url` strips
  userinfo and query from the send-path logged URLs.
- Out of scope: userinfo inside `reqwest::Error` messages (redacted through `format_http_error`
  today and unchanged).

## Success

1. Each of the four operations in the Scope table has exactly one implementation, in
   `src/http.rs`, and the obsolete paths named there are gone: `rg -n "fn is_transient|fn
   sleep_before_retry|fn safe_url|error_from_body_read_failure|BugzillaClient::safe_url" src`
   lists only the `src/http.rs` definitions.
2. The tests existing at `5112c465` in `src/client/transport_tests.rs`,
   `src/client/response_tests.rs`, `src/xmlrpc/protocol/client_tests.rs` and
   `src/http_tests.rs` pass; the four moved tests keep their assertions.
3. An XML-RPC `call` and `call_strict` against a refused connection each return a connect
   `BzrError::Http` and log no `retrying after backoff` line.
4. An XML-RPC call against a base URL carrying userinfo logs no userinfo at `DEBUG`.
5. `make lint`, `make test` and `make functional-test-all` pass.

## Validation

- `focused-test` — XML-RPC single attempt on the one path a budget could change, a connect
  error on POST (Success 3): `xmlrpc_connect_failure_is_single_attempt` in
  `src/xmlrpc/protocol/client_tests.rs`; characterization (green on base); bite: wrapping the
  send in `send_with_retry_budget(.., 1, ..)` makes the `retrying after backoff` assertion fail.
  Green: `make test-one T=xmlrpc_connect_failure_is_single_attempt`.
- `focused-test` — XML-RPC log redaction (Success 4):
  `xmlrpc_debug_log_omits_base_url_userinfo` in `src/xmlrpc/protocol/client_tests.rs`; red on
  base (log contains the password). Green: `make test-one T=xmlrpc_debug_log_omits`.
- `focused-test` — retry engine (Success 1): `retry_budget_*` tests in
  `src/http_tests.rs` (budget 0 sends once; safe GET 503 retried up to budget; POST 503 not
  retried; connect error retried for POST); red before the function exists (compile failure).
  The non-cloneable-builder branch is kept but not unit-tested: with reqwest's `stream` feature
  off (`Cargo.toml` `[dependencies.reqwest]`) no request body can be non-cloneable.
- `focused-test` — `is_error_status` table (Success 1): `is_error_status_matches_4xx_and_5xx`
  in `src/http_tests.rs`; red: compile failure.
- `focused-test` — refused-body mapping (Success 2): the two
  `error_from_body_read_failure` tests move from `src/client/response_tests.rs` to
  `src/http_tests.rs`, retargeted at the private `refused_body_read_error(status, error)` that
  `read_refused_body` delegates to; assertions unchanged.
- `focused-test` — `safe_url` (Success 1): `safe_url_strips_query_params` and
  `safe_url_preserves_path` move from `src/client/transport_tests.rs` to `src/http_tests.rs`,
  retargeted at `crate::http::safe_url`; the first also asserts userinfo is dropped. Red:
  compile failure before the function exists.
- End to end: `make functional-test-all` exercises REST, XML-RPC and Hybrid paths on every
  supported Bugzilla version.

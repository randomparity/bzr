# ADR 0147: Share the HTTP transport policy between REST and XML-RPC

## Status

Accepted (2026-12-07), for #1052 under q1052-15678c10.

> **Amended by [0153](0153-xmlrpc-replay-safety-by-method-name.md)** (2026-12-08) —
> XML-RPC now also calls `send_with_retry_budget`.

## Context

REST requests go through `BugzillaClient::send_with_retries` in `src/client/transport.rs`;
XML-RPC calls go through `XmlRpcClient::send_call` in `src/xmlrpc/protocol/client.rs`. Both
send on the same `reqwest` clients, so timeouts and TLS trust are already shared (ADR 0141).
Two pieces of refusal handling are maintained twice: deciding whether a status is a refusal,
and reading a refused body under the response-size limit with its failed-read classification.
URL redaction for transport logs exists only on the REST side: the XML-RPC send logs the
configured base URL verbatim, so userinfo in a configured URL reaches `-vv` output. The retry
loop is a `BugzillaClient` method although it uses no client state, and #1027 will need XML-RPC
to reuse it.

## Decision

`src/http.rs` owns the protocol-neutral transport policy, below resource dispatch:

- `is_error_status` (4xx/5xx) is the shared refusal predicate. Strict callers additionally
  refuse any other non-2xx status.
- `read_refused_body` reads a refused body under `MAX_RESPONSE_BODY_BYTES`, mapping an
  over-limit body to `ResponseTooLarge` with the status and an unreadable body to `HttpStatus`.
- `safe_url` renders origin and path only; the REST and XML-RPC send paths log through it.
- `send_with_retry_budget` is the transient-retry loop (429 / 5xx / read timeout for safe
  methods, connect errors per `should_retry_transport`, `Retry-After`, capped backoff) around a
  caller-supplied attempt. REST is its only caller.

REST keeps what is REST-specific: auth application, the ADR 0057 / ADR 0139 alternate-auth
attempt, diagnostic labels, and JSON error-envelope classification. XML-RPC keeps the body
credential, reports refusals as `HttpStatus` since its bodies are XML, and keeps its direct
single `send()`, so it is single-attempt by construction. Wiring XML-RPC into the loop, and
choosing which XML-RPC calls get a budget, is #1027's decision. Strict single-attempt callers
(`send_strict_once`, `call_strict`) do not use the loop.

## Consequences

A refusal-classification or body-limit change is made once and reaches both protocols, and a
retry-classification change is made in one protocol-neutral place. XML-RPC debug logs drop
userinfo and gain a response status line. User-visible errors, exit codes and retry counts are
unchanged. Residual: the client-construction debug log (`src/client/mod.rs`) and the plaintext
warning in auth detection (`src/client/auth/mod.rs`) still print the configured base URL; they
are not transport send logs and are left to a follow-up. Auth-detection and version probes keep
their own single `send()` calls; they run before a client exists.

## Considered & rejected

- **Leave the two stacks separate.** judgment: the refusal predicate and refused-body read are
  duplicated today, and the XML-RPC send has no log redaction while REST does.
- **Route XML-RPC through the loop now with a zero budget.** verified: at 5112c465,
  `sed -n 117,119p src/http.rs` shows `should_retry_status` is `safe && …`, so a POST refusal is
  never retried and a zero budget adds nothing observable; `sed -n 40,54p
  src/xmlrpc/protocol/client.rs` shows `call_strict` shares `send_call`, so a later budget there
  would reach strict calls unless #1027 separates them.
- **Send XML-RPC through `BugzillaClient::send`.** verified: at 5112c465,
  `sed -n 50,66p src/client/transport.rs` shows `apply_auth` placing REST credentials on the
  request, and `sed -n 197,231p` shows the loop's attempt running the REST 401 alternate-auth
  fallback; XML-RPC carries its key in the body and must not inherit either.
- **Classify XML-RPC refusals with the REST JSON envelope parser.** judgment: an XML-RPC refusal
  that happened to carry a JSON error envelope would become `Api` instead of `HttpStatus`,
  changing the Hybrid fallback decision `is_transport_failure` makes.
- **A `RefusalRule` enum for the two status policies.** judgment: a one-line predicate plus an
  inline strict check is smaller than an enum with one variant per caller.
- **Honor `--retry` for XML-RPC now.** judgment: #1027 owns that user-visible change.

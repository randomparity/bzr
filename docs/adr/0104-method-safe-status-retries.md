# 0104: Require safe methods for HTTP status retries

## Status

Accepted (2026-12-02).

## Context

Issue #1016 shows that HTTP 429 is not proof a mutation was rejected before
execution. A gateway or extension can return it after applying the request.
Bugzilla PUT updates can add work time or comments, so HTTP idempotence does
not establish that replaying them is safe.

## Decision

Require the existing request-safety classification for 429 and 5xx retries in
the shared REST transient-retry loop.
Preserve the separate connect-error rule: locked reqwest 0.12.28 `is_connect()`
identifies hyper-util 0.1.20 connector failures before that hop is dispatched, rather
than inferring non-execution from a received HTTP status. Safe reads retain
status and timeout retries, existing budgets and Retry-After backoff.

## Consequences

Within that loop, POST/PUT 429 responses return the existing classified error
after one status attempt.
A Bugzilla error envelope keeps its existing API error; plaintext keeps its HTTP
error. Connect retry behavior is retained by operator scope: a failing later
redirect/auth hop does not prove the original mutation was never received.
Resource-level Hybrid fallback remains independent of --retry: user creation
can try XML-RPC after a plaintext REST 429 even at budget zero, replacing the
original refusal. This decision does not change that fallback.
Operators must inspect ambiguous mutations before rerunning them. No policy
move, dependency, configuration or interface is needed.

## Considered & rejected

- Retry 429 for writes. judgment: received status is insufficient evidence of
  non-execution, so availability cannot justify duplicate mutation risk.
- Disable connect retries for writes too. verified: inspection of Cargo.lock,
  reqwest 0.12.28 src/error.rs::is_connect and hyper-util 0.1.20
  src/client/legacy/client.rs::connect_to confirms this classification describes
  connector failure before the failing hop dispatch. This does not prove original
  non-execution after a redirect/auth attempt. Retaining the separate existing
  rule is the bounded operator decision, not a whole-operation safety guarantee.
- Add idempotency keys. judgment: a server contract would expand this bounded fix.

# Method-safe HTTP status retries

## Problem and authority

Issue #1016 identifies a duplicate-mutation risk: the shared status predicate
retries HTTP 429 for POST/PUT despite uncertain server execution. Frozen scope:
[WORK:SCOPE](https://github.com/randomparity/bzr/issues/1016), token q1016-19c1db0b.
The approved exclusion set is empty. Complexity M, full-spec, denominator 250.

## Design

Keep `http::should_retry_status(status: u16, safe: bool) -> bool` as the policy
owner. Return `safe && is_retryable_status(status)`. The REST transport already
classifies request methods and applies retry budgets, backoff and Retry-After;
its callers and ownership do not change. POST/PUT status responses use the same
error classification and detail as --retry 0 (including API envelopes and body
limits). A 429 does not establish that the server rejected a mutation before
applying it. This guarantee concerns the shared REST transient-retry loop.
Resource-level Hybrid fallback stays as at --retry 0: user creation can issue
XML-RPC User.create after a plaintext REST 429 and replace the original refusal.

Connect failures remain a separate predicate: reqwest 0.12.28 `is_connect()`
walks the cause chain for hyper-util 0.1.20's connector error, produced during
connection establishment before that hop is dispatched. Preserve existing connect
retries for cloneable requests regardless of method. A redirect or alternate-auth
attempt may precede that hop, so this does not prove the original mutation was
never received. The operator explicitly retained that behavior; this decision
does not certify it safe across chains. Keep safe-read timeout retries.
Existing non-cloneable requests are sent once. No new dependency or interface.
See [ADR 0104](../../adr/0104-method-safe-status-retries.md).

## Success

- C1: In the shared REST transient loop, POST/PUT returning 429 are sent once
  with a positive retry budget and preserve
  existing classified errors (plaintext HTTP exit 5, Bugzilla envelopes exit 4);
  the shared predicate rejects non-safe 429/5xx.
- C2: GET/HEAD retain 429/5xx retry budget and Retry-After behavior; zero budget
  sends once; connect errors remain retryable for unsafe requests.
- C3: CLI help/reference and current repository retry evidence describe the same
  rule. A dedicated real-Bugzilla reverse proxy phase forwards writes, substitutes
  429 only after successful upstream mutation responses, reads back distinct
  mutation markers directly, and proves one attempt for POST/PUT, plus a
  credentialless GET recovering through one injected 429.
- C4: Repository guardrails, independent review and CI pass; publish a merge-ready
  PR without merging.

## Failure model

- Actors and deployments: CLI operators and automation talking to Bugzilla REST,
  including a gateway returning status errors after applying a write.
- Invariants and assets at stake: no shared REST transient-loop replay after a
  mutation status refusal; no duplicate effects from that loop; safe-read retry
  availability. Resource-level Hybrid fallback is a separate dispatch decision.
- Accepted failure classes: a write refused before application requires an operator
  retry because a 429 cannot prove non-application. HTTP-date Retry-After stays
  unsupported; existing capped delta-seconds backoff remains unchanged. Existing
  connect retries after earlier redirect/auth hops remain unchanged by explicit
  operator decision; their failing-hop classification is not whole-operation proof.
- Covered elsewhere: alternate-auth replay (#1012); XML-RPC retry unification
  (#1002/#1027); TLS origin policy (#1011). These are independent existing owners,
  not new exclusions or accepted correctness dependencies.

## Threat model

- Boundary inventory: existing remote HTTP responses control local retry choice.
  The test fixture adds a temporary loopback HTTP proxy carrying harness requests,
  credentials and Bugzilla responses; it is not a production entry point.
- Actor model: remote Bugzilla server/proxy may emit 429 after a mutation; operator
  chooses --retry and credentials. Trust connect classification to locked reqwest.
- Control per boundary: shared status predicate requires safe method; retry budget
  and backoff bound attempts and waiting. Existing status checks report refusal.
  The proxy binds loopback, uses the harness-selected upstream, suppresses request
  logs, bounds upstream waits and process lifetime, and is killed/reaped on exit.
  Request lengths must be nonnegative and at most 1 MiB; upstream responses are
  read at most 1 MiB plus one byte to detect overflow before forwarding or JSON
  parsing. Invalid lengths and overflows fail the fixture. Its private temporary
  directory is removed after the case.
- Out of scope: none added; existing credential and TLS controls retain ownership.

## Global Constraints

Rust 1.89.0; current-thread Tokio runtime; no new dependencies or target floors.
Local verification uses aarch64-apple-darwin. Preserve declared Linux, macOS and
Windows release targets. Tests stay in sibling *_tests.rs files; shell phases
follow existing harness conventions. Leave ADR index to the campaign owner.

## Validation

Focused policy and transport tests prove C1/C2, first failing with the old predicate.
The functional phase proves C1/C3 against real Bugzilla via a dedicated proxy;
intentionally restore the old predicate to demonstrate the new phase fails, then
restore and run green. Run make lint, make test and make functional-test.
Public prose gets manual source comparison; no prose snapshot assertions.

Direct connect, post-connect read-timeout and builder-error regressions keep the
classifier's four mutation candidates visible in `.cargo/mutants.toml`. Update the matching coverage
rationale without changing the historical mutation totals or claiming send-loop
transport-error coverage. The operator approved this evidence dependency in
[WORK:SCOPE](https://github.com/randomparity/bzr/issues/1016#issuecomment-7376379641).

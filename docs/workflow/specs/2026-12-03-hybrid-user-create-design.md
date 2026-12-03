# Hybrid user creation single dispatch

## Problem and authority

Issue #1108 identifies a Hybrid REST user-create error followed by XML-RPC
`User.create`, even at retry zero. This can obscure the first error and replay
a mutation whose outcome is unknown. Scope is frozen in
https://github.com/randomparity/bzr/issues/1108#issuecomment-7387975267
(token `q1108-045eb299`). The operator approved all four campaign scopes.

## Scope and architecture

`BugzillaClient::create_user` remains the sole owner of user-create protocol
selection. Explicit REST and XML-RPC retain their current entry points.
Hybrid with `CreateUserParams.login` selects XML-RPC before dispatch because
the separate-login field requires that protocol. Hybrid without that field
selects REST and returns its result directly. No post-dispatch fallback is
eligible: neither `HttpStatus` nor a timeout proves non-execution, and this
layer has no evidence of an unsupported endpoint before execution.

The change removes the competing fallback, without introducing an abstraction,
new public interface, persisted format, capability probe or dependency.
Commands retain their existing caller contract. Shared transport (#1052),
transient retries (#1016), and alternate-auth replay (#1071) retain their owners.
Other resource mutations remain unchanged. Correct the existing fallback warning in
`docs/bzr-cli.md`. ADR 0133 records the decision.

## Success

- Ordinary Hybrid REST creation returns the original REST error; a plaintext
  429 from the REST helper retains its status and body with one REST POST and zero XML-RPC POSTs.
- Mock coverage includes raw HTTP refusal classes, malformed success responses,
  connection loss after full POST receipt, and successful REST creation.
- Existing separate-login Hybrid routing and explicit protocol behavior remain
  covered by local fixtures and applicable ordinary container conformance.
- The mock regression fails before removal of the fallback and passes after it.
  Repository lint, full tests, and default-version functional tests pass.

## Failure model

- Actors and deployments: local CLI operators, library callers, CI; supported
  Bugzilla REST/XML-RPC servers; mocked servers for failure injection.
- Invariants and assets: user creation is a mutation; a dispatched REST create
  must not trigger XML-RPC creation; the REST helper result remains observable.
- Accepted failure classes: a server lacking REST user creation now returns its
  REST error; an operator may select XML-RPC explicitly. The library cannot
  determine whether an interrupted REST creation committed on the server.
- Covered elsewhere: transport and parsing #1052; transient retries #1016;
  alternate-auth replay #1071; other resources retain their existing owners.

## Threat model

- Boundary inventory: production caller parameters flow into REST or XML-RPC;
  untrusted server responses control errors. Production boundaries are unchanged.
  The test-only loopback peer receives bytes from local clients.
- Actor model: a server or intermediary may fail after accepting a mutation;
  the local operator controls protocol mode and parameters. Tests expect their
  own client, while bounding an unexpected local process connecting first.
- Controls: select the protocol once at the resource boundary; existing transport
  retains auth, bounded response parsing, timeout and secret redaction controls.
  Tests use inert mock IDs and no real account-creation failure/attack probe.
  The test-only loopback peer caps headers at 16 KiB and total request bytes at
  that limit plus the known body size. One request-timeout deadline covers accept
  and reads, and the peer is joined before result assertions. Unexpected local peer bytes face the same limits.
- Out of scope: server-side idempotency. Other transport/replay mechanisms remain
  with the named issue owners; no claim of duplicate live accounts.

## Global Constraints

Rust 1.89.0 remains the pinned MSRV. Preserve declared Linux x86_64, aarch64,
powerpc64le and s390x, macOS aarch64, and Windows x86_64 and aarch64 targets.
Use the current-thread Tokio runtime, sibling tests and existing dependencies.
No live account creation for reproduction or attack testing.

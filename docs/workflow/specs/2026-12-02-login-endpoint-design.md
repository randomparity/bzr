# Bind login persistence to its endpoint (#975)

## Problem and authority

Issue #975 requires a login result to remain bound to the selected named profile's
endpoint. The frozen scope is q975-4ba4e1e5, approved by the operator on 2026-12-02.
The auth command currently reloads the named profile under the config lock but only
checks its credential slot before writing the token and email.

## Scope and design

Keep the decision in `commands/auth.rs`, inside `Config::update_locked_at` after
reloading the named profile. Compare its URL, trimming trailing `/`, with the
connected client's `base_url()` before checking the current credential slot or
assigning token/email. A mismatch returns a config error naming the profile and
asking the operator to retry login; no URL, email, password or token is emitted.
Removal retains its existing config error. Returning an error avoids serialization
and preserves the replacement file's bytes, including comments and formatting.
Unchanged URLs and trailing-slash-only edits retain existing login semantics.

There is no ownership transition or caller migration. The existing lock, atomic
writer, credential-slot guard and client URL convention remain the controls.
No new URL normalization, config format, locking model, dependency or ADR is needed.
Detection/cache persistence (#972/#965), TLS decisions (#976), keyring lifetime
(#977), and broader identity/locking redesign remain with their existing owners.

## Success

- Changed or removed named profiles reject persistence without rewriting their bytes.
- Unchanged endpoints, including trailing-slash-only edits, persist token/email.
- API-key sources installed during the request still block token persistence.
- Existing success output is emitted only after persistence succeeds.
- Deterministic inert fixtures prove these decisions; real-container login/logout
  covers initially credentialless profiles and verifies persisted identity/token.

## Failure model

- Actors and deployments: local CLI operators; concurrent supported config writers;
  REST/XML-RPC Bugzilla endpoints; local test fixtures and container deployments.
- Invariants and assets: the token/email pair belongs to the endpoint used for login;
  a replacement profile and its byte representation survive rejected persistence.
- Accepted failure classes: an endpoint changed away and back before the locked read
  has the same identity; no generation counter is introduced. A remote session may
  exist after local rejection; automatic remote revocation is outside this repair.
- Covered elsewhere: TLS policy #976; detection caches #972/#965; keyring lifetime
  #977; config locking/format by config maintainers. Existing logout behavior stays.

## Threat model

- Boundary inventory: configured endpoint to unauthenticated client; remote token
  response to local config; concurrent local profile changes to locked persistence.
  No new input boundary is added or widened.
- Actor model: trust the local config owner and configured server; concurrent edits
  can redirect the profile while the request is in flight. Fixtures contain inert
  credentials only; no live credential experiments or exploit reproduction.
- Control per boundary: existing TLS/transport and config validation remain;
  the locked URL comparison rejects stale destinations; the current credential-slot
  guard rejects API-key sources; errors identify the operation/profile without secrets.
- Explicitly out of scope: server honesty, process-memory compromise, TLS decisions,
  ABA detection, remote session cleanup and URL canonicalization beyond trailing `/`.

## Global constraints

Rust 1.89.0; rust-version 1.89; current-thread Tokio runtime; no thread spawning;
no new dependencies; preserve declared release targets; Writers owns CLI output.

## Validation

The plan supplies focused executable tests for persistence identity and slot guards,
plus real Bugzilla functional coverage. Run `make lint`, `make test` and at least
`make functional-test`. Pure documentation has no independent executable contract.

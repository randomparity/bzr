# 0098 — Verify pinned TLS signatures through the crypto provider

## Status

Accepted (2026-12-02)

## Context

Issue #1005 identifies bundled CA roots retained solely to construct the pinned
verifier's signature delegate. Pin validation owns certificate trust independently.

## Decision

Store the existing selected provider's signature algorithm table in
`PinnedCertVerifier`; use rustls crypto's TLS 1.2/1.3 verification functions and
ordered supported schemes directly. Remove the unused bundled-root dependency
and its license exception when neither current dependency graph needs it.

## Consequences

Pinned trust and issuer diagnostics keep their existing owner. Signature algorithm
selection remains with the same provider. The verifier no longer constructs a CA
chain verifier or requires roots for signature-only work. Existing native-CA paths
and historical policy records remain outside this change.

## Considered & rejected

- Keep the existing delegate. verified: source at `ab8cf1c5`,
  `src/tls/verifier.rs:58-67,125-145`, builds roots for three signature-only calls;
  this retains the dependency #1005 requires removing.
- Supply native roots to the delegate. judgment: introduces platform root-loading
  coupling for signature verification without serving the pin trust contract.

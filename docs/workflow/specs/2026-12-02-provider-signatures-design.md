# Provider-backed pinned TLS signatures

## Problem

The pinned verifier constructs a CA-chain verifier with bundled roots solely to
verify handshake signatures. C1–C3 of #1005 require removing this unused trust
material while preserving the pinned connection contract.

## Scope

Replace the signature delegate with the existing default provider's
`WebPkiSupportedAlgorithms`. Its three direct callers use rustls crypto helpers
and the ordered scheme mapping. Remove `webpki-roots` from the manifest and
regenerate root and fuzz locks; remove its license exception only after graph
inspection proves it unused. Correct only the current cryptographic component
inventory in .bestpractices.json if that graph proves the entry obsolete, under
the documentation-accuracy rule clarified by the campaign coordinator. The
custom-CA native-root path stays in its owner.

Excluded by operator approval: probe/redirect behavior (#1032/#1011) and
historical dependency-policy records (#1004/operator). No new dependencies,
interfaces, config formats or toolchain floors. [ADR 0098](../../adr/0098-provider-signature-verification.md)
records the ownership choice.

## Success

- C1: Valid signatures pass for TLS 1.2/1.3, invalid signatures, changed messages,
  malformed certificates and wrong keys fail; advertised schemes exactly match
  the selected provider, including order. TLS 1.3 rejects its disallowed scheme.
- C2: Existing matching-pin, mismatch and issuer-change tests remain green.
- C3: Neither current Cargo graph includes webpki-roots; deny policy has no unused
  webpki-roots exception. Historical mentions are preserved by the approved exclusion.
- C4: Focused proof, lint, full tests, real-container functional tests and independent
  branch/security review cover the delivered candidate. Delivery ends with an open
  PR for that reviewed head, green hosted checks and CLEAN/MERGEABLE status;
  the operator owns merging.

## Failure model

- Actors and deployments: local CLI operators on supported release platforms;
  CI and local Rust 1.89 builds; remote TLS peers providing certificates/signatures.
- Invariants and assets: pin trust, issuer diagnostics, TLS proof of key possession,
  selected-provider schemes, and dependency-policy integrity.
- Accepted failure classes: crypto-provider or rustls defects outside this adapter
  are held by existing pinned dependency governance; unsupported signatures fail closed.
- Covered elsewhere: probe/redirect policy #1032/#1011; historical archives
  #1004/operator; unchanged native-root loading covered by existing verifier tests.

## Threat model

- Boundary inventory: existing remote certificate/message/signature inputs enter
  the verifier. No new boundary and no widened boundary.
- Actor model: remote peers are untrusted; configured pins and the selected crypto
  provider retain the existing trust assignment.
- Controls: leaf hash and issuer policy govern certificate acceptance; rustls crypto
  helpers authenticate handshake signatures against that certificate's public key;
  provider mapping governs advertised algorithms. Existing error propagation remains.
- Out of scope: host trust-store compromise, provider implementation defects,
  probe/redirect behavior and historical archives, under the owners above.

## Validation

The plan inventories structural graph proof and signature regression/mutation
proof. Run `make lint`, `make test`, `cargo deny check`, root/fuzz metadata checks,
and Docker-only `make functional-test` with local target output before publication.

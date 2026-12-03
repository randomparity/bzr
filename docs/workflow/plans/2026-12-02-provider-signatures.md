# Provider signature implementation plan

Expected implementation size: 130–210 changed lines (M); basis: verifier ~30,
signature tests ~90–150, manifest/locks/policy ~20. Design artifacts excluded.
BASE_BRANCH: main. Branch: feat/provider-signatures-1005. Execute as one Cast
unit because verifier replacement and dependency deletion are tightly coupled.

## Task 1 — Verify signatures directly and delete unused roots

Files: src/tls/verifier.rs, src/tls/verifier_tests.rs, Cargo.toml, Cargo.lock,
fuzz/Cargo.lock, deny.toml, and only .bestpractices.json crypto_floss_justification.
C1–C3 own this complete surface; current inventory accuracy follows the repository
documentation rule, clarified by the campaign coordinator.

### Interfaces

Consume `crate::tls::default_provider() -> Arc<CryptoProvider>` and copy its
`signature_verification_algorithms: WebPkiSupportedAlgorithms`. Keep
`PinnedCertVerifier::new(&str, Option<&str>, &str) -> Result<Self>` and the
`ServerCertVerifier` trait interface. Replace its `sig_verifier` field with
`supported_algs: rustls::crypto::WebPkiSupportedAlgorithms`. Direct callers:
`verify_tls12_signature`, `verify_tls13_signature`, `supported_verify_schemes`.
Remove signature-only root construction; keep RootCertStore/Arc imports required
by the custom CA/pinned-config builders. No compatibility path is retained.

### Verification

- C1, Mode: focused-test. Extend verifier_tests with signed ECDSA messages using
  the existing rcgen key plus provider signer. Exercise both signature methods,
  changed message, damaged signature, wrong key, malformed DER, and TLS 1.3's
  disallowed RSA-PKCS1 scheme with the exact PeerMisbehaved error; compare its
  TLS 1.2 error and prove swapping helpers fails. Assert exact provider scheme order. Existing delegate
  can pass preservation tests; deliberate signature-acceptance bypass must fail
  the rejection assertions. Green command: `make test-one T=tls::verifier::tests`.
- C2, Mode: focused-test. Existing pin/issuer tests cover this unchanged contract;
  matching-pin bypass/mismatch mutations must fail their assertions. Same command.
- C3, Mode: focused-test. Capture root and fuzz metadata/lock package graphs.
  Assert neither lock nor Cargo manifest names webpki-roots and no exception remains;
  expected red before implementation is the existing manifest dependency. Green:
  run the same tomllib structural assertion with a verified Python 3.11+ interpreter
  (`python3.15` is available locally) plus `cargo metadata --locked
  --format-version 1` for both manifests. Then run `cargo deny check`.
- Current cryptography inventory prose, Mode: task-test-not-applicable. Its text
  describes the graph for human readers; no executable interprets the component list.
  Inspect graph evidence and JSON syntax; remove only the unused crate reference.
- Design prose, Mode: task-test-not-applicable. No executable consumer interprets
  the prose; independent review checks scope, correctness and evidence.

### Steps

1. Add the signature cases and strengthen scheme equality. Construct
   DigitallySignedStruct with the pinned rustls internal Codec, as existing
   tofu_tests does; no public constructor exists in rustls 0.23.46. Use provider
   key_provider.load_private_key and choose_scheme/sign to sign fixed messages.
2. Run structural proof red and focused tests, retaining output. Implement:

```rust
// PinnedCertVerifier field
supported_algs: rustls::crypto::WebPkiSupportedAlgorithms,
// In constructor, replacing provider/delegate construction
let supported_algs = super::default_provider().signature_verification_algorithms;
// In Self initializer
supported_algs,
// TLS 1.2 method body
rustls::crypto::verify_tls12_signature(message, cert, dss, &self.supported_algs)
// TLS 1.3 method body
rustls::crypto::verify_tls13_signature(message, cert, dss, &self.supported_algs)
// supported_verify_schemes body
self.supported_algs.supported_schemes()
```

3. Delete the `webpki-roots = "=1.0.12"` dependency. Regenerate locks using Cargo
   metadata without --locked, inspect their diffs for unrelated upgrades, then
   run metadata with --locked. Delete only its unused deny.toml license exception.
   Once both graphs prove it absent, remove only webpki-roots from the current
   crypto_floss_justification inventory in .bestpractices.json; retain the entry
   if the resolved graph still includes it.
4. Run focused tests green. Deliberately replace the two verification results with
   HandshakeSignatureValid::assertion, observe the new tests failing, restore exact
   implementation bytes and run focused tests green. Change scheme ordering and
   prove the equality case fails; swap the TLS 1.3 helper and observe its exact
   protocol error assertion fail; restore and rerun. Existing pin tests supply
   preservation proof; no pin policy edit is authorized.
5. Run make lint and make test before committing. Use conventional scoped commit.
   Run full default-version functional test against Docker with PATH excluding
   the Podman directory and local target output. Build the release binary from
   the current candidate explicitly, then pass its absolute local target/release/bzr
   path as BZR_BIN; record tree, binary SHA-256, commands and durations.
   No user-facing change requires a new phase; existing pinned TLS phases exercise
   the runtime path. Require explicit PASS for server-tls-pin-sha256-accepts-the-correct-pin
   and server-tls-pin-sha256-rejects-a-wrong-pin. Complete all phases and retain
   harness cleanup evidence.

## Acceptance and delivery

C1–C4 map to the spec and checks above. Independent full-branch and security
reviews follow; the pre-push full make test covers the final candidate. The existing
delivery workflow opens the PR, verifies its exact reviewed head, green hosted
checks and CLEAN/MERGEABLE status, then hands it back open for operator merge. Keep
private evidence in .agent/sdd/progress.md; ADR index row pending for campaign.
Rollback is a normal revert; there is no persisted-data migration. No deferrals.

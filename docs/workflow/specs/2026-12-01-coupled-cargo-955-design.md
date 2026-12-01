# Coupled Cargo dependency reconciliation (#955)

## Authority and outcome

Scope: https://github.com/randomparity/bzr/issues/955#issuecomment-7319253317,
token q955-dd7d82d0. Operator approved the proposed reconciliation on 2026-12-01.
Produce one verified replacement for #952 and #953 without closing either PR.

## Design

The root manifest owns five exact pins consumed by root/xtask and the separate
fuzz path-dependency graph: clap 4.6.8, clap_complete 4.6.12, webpki-roots 1.0.12,
toml 1.2.1, and rpassword 7.5.5. Refresh those packages and necessary transitive
changes in both lockfiles. Preserve #952's root-only clap_mangen 0.3.4 update.
Replace the existing deny.toml CDLA-Permissive-2.0 exception's exact crate selector
with webpki-roots@1.0.12; do not broaden the allowed license list.

Choose toml 1.2.1 over 1.2.0: both declare Rust 1.85, below our Rust 1.89 floor.
The [tagged changelog](https://github.com/toml-rs/toml/blob/toml-v1.2.1/crates/toml/CHANGELOG.md)
records serialization performance changes in 1.2.0 and deserialization size hints
in 1.2.1. No API/config migration is requested. Existing config and template
roundtrip tests plus functional config paths cover persisted behavior.
The upstream webpki-roots 1.0.12 release removes distrusted Mozilla roots;
rpassword 7.5.5 restores terminal settings on SIGINT. Preserve existing defaults.

No ownership transition or new runtime interface is needed. Cargo owns resolution;
existing callers continue consuming the same crates. No ADR is warranted: this is
a bounded version reconciliation under the existing coupled-update procedure.
Preserve merged #954's cargo-deny 0.21.0 pin, url 2.5.9 and form_urlencoded 1.2.3.

## Failure model

- Deployments: the repository's declared Rust 1.89 CLI platform targets and the
  separate nightly fuzz package. Host checks run on Darwin arm64; CI covers its
  declared platform checks. No declared target or default feature is removed.
- Protected behavior: locked reproducibility, exact license policy, CLI/config
  compatibility and real Bugzilla operation. Compiler, resolver, policy, tests,
  functional or fuzz failures block delivery pending causal diagnosis.
- Evidence boundary: existing behavior tests, locked metadata/build, real default
  Bugzilla functional suite, fuzz check and configured CI gates. Upstream defects
  beyond those observations are accepted residuals, without claiming exhaustive
  TLS-root or terminal-interrupt integration coverage across desktop platforms.
- Exclusions/owners: cargo-deny installation — #954; unrelated upgrades and
  Dependabot redesign — maintainers; closing #952/#953 — operator after verification.

## Threat model

- Boundary inventory: no new runtime entry point or widened permission. Existing
  crossings are registry code into the build, remote TLS certificates into trust
  verification, local password input into credentials, and TOML into persisted
  config. The changed dependency implementations remain inside those boundaries.
- Actor model: trust crates.io package/checksum identity and the upstream releases;
  remote Bugzilla/network peers control TLS inputs, and local operators control
  passwords and config. This update grants none of them additional authority.
- Controls per boundary: exact pins, committed checksums and both cargo-deny
  policy checks govern registry code; existing rustls verification/native trust
  policy governs certificates; existing rpassword terminal handling governs secret
  input; existing serde/config validation governs TOML. Existing errors/redaction
  and input bounds remain unchanged; lint/tests and functional checks detect
  supported regressions without introducing new controls.
- Out of scope: a compromised registry or upstream author beyond checksum and
  advisory checks, exhaustive per-anchor TLS testing and platform SIGINT testing
  remain residual upstream/integration risks under the failure model above.

## Global Constraints

Keep Rust 1.89.0, default features, and the existing current-thread runtime.
Keep the declared Linux, macOS and Windows target set; CI supplies platform gates.
Preserve cargo-deny 0.21.0, url 2.5.9 and form_urlencoded 1.2.3 from merged #954.
No new dependency, runtime interface, persisted format or policy exemption.

## Success and validation

Both committed graphs resolve locked using the five selected pins, with the
root-only clap_mangen update retained. Root release build, lint/tests, default
Bugzilla functional suite, root/fuzz pinned dependency policy and fuzz checks pass.
The replacement PR names #952/#953, carries reviewed exact-head evidence, and
reaches green CLEAN/MERGEABLE handoff; this run does not merge or clean up.

The plan inventories executable lock and policy contracts, their red/green proof,
and final verification. Documentation is a human-readable design record and has
no executable consumer requiring a wording assertion. Rollback reverts the
manifest, both lockfiles and exact exception together.

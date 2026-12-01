# Dependency-policy repair — #954

Spec: ../specs/2026-12-01-dependency-policy-design.md
Expected implementation size: 10–25 changed lines across five implementation files.
Branch: feat/pin-cargo-deny-954. Base: main.

## Single coupled implementation unit

1. Verify isolated `cargo install cargo-deny --version 0.21.0 --locked` with Rust 1.89.
   Pin that command in .github/workflows/dependency-policy.yml and RELEASING.md.
2. Set Cargo.toml's exact url requirement to 2.5.9. Run targeted `cargo update -p url
   --precise 2.5.9` at root and with `--manifest-path fuzz/Cargo.toml`; inspect both
   lockfile diffs; retain required form_urlencoded 1.2.3 and remove unrelated resolution churn.
3. Run root policy, locked fuzz metadata, and fuzz policy using the isolated tool.
   Run make lint, make test, actionlint, zizmor and make functional-test with working
   Docker selected through PATH. Keep native targets/default features unchanged.
4. Review, commit and publish through the quest delivery and handoff procedures.

## Verification inventory

- focused-test: tool installation; clean isolated install must succeed on Rust 1.89.
  Prior unversioned installation failure is recorded in #954's linked CI run. A
  temporary structural assertion for both pinned consumers failed before the edit.
- focused-test: dependency policy; root/fuzz cargo-deny checks already fail on
  RUSTSEC-2026-0592 at url 2.5.8; both must pass after the exact patch.
- focused-test: lock consistency; `cargo metadata --locked --manifest-path
  fuzz/Cargo.toml --format-version 1` must pass; inspect url and required form_urlencoded
  version/checksum changes only.
- task-test-not-applicable: release prose; direct command installation verifies the
  executable contract, and prose wording has no machine consumer.

## Guardrails and rollback

make lint and the mandatory pre-push make test gate the candidate. Run the real
Bugzilla default functional suite before PR creation. Network-aware workflow scanning
may expose unrelated action findings: report them without waivers. Revert the bounded
commit to roll back; no migration, persisted state, or data cleanup is introduced.

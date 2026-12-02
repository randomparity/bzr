# Implement conditional config persistence

Preserve the exact file or its absence when a locked mutation has no work.
A crate-private write/skip decision joins the existing lock, reload and persistence
pipeline. Consumer decisions use their existing field and validation policies.

Expected implementation size: 300–450 changed lines (M) — store, four caller families, behavioral tests and reuse of the existing functional lock fixture.

## Global constraints

The Rust version is 1.89.0. Use the repository guardrails and default Bugzilla functional container.

## Store and callers

Implement the shared decision and its directly dependent callers as one unit. Keep
the two existing public store signatures. Conditional callers choose validated or
unvalidated operation. A field comparison must account for every assignment, including
a stamp cleared after a fallback, a DER-only change and a dangling default cleared by removal.

- Mode: focused-test. Under src/config/store.rs and src/config/mod_tests.rs cover Skip
  with commented config, absent file and invalid config, and Write with a changed value.
  Existing code rewrites the file on a no-op. Run `make test-one T=conditional_config`.
- Mode: focused-test. In src/commands/runtime/shared/connection/{detect,target,tls_trust}.rs
  and their sibling tests, check no eligible change, equal metadata, stamp-only and pin
  field changes. The previous write discards a comment. Use the same focused command.
- Mode: focused-test. In src/commands/auth.rs, src/commands/config/remove.rs and their
  siblings, assert the locked decisions for a replaced token, absent entry and removal
  with a default pointer. The old success cannot signal a skip. Use the same focused command.
- Mode: focused-test. In tests/functional/phases, run a credentialless command against the
  real container, synchronize at the config lock and check the resulting bytes. The
  old binary rewrites the fixture. Run `make functional-test` with the candidate binary.

Run `make lint` and `make test` for the assembled candidate. Keep ordinary write callers,
CLI result types and the existing config format. Removing this change restores the former
write behavior without a file migration.

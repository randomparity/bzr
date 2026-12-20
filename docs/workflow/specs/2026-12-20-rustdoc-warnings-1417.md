# Clear baseline rustdoc warnings (#1417)

## Problem

Strict private documentation fails with nine private-item link diagnostics and
one unclosed HTML tag. Four link diagnostics repeat through a re-export.

## Scope

One rustdoc-only unit changes `src/error.rs`, `src/output/formatting.rs`, and
`src/output/result_types.rs`. Replace links to `MAX_RESPONSE_BODY_BYTES`,
`BIDI_CONTROLS`, `write_table_records`, `write_field`, and `write_status_field`
with code spans. Format `saved <resource>` as code. Preserve the surrounding
explanation. The originating documentation repair also fixes the re-export.

Authority: issue #1417 and approved scope/design D157/D158, recorded in
https://github.com/randomparity/bzr/issues/1417#issuecomment-7893933345.
Redaction and its own stale link belong to #1413. Changes to escaping, response
limits, public APIs, visibility, dependencies and new gates belong to maintainers
outside this fix. No narrowing from issue; no deferred work.

### Failure model

- Actors and deployments: local maintainers and CI generating Rust documentation.
- Invariants and assets: strict rustdoc succeeds; runtime and public APIs stay unchanged.
- Accepted failure classes: no new behavior tests, because only documentation changes.
- Covered elsewhere: redaction (#1413); existing hooks cover compilation and regression tests.

## Success

The exact issue command passes with zero diagnostics. No suppression or visibility,
public API, runtime, dependency, or functional-harness change appears in the diff.

## Validation

Contract: valid strict rustdoc links and HTML. Mode: focused-test using
`RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items --message-format=json`.
Red: ten baseline diagnostics (exit 101), captured before changes. Green: the same
command exits zero. This existing failing structural check supplies red evidence.
Diff review proves the implementation changes only rustdoc. Run applicable formatting,
lint and mandatory hooks. Functional tests use the repository's inert-change exemption.

# Bug view unknown fields: current behavior and next-major decision

Issue: [#1380](https://github.com/randomparity/bzr/issues/1380), part of #1336.

## Problem

A successful empty projection can be mistaken for validated field selection.
The CLI reference currently groups unknown includes and complete exclusions
under one warning claim, although the warning inspects only include tokens.
The current behavior and the approved future exit change need separate wording.

## Scope and ownership

Extend the existing bug-view section in `docs/bzr-cli.md` with current examples.
Record the approved future decision in
[ADR 0243](../../adr/0243-bug-view-empty-projection-next-major.md), contextualized by
[ADR 0010](../../adr/0010-uniform-fields-projection.md).
The CLI reference owns current behavior; ADR 0243 owns the scheduled decision.
No source ownership transition, caller migration, or compatibility shim is needed.

Only all-unknown `--fields` receives the next-major exit-7 decision. Current
runtime behavior, empty selections from `--exclude-fields`, valid built-in fields,
and valid dynamic `cf_*` fields remain unchanged by this documentation change.
Runtime implementation belongs to next-major maintainers. Embedded skills,
schemas, flags, tests, harnesses, and sibling issue implementations are excluded.

## Global Constraints

- Keep Rust 1.89.0 and the declared build target matrix unchanged.
- Add no dependency, runtime behavior, flag, schema, or embedded-skill change.
- Use only synthetic local fixture data; access no real credentials or keychain.
- Keep the ADR index campaign-owned; this repository has no coupled index gate.

## Intended documentation

C1: State that a successful single-ID JSON fetch with all-unknown include tokens
warns on stderr, emits an envelope whose `data` is `{}`, and exits 0. Use
`bzr --json bug view 12345 --fields definitely_not_a_bug_field`, followed by a
separate status example and the exact warning text. A fetch failure can still fail.
Explain that exit 0 alone does not prove field names were valid.

C2: Label the ADR's exit-7 alignment as scheduled for the next major release,
not implemented behavior. Scope the change to an include list containing only
unknown names, aligned with ADR 0010's input-validation exit contract.

C3: Keep dynamic `cf_*` selections valid, with a server-dependent example:
`bzr --json bug view 12345 --fields cf_example` selects that custom field when
returned; omission by the server is not evidence of a misspelled built-in name.

C4: Distinguish an empty projection from `--fields id --exclude-fields id`,
which still exits 0 on a successful fetch without an unknown-field warning.
No current runtime code or functional harness changes are part of this PR.

## Failure model

1. **Actors and deployments**
   - Local CLI users and scripts reading the published CLI reference.
   - Maintainers scheduling the next major release.
2. **Invariants and assets at stake**
   - Current stdout shape, stderr warning, and exit status are described accurately.
   - Future exit 7 cannot be read as current or as rejecting valid dynamic fields.
   - Exclusion-only emptiness is outside the future all-unknown include decision.
3. **Accepted failure classes**
   - Server, authentication, or network failures: existing runtime policy owns them;
     examples are explicitly conditioned on a successful fetch.
   - Custom fields absent from a server response: documentation promises selection
     when returned, not that a server exposes any particular custom field.
4. **Covered elsewhere**
   - Network/authentication failures: existing Bugzilla client and command error paths.
   - Runtime implementation and its regression coverage: next-major maintainers.
   - Compiled/harness regression checks: existing repository guardrails and CI.

## Success and validation

- C1/C3/C4: current examples agree with actual binary stdout/stderr/status for
  unknown-only, mixed known/unknown, valid dynamic, absent dynamic, and empty-exclusion
  selections against isolated synthetic fixtures, with no credential source.
- C2: the ADR separately states next-major timing, exact include-only scope,
  dynamic-field validity, and runtime ownership; read it against issue #1380.
- Mode: task-test-not-applicable. The changed contracts are human explanations and
  a scheduled decision with no executable consumer. A test searching/snapshotting
  prose would only mirror wording; binary experiments ground factual claims but
  cannot fail red because these edits intentionally leave runtime unchanged.
- Run `make check-commit`, `make lint`, and the installed hooks. No new test is
  appropriate. Functional tests may be omitted only after confirming the final
  diff affects neither compiled behavior nor the functional harness.

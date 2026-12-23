# Component update JSON input

## Problem and authority

Issue [#1377](https://github.com/randomparity/bzr/issues/1377) completes the
component-update portion of [#1336](https://github.com/randomparity/bzr/issues/1336).
The frozen [scope](https://github.com/randomparity/bzr/issues/1377#issuecomment-7979172617)
includes the empty exclusion set approved by D44 and D238 target agreement.
Root-delegated approval: “Approve the #1377 component JSON design and companions”.

## Scope and success

1. `component update --from-json PATH` reads one object; `-` reads stdin.
   Existing file/JSON errors, type checks and unknown-key rejection apply.
2. `product` and `component` each come from their CLI flag or JSON field.
   Equal values in both sources are accepted. Missing merged targets, conflicts
   and blank targets fail with input exit 7 before connection or mutation.
   Flags-only missing targets keep clap usage exit 2. Blank-target structured
   errors preserve the existing `--product`/`--component` flag attribution.
3. `description`, `default_assignee` and `is_active` use existing CLI-over-JSON
   overlay. Explicit false is a change. Omitted/null fields mean no change.
   At least one editable value is required after overlay.
4. Dry-run uses the same resolution and validation, makes no connection, and
   retains the existing preview shape. A normal update retains RedHat extension
   checks, login-token refusal, XML-RPC dispatch, and result shape.
5. Publish `component-update-input` and replace its removed-schema assertions
   with positive registry, parser/schema drift and real-container schema checks.
   Ship additive contract version 4.0.8 and update existing version examples.

## Design

The component command remains the input/validation owner. No ownership migration
or shared API change is needed. `ComponentAction::Update` gains `from_json`;
its target fields become optional with clap requirements relaxed only by JSON.
Dispatch borrows these options into `UpdateArgs`. A private deny-unknown-fields
`JsonUpdateComponent` uses optional owned strings and bool. The component-local
builder reads through `runtime::input::from_json::read_object_or_default`, resolves
each target by agreement, overlays editable fields, and validates the result.
The handler borrows resolved values into the existing public
`UpdateComponentParams<'_>`; that public type and XML-RPC/client code do not change.

[ADR 0241](../../adr/0241-component-update-json-input.md) records target agreement.
The existing shared target resolver rejects even equal dual-source targets and
stays unchanged because other admin commands retain their contracts.

## Failure model

- Actors and deployments: local terminal operators and automation, offline
  dry-run/schema use, stock Bugzilla containers, synthetic RedHat-capable
  wiremock servers; supported native platforms in the release matrix.
- Invariants and assets: correct product/component selection, false versus
  omission, no mutation on invalid input or unsupported capability, existing
  preview/result contracts, no real credentials in fixtures.
- Accepted failure classes: caller-supplied editable empty strings retain their
  existing server meaning; null follows existing admin omission semantics.
  External live RedHat installations are represented by synthetic capability
  fixtures because this change requires no real operator account.
- Covered elsewhere: file/stdin reading and JSON error mapping by existing
  `runtime::input::from_json`; network/TLS/credential transport by existing
  connection and XML-RPC modules; repository format/lint/tests by guardrails.

## Threat model

- Added boundary: a local operator supplies a JSON file/stdin object. Widened
  boundary: existing component-update target and mutable fields accept JSON.
- Actors: the local operator selects both input and configured server; JSON may
  be untrusted. The existing server/auth configuration remains trusted.
- Controls: object/type/unknown-key checks; target agreement and blank/missing
  validation; mutable-field validation before connection; unchanged API-key and
  RedHat capability gates before dispatch; typed XML-RPC serialization.
- Outside this change: existing resource-consumption behavior of the shared
  JSON reader and server response handling; credentials and TLS implementation
  are unchanged and remain covered by their existing tests and policies.

## Validation and delivery

CLI, builder, wiremock and schema tests cover criteria 1–5. Integration tests
invoke the real binary for file/stdin and malformed input; unit fixtures prove
supported RedHat dispatch and unsupported capability without real credentials.
Functional phase 04 covers real stock refusal plus credentialless dry-run with
JSON/overrides/invalid targets. Phase 18 publishes and inspects the schema.
The full supported functional matrix and `make check-commit`, `make lint`, and
`make skills-test` are required before PR handoff. Plans are transient: archive
and remove the implementation plan after Forge; this spec/ADR remain durable.

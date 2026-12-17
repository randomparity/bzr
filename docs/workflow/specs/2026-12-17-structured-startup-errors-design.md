# Structured startup errors (#1328)

## Authority and scope

The frozen charter is issue #1328 WORK:SCOPE, token q1328-3fd281af, comment
7811950111. Operator approved the startup error design; exclusions are Empty,
narrowed from issue none. Assessment M, full-spec, denominator 250, iterating.
[ADR 0184](../../adr/0184-structured-startup-errors.md) records the exit contract.

## Design

Extend existing owners: main owns parsing, format choice and stderr envelopes;
the skills command owns scope guidance. No library error-type transition.
Replace the process-exiting parse with try_parse, and route its errors and the
post-parse cross-level server conflict through one startup handler. Exit-0
help/version use clap's existing printing. Table errors use clap unchanged.
Usage errors in machine modes have type usage, exit 2, no stdout, and one compact
stderr document. Dispatch not_found stays 2 and input stays 7.

A pure scanner accepts raw argv excluding argv[0], optional BZR_OUTPUT text and
stdout terminal state. Stop at standalone --; recognize --json and --output in
both separate and equals forms, at command levels. Last --output wins when
repeated malformed input prevents parsing. --json takes precedence. Otherwise
use the selected output argument, then environment, then terminal detection.
An invalid selected format falls back to automatic selection rather than
silencing the original usage error. Non-Unicode argument values are not flags;
non-Unicode BZR_OUTPUT retains the existing ignored-variable behavior.

Keep ordinary format resolution and tracing policy at their existing boundary.
A format-resolution error uses its existing input type and exit 7 with automatic
selection when the setting is invalid, before dispatch.
Share envelope serialization with dispatch errors, keeping its structured detail,
JSON schema_version and NDJSON bare wrapper, and existing bidi escaping.

Pass output format into skills scope resolution and emit its existing guidance
only for table output. Missing scope still returns input exit 7 before install.
Update CLI/schema descriptions and affected embedded agent caveats to describe
the implemented usage versus not_found distinction.

## Success

For the three named error paths in JSON/NDJSON/automatic piped invocation,
ordinary nonverbose stderr with valid runtime environment parses as one document
matching schemas/error.json and stdout is empty. Explicit --progress ndjson on
missing skill scope retains its error event before exactly one error envelope
(ADR 0011). Existing independent warnings and requested logs remain; consumers
filter diagnostics/events and still receive one error envelope.
JSON carries schema_version and NDJSON omits it. Explicit table behavior,
help/version exit 0, existing dispatch errors and #1334 validation remain intact.

## Failure model

- Actors and deployments: local terminal operators; agents and CI invoking the
  local binary with captured/piped stdout; direct library dispatch callers.
- Invariants and assets: one machine error document; usage2/input7/not_found2
  classification; scope rejection performs no installation; table diagnostics.
- Accepted failure classes: stderr write failure remains best-effort, as in the
  existing error path; process termination and unavailable stderr cannot promise
  delivery. Invalid output syntax has no valid selected format and uses auto.
- Covered elsewhere: network/auth/server failures remain dispatch-owned;
  existing error serialization and redaction tests guard their detail fields.
  ADR 0011 owns opt-in progress; existing runtime-env warnings/logging are
  retained, including invalid BZR_TIMEOUT (CLI reference Environment Variables).

## Threat model

- Boundaries: raw argv/environment enter binary formatting; no new network,
  permission or installation entry point. The existing CLI input boundary gains
  a fallback scan used only after failed parsing.
- Actors: local operator or CI controls argv/environment; no remote actor gains
  control. Trust clap for usage validation and OS terminal detection.
- Controls: parse only known output selectors before --, encode diagnostics with
  serde_json and existing bidi escaping; never execute argv or environment.
- Out of scope: secrets deliberately placed in arbitrary argument prose remain
  governed by existing CLI diagnostics/redaction policy; no new secret sources.

## Validation

Unit matrix for scanner precedence, equals/separate forms, invalid fallback,
terminator, Unicode and terminal selection; formatter JSON/NDJSON and table tests.
Process integration tests validate real binary startup, scope rejection and
help/version. Isolate BZR_TIMEOUT and RUST_LOG in single-document cases; test
explicit progress and independent warnings for one remaining error envelope.
Functional phase runs cover machine errors against real containers
with configured and credentialless invocations. Full guardrails and skills tests
cover embedded documentation and installer expectations.

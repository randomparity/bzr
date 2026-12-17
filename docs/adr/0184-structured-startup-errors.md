# 0184: Structured startup usage errors

## Status

Accepted (2026-12-17), operator-approved design for #1328.

## Context

Startup errors bypass the dispatch error envelope. Exit 2 also represents a
missing resource, so machine readers need the error type to distinguish them.

## Decision

Keep clap usage errors at exit 2 with type `usage`, including cross-level global
server conflicts. Keep library `not_found` at 2 and `input` at 7. Preserve clap's
successful help/version and table diagnostics. On failed parsing, select error
format from raw arguments: `--json` > `--output` > `BZR_OUTPUT` > stdout terminal
detection. An invalid selected format falls back to terminal detection.
Use the existing JSON/NDJSON error envelopes. Missing skill-install scope emits
examples only in table mode. Explicit progress retains the additional error
event required by ADR 0011; independently requested logs and existing runtime
warnings remain. The one-document assertion concerns ordinary machine output.

## Consequences

Machine consumers can branch on `error.type` without parsing clap prose.
The binary owns usage formatting; the library error taxonomy does not change.
Failed parsing needs a small raw-argument scan because no `Cli` value exists.

## Considered & rejected

- Map usage to exit 7. judgment: operator selected compatibility with exit 2.
- Add a library usage variant. judgment: parsing is owned by the binary, and a
  library-wide variant adds unrelated match-arm churn.
- Keep plain stderr. judgment: it fails the requested machine-readable contract.

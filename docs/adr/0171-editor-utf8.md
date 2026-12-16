# 0171. Only an unset EDITOR selects vi by default

## Status

Accepted (2026-12-15). Supersedes only the non-Unicode fallback in
[ADR 0150](0150-editor-argv-grammar.md).

## Context

When a terminal user sets an editor that bzr cannot decode, launching a different program
silently disregards that choice (#1271).

## Decision

For interactive composition, reject a non-Unicode `EDITOR` with input exit 7.
Name `EDITOR` and require valid UTF-8 without printing the value. Keep `vi` for an unset
variable and retain the platform argument rules in ADR 0150.

## Consequences

Users who previously got `vi` for an undecodable setting must correct or unset it.

## Considered & rejected

- **Keep the fallback.** judgment: choosing another program silently hides a configuration error.
- **Replace undecodable characters.** judgment: guessing at a program name or arguments is
  inappropriate when selecting a process to launch.

# ADR 0163: Check skill ownership before standalone replacement

## Status

Accepted for [#1260](https://github.com/randomparity/bzr/issues/1260).
This supersedes only the replacement clause of [ADR 0154](0154-standalone-skill-inventory-from-payload.md).

## Context

A regular file named `.bzr-skill-managed` can belong to a different skill or hold
an incomplete record. Automatic replacement discards the old folder on success.

## Decision

Both standalone installers use their list and uninstall reader before moving an
existing directory and again before activating the replacement. Each check uses
the original skill name, even when the old folder has moved. Explicit force keeps
its existing scope. Uncertain inspection still stops replacement.

## Consequences

Operators must review foreign or damaged markers before choosing force.
The Rust installer remains the reference. Both scripts keep a narrower printable
ASCII rule for fields. For example, Rust accepts a NUL in a source version, while
the scripts refuse it. Shared fixtures record these differences.
A well-formed record is an ownership convention. It provides no authentication.

## Considered & rejected

- **Keep the current check.** verified: at `2cc3f6e7`, `inspect_candidate` in
  `agent-skills/install.sh` and `Test-ReplacementCandidate` in
  `agent-skills/install.ps1` accept an empty regular marker.
- **Call the binary.** verified: [ADR 0018](0018-embed-canonical-skills-in-binary.md)
  keeps both scripts usable before bzr is installed.
- **Add a separate replacement parser.** judgment: maintaining another reader
  would increase the chance of inconsistent decisions.

# ADR 0232: Distinct shared URL operations for profiles and links

## Status

Accepted (2026-12-21), #1427, operator D197.

## Context

Request construction is shared under ADR0231. Configuration and commands also
need hostname selection, endpoint binding and web links. ADR0230 requires parsed
serialization for inline web only; discovery ignores literal trailing slashes.

## Decision

Own hostname extraction, trailing-slash-only endpoint keys/equality, inline web
base validation, browser link joining and parsed scheme extraction in the internal
server_url module. Consumers retain selection, errors, credential and trust policy.
Keep parsed URL import host access borrowed. Named web links join raw configured
spelling; inline web validates and serializes first. Keep exact raw credential
cache/import-reuse identity and keyring/migration raw reporting reads with
their existing owners.

## Consequences

Shared operations remove duplicated mechanics without merging distinct identity
contracts. URL library normalization remains appropriate for hostname extraction,
while endpoint equality remains lexical. Raw named links intentionally need a
separate joining operation from request construction. No public API or format changes.

## Considered & rejected

- **One canonical URL identity.** judgment: conflates hostname routing, endpoint
  binding and raw credential/profile identity, violating the approved compatibility.
- **Reuse REST endpoint joining for web links.** judgment: parsed normalization
  would erase the named/inline distinction required by ADR0230.
- **Keep independent implementations.** judgment: does not meet #1427's shared
  ownership outcome and permits sibling mechanics to drift.

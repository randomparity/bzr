# ADR0233: Separate shared origin mechanics from diagnostic and redirect policy

## Status

Accepted (2026-12-21), D198 approval for #1428.

## Context

Redirects and diagnostics need parsed origin serialization. HTTP and inline capability
labels duplicate origin/path construction. Hostname selection and lexical endpoint identity
already have separate shared operations. Replacing redirect equality with either would
change credential routing; replacing request destinations with redacted display would
change network behavior.

## Decision

Keep parsed tuple-origin equality and origin/path serialization in `server_url`.
Keep `SafeDiagnosticUrl` and its producer in HTTP as the diagnostic facade. TLS retains
its initial-origin, hop limit and upgrade-guidance policy. Client parse fallbacks and
capability label wording/slash trimming remain at their callers. Display strings are
not request destinations.

## Consequences

The four consumers reuse matching mechanics without merging distinct URL meanings.
The upgrade predicate remains specialized because HTTP-to-HTTPS guidance compares ports
under a different rule from redirect authorization. Existing named-profile labels and
opaque diagnostic serialization remain unchanged. Shared fixtures and current diagnostic
guards verify this limited transition.

## Considered & rejected

- Leave duplication: judgment: conflicts with #1428's requested shared ownership.
- Move the diagnostic type into server_url: judgment: unnecessary migration of diagnostic
  consumers when the HTTP facade already supplies the intended boundary.
- Use hostname or endpoint equality for redirects: verified: at base 47985812,
  `src/tls/mod.rs::validate_redirect` checks tuple origin while `src/server_url.rs::hostname`
  ignores scheme/port and `same_endpoint` compares trailing-slash-trimmed strings.

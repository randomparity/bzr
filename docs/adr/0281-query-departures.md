# ADR 0281 — Explain departures on request

## Status

Accepted for [#1509](https://github.com/randomparity/bzr/issues/1509#issuecomment-8127109974).

## Context

ADR 0280 compares complete observations. A missing ID can reflect a change in access,
a field edit or a change the bug history does not record. Files have no provenance proof.

## Decision

Use `query compare NAME FILE --explain-left` to authorize additional reads. Preserve the
three membership groups. Add `departures` and `departure_limit_reached` together only
on opt-in, with one detail outcome per left ID. Keep valid comparisons on detail failure.

Check the first 20 departures by ID. Use one strict Bug.get per checked ID and at most
one more request, either a credential proof for a denial (ADR 0024) or REST history
since the saved per-bug timestamp. No redirects or retries for these reads. Treat XML-RPC
history as unsupported. Mark skipped IDs and distinguish unavailable history from an
empty record. Withhold details when access is uncertain. Present evidence without causal
claims.

## Consequences

The bound is 40 additional application requests after comparison, including proofs.
Separate reads can race, and same-second changes can be missed. Callers should protect
output like bug history, review the source file and check detail outcomes even on exit 0.
Refresh the closed comparison schema before validating enhanced results (ADR 0007).

## Considered & rejected

- **Keep IDs alone.** verified: #1509 requires visible state and recorded changes.
- **Fetch automatically.** judgment: added latency and disclosure for scripts that only
  need IDs make this a poor default.
- **Reuse ordinary history unchanged.** verified: at 86ee2cce, `get_bug_history_since`
  in src/client/resources/bug.rs uses ordinary JSON reads, and src/client/transport.rs
  gives those reads retries. That path cannot guarantee the approved bound.

# ADR 0087: Endpoint-bound TLS decisions

## Status

Accepted (2026-12-02).

## Context

A connection captures a saved profile's URL before an interactive trust decision.
The profile name can later identify another endpoint. Issue #976 requires both TLS
pin writers to check identity under the config lock and preserve replacement trust.

## Decision

Compare the saved and captured URLs, ignoring trailing slashes, inside
ConnectContext::persist_pin_update's existing locked callback. Skip removed or
replaced profiles. Read rotation issuer DER from that same matching profile inside
the callback, returning it for session trust. Inline targets skip config access.

## Consequences

TOFU and rotation share one endpoint guard. A skipped save leaves the current
profile bytes intact while session trust remains scoped to the original connection.
No persisted fields or interactive policy change. The comparison follows the
existing detection persistence convention; broader URL equivalence is not added.

## Considered & rejected

- **Check before locking.** judgment: this leaves a gap between checking and saving.
- **Load issuer metadata separately by name.** verified: at 134fb347,
  `sed -n '145,165p' src/commands/runtime/shared/connection/tls_trust.rs` shows that
  the read can select the replacement profile; reuse the guarded callback instead.
- **Store a new profile generation identifier.** judgment: a model change exceeds
  endpoint identity requirements and adds unnecessary persistence policy.

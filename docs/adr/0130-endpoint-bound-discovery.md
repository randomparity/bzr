# ADR 0130: Bind saved discovery observations to the configured endpoint

## Status

Proposed (2026-12-04), for #1054 under q1054-41c4dd06. Operator approved the contract. The corrected scope audit gates implementation.

## Context

Mode, version, probed auth, extensions and bug fields describe an endpoint. The flat profile
also holds operator choices. Existing clients write mode and version together and document mode
as a manual setting. An older file can hold either intent.

## Decision

Use one optional `[servers.NAME.discovery]` table with the trailing-slash-trimmed request base URL
and a discovery generation. Accept observations only for the matching endpoint and supported
generation. Merge observations under the existing config lock. Keep mode overrides, pinned auth,
credentials, TLS anchors and the insecure warning acknowledgment in the profile.

Keep a flat mode with no version or one that neither shipped legacy derivation could produce.
Re-probe the ambiguous pairs, per the operator decision. Read legacy files in memory and
write the canonical table only on an existing write. Endpoint-bound migration eligibility keeps
a previously usable profile's refresh best effort across unrelated saves. Keep the prior legacy
auth method only for the changed-method warning and clear it after a confirmed refresh. Preserve the separate auth confirmation,
capability allowlist and bug-field refresh rules. The proposed single Rust cache model changes
only the opt-in `test-helpers` config surface, as approved by the operator.

## Consequences

An intentionally selected matching legacy mode needs the flat version removed before the first
rewrite. An older executable can overwrite an explicit mode when it writes. Keep the canonical
file and use a separate config copy for older clients. Previously usable read-only legacy profiles
can refresh in memory. Existing TLS and transport owners retain their responsibilities.

## Considered & rejected

- **Retain all legacy modes as pins.** judgment — old discovered modes could survive a repoint.
- **Expire every flat mode.** judgment — mode-only and clearly differing manual choices would be lost.
- **Keep flat observations with parallel metadata.** judgment — callers could still consume a stale
  sibling through its ordinary field. One bound view gives independent probes a common lifetime.
- **Keep current storage and refresh behavior.** judgment — repointing could still keep discovered
  mode and auth from the prior endpoint.

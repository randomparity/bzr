# ADR 0238: Safe server profile updates

## Status

Accepted for implementation under #1339 decisions D30–34 and D217–221 (2026-12-22).

## Context

`set-server` intentionally replaces a profile. Partial edits need to preserve unspecified
credentials and trust while preventing them from silently following an endpoint change.
Live pin capture also creates a window for concurrent edits while confirmation is pending.

## Decision

Add `update-server` with explicit setters and hyphenated `--clear` fields. One credential source
replaces existing sources atomically; clear credentials removes local material/references only.
A supplied TLS mode replaces the previous exclusive mode. Endpoint changes require explicit
credential/trust disposition and invalidate discovery, issuer metadata and stale acknowledgement.
Trailing slashes alone do not change endpoint identity. Existing explicit transport overrides stay.
Apply and validate partial edits under the existing configuration lock. Live pin capture confirms
outside the lock and rechecks endpoint and TLS state inside it before applying to the latest
profile. Capture contacts only the proposed HTTPS scheme/host/port origin, safely displays
that destination and fingerprint before confirmation, and saves the original profile URL unchanged.
Restating insecure at the same endpoint retains omitted acknowledgement. Dry-run validates an offline patch and previews field names, with capture marked pending.

## Consequences

`set-server` remains replacement-oriented. Secret stores and token revocation remain separate.
Concurrent unrelated updates survive; changed endpoint/trust requires retrying live capture.
No persisted generation is added, so restored-identical ABA values are indistinguishable.
The new output is additive under schema contract 4.0.7.

## Considered & rejected

- Change set-server to merge. judgment: breaks its explicitly retained replacement contract.
- Copy the whole profile before prompting and save it afterward. judgment: loses unrelated
  concurrent edits and can attach confirmed trust to a changed target.
- Hold the lock during capture and confirmation. judgment: blocks other config writers on
  unbounded operator response time.
- Require manual TOML edits. judgment: leaves the issue's requested safe CLI update path absent.
- Add persisted generations. judgment: exceeds this partial-edit contract and its approved format.

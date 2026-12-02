# 0090 — Preserve existing Windows keyring addressing pending native identity work

## Status

Accepted (2026-12-02)

Decision within operator-approved issue #997 static investigation; runtime implementation
requires separate authorization.

## Context

bzr compares effective service/account strings to protect surviving references. The pinned
Windows store addresses generic credentials by a derived target; distinct logical pairs can
share that address. Reads, writes and deletes use it. #996's rename absence check already
consults the backend, but cleanup survivor checks remain logical-pair comparisons.
The [investigation and source inventory][inventory]
are pinned to bzr `a362c955e251343375f2d5d8faa51be30444c07c` and Windows store 1.1.0.

## Decision

Preserve existing mapping and references. Choose preservation-first native-identity comparison
as the direction for separately authorized runtime work, retaining default resolution in
KeyringRef and survivor/lifetime policy in config commands. The credential/platform boundary
is the proposed owner of identity comparison. A future cleanup policy must preserve known
shared entries and avoid deletion when native separation is unproved under its approved model.
This investigation introduces no interface or runtime behavior.

Require that follow-up to settle native comparison/conversion semantics and failure behavior
before claiming complete protection. Generated-target equality establishes sharing; inequality
alone is insufficient evidence of separation. Include read, store/replacement, absence and
cleanup operations in that review; preserve existing-data access before considering remapping.

## Consequences

Current logical-pair limitations remain visible; this PR does not fix them. Conservative future
retention can leave orphan credentials and may require operator resolution. New target mappings,
restrictions, schema or migration need a separate compatibility decision. Other config files,
external writers and live Windows proof remain owned follow-ups outside this investigation.
The operator must authorize a bounded implementation issue after maintainers settle the comparison
model and write/replacement policy. No live store inspection or automatic cleanup is prescribed.

## Considered & rejected

- Treat logical inequality as physical separation. verified: bzr's pinned wrapper uses the
  default Windows store; the pinned backend's target construction and read/write/delete paths
  in the linked source inventory do not use the logical pair as separate native key fields.
- Change target mapping or restrict existing coordinates now. judgment: risks continued access
  to existing entries and exceeds the approved investigation scope without compatibility proof.
- Change deletion comparisons alone and declare protection complete. verified: the linked
  `set` and migration source paths store without a destination-absence check, while reads and
  rename absence checks also follow backend addressing. A cleanup-only decision omits operations.
- Record the limitation without a preservation direction. judgment: does not satisfy #997's
  requested defensible approach or give maintainers a bounded next decision.

[inventory]: ../workflow/specs/2026-12-02-windows-native-keyring-identity-design.md

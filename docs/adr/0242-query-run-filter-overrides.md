# ADR 0242: Shared invocation-only saved query filters

## Status

Accepted

## Context

[#1379](https://github.com/randomparity/bzr/issues/1379) requires `query run` to
accept the sixteen filters already shared by saved-query creation and updates.
Operator D247 includes structured, free-text and imported URL saved queries.

## Decision

Flatten the existing filter, actor and field argument groups into `query run`.
Translate supplied lists into additive optional fields on the existing public
non-exhaustive `Overrides` type. Applying an override replaces the corresponding
search list and removes raw pairs on that field’s outgoing REST key; omission
retains both typed values and raw pairs. Execute an owned search copy without updating
the saved query. Preserve free text, unrelated URL parameters and existing
field/server selection. Repeated values form the replacement list for this run.

## Consequences

Run flags inherit shared spellings and validation. Existing Default-based public
constructors remain valid. Internal run constructors migrate once, and the partial
run-filter type is removed. The CLI gains no filter-clear operation; public explicit
empty override slices retain their clearing behavior. Raw imported chart expressions
remain raw inputs governed by existing normalization.

## Considered & rejected

- **Extend the separate run-filter type.** judgment: repeated flag definitions
  retain avoidable drift between save/update and run.
- **Introduce a generic query overlay model.** judgment: a new model adds scope
  without improving the existing optional override contract.
- **Keep the partial surface.** verified: issue #1379 Expected explicitly requires
  the complete shared filter and actor sets, so it cannot satisfy the request.

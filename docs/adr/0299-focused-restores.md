# 0299. Restore an explicit local checkpoint around focused writes

## Status

Accepted

## Context

#1521 needs a repeatable CLI check on one prepared state. Restore discards
the active database, Bugzilla data and runner state. A checkpoint name alone
cannot establish the event at which its journal stopped.

## Decision

Require a dedicated, explicitly chosen checkout, boundary, check and consent
to replace active state. Validate the archived journal before invoking the
pinned restore command. Recheck the restored journal before probing. Restore
again after a write attempt and verify the original observation.
Keep the uninterrupted release replay in ADR 0297 independent.

## Consequences

A focused success proves one check. Developers retain private bundles and
must exclude other writers. A failed restore needs local recovery.

## Considered & rejected

- **Keep full replay only.** judgment: too expensive for repeated experiments.
- **Trust a matching name.** verified: the fixture at `251783b3` validates
  archive hashes and stack identity in `src/bzr_live/checkpoint.py`. Its
  manifest has no scenario digest or event field.
- **Undo individual fields.** judgment: history makes this a poor reset.

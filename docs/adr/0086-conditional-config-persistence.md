# 0086. Let conditional config transactions skip persistence

## Status

Accepted for issue #971 on 2026-12-01.

## Context

The config store reloads a profile under an advisory lock. A caller can then find that
a field already has the intended value or that the profile disappeared. Serializing
the loaded model would discard comments or create a previously absent file.

## Decision

Conditional mutators report whether to write or skip after inspecting the locked
snapshot. The store validates that snapshot when the caller requests validation.
Only a write enters the existing atomic persistence path. Deliberate updates continue
to request a write on success. Removal keeps its unvalidated repair path.

## Consequences

The lock and its parent directory can still be created during a skip. Each caller
owns the decision about which fields to change and must account for each such field.

## Considered & rejected

- Compare serialized snapshots. judgment: this would duplicate serialization work on every decision.
- Use an error for a skip. judgment: a successful no-op should preserve the caller's success path.

# 0200: Publish successful IDs when compound bug follow-ups fail

## Status
Accepted (2026-12-18), operator Decision 75 and issue #1368.

## Context
A single update can commit fields/comment before tagging fails. A clone can create a bug
before its back-reference comment fails. Missing structured recovery details can cause replay.
The parent #1338 and child #1368 require successful IDs, failed step/error and exit 11.

## Decision
Clone partial failures reuse CompoundCreateResult; update partial failures use sibling
CompoundUpdateResult (bug/updated/id/failed). Both use SubStepFailure and existing JSON-family
serialization. Warnings stay on stderr; the command returns BatchPartialFailure after output.
Primary failures and full-success output retain their existing paths. Do not replay a primary
write to recover a failed follow-up. Publish the corresponding update body schema.

## Consequences
Consumers can recover using the emitted ID and failed step instead of repeating the mutation.
Update tag errors now return exit 11 rather than the inner lookup/API error's exit status.
There is one additional published body schema. Under ADR0007 and operator Decision 77,
advance the JSON contract version to 4.0.3, including its direct pinned references.

## Considered & rejected
- Generic compound result replacing create: judgment: renames an existing coherent type and
  broadens this repair beyond the two missing recovery contracts.
- Batch result for a single write: judgment: obscures the requested successful single ID.
- Keep warning-only recovery: verified: #1368 Expected and #1338 Expected require failed
  entries on stdout and exit 11 for both affected paths.

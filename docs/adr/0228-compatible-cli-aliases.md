# ADR 0228: Bridge CLI naming differences with visible aliases

## Status

Accepted

## Context

Issue #1373 requests compatible user-name and template-platform spellings.
Operator decision D170 approves aliases while preserving established names
and stored template keys. ADR0034 leaves template persistence unchanged.

## Decision

Keep user create --full-name and update --real-name as their declared names;
expose the inverse spelling as a visible alias. Keep template save/update
--rep-platform with a visible --platform alias. Both names address one clap
argument; supplying both follows duplicate-argument rejection.
The template key remains rep_platform; --clear field names remain unchanged.

## Consequences

Help exposes the compatible spellings without a second translation layer.
Stored templates require no migration. Parser relationship constraints remain
at their existing shared or resource-specific clap owners.

## Considered & rejected

- Rename the established declarations: judgment: exceeds compatible naming repair.
- Normalize names in command handlers: judgment: duplicates clap ownership.
- Leave names unchanged: verified: #1373 explicitly requires the aliases.

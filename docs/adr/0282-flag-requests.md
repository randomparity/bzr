# ADR 0282 — List visible flag requests by direction

## Status

Accepted for [#1506](https://github.com/randomparity/bzr/issues/1506#issuecomment-8130789811).

## Context

A search for the setter or requestee returns bugs. One bug can contain several requests,
including flags on attachments. The user wants the age of the current request.

## Decision

Add `bug requests`. Default to incoming for the authenticated caller. Accept a named login
and incoming, outgoing or both. Emit one row per matching pending flag per selected
direction, including two for a self-request in both directions. An outgoing request
without an addressee has a null other party. Sort by flag modification date, oldest first.

Use REST for the advanced actor search and attachment metadata in each API mode.
Check the current credentials when present. Read flags strictly for this command and
finish the scan before writing results. Surface an unsupported or failed read as an error.

## Consequences

The queue covers what the requesting account can see. It needs REST and, on servers
without native identity lookup, a configured email for credential verification.
A named login selects the queue, without granting that account's permissions.
Attachment metadata costs one extra read per distinct candidate bug. Separate observations
can race with edits or permission changes. The date records the last change to the flag.

## Considered & rejected

- **Keep bug my alone.** verified: at 3d426874, src/commands/bug/my.rs searches
  assignee, creator and CC. None identifies the parties to a pending flag.
- **Use the creation date.** judgment: a reused flag can make a renewed request look old.
  The operator chose the last change.
- **Reuse view decoding unchanged.** verified: at 3d426874, src/types/attachment.rs
  defaults absent flags to an empty list. That would hide missing evidence.
- **Add a second transport.** judgment: two implementations of advanced search and
  strict attachment correlation add avoidable complexity. REST already serves raw
  search filters across modes (ADR 0032).

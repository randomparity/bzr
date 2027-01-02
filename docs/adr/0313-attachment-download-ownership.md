# ADR 0313: Check bug ownership before downloading attachments

## Status

Accepted (2027-01-01) for #1533. Extends [ADR 0256](0256-attachment-list-multi-id.md)
to downloads. Its list behavior stands.

## Context

The batch result names the requested bug, but the download directory comes from
each attachment's metadata. A nonstandard server or proxy can omit the requested
bug or mix records from different bugs.

## Decision

Use the same checked metadata lookup as `attachment list` for each `--bug`.
Require an explicit matching `bug_id` on each selected record, including obsolete
ones. Finish these checks before filtering the list or fetching any file.

## Consequences

A missing bug entry, a conflicting owner or an absent owner fails that target
without files. Other targets continue and the batch exits 11. An acknowledged
empty list still succeeds. The existing REST flat format remains supported.
This check cannot detect consistent but false metadata.

## Considered & rejected

- **Keep checking at write time.** verified: at `f827e7a7`,
  `src/commands/attachment/download.rs` filters before writing and checks only
  that the owner is present. Earlier records could already be on disk.
- **Infer a missing owner.** verified: the approved scope of #1533 preserves
  the download error even though ADR 0256 allows inference for listing.
- **Change public `get_attachments`.** verified: #1533 excludes that behavior.
- **Duplicate the transport checks in download.** judgment: maintaining two
  policies for the same envelope would invite divergence.

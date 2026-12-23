# 0244 — Report truncation in JSON metadata and NDJSON stderr events

## Status

Accepted, 2026-12-23. Issue #1331; operator D21/D22/D23/D240 and its
[approved scope](https://github.com/randomparity/bzr/issues/1331#issuecomment-7986875771).

## Context

Bugzilla search has no total-match count. The CLI already detects additional
rows by overfetching and detects traversal caps, but exposes that evidence only
as prose. Combined my queries have independent overlapping category windows.

## Decision

Add optional top-level `meta` beside unchanged JSON `data`; use schema version
4.0.10 under ADR0007's additive patch policy. Search-backed results and bug links
include boolean `truncated` on complete and incomplete JSON results. Searches
include applicable effective request limit/offset and a next_offset only on
truncation. Links include their cap, with no cursor. Combined my results include
aggregate truncation and independent named category metadata, no global cursor.

Truncated NDJSON emits one automatic `event: truncated` metadata record on stderr,
replacing prose even without --progress; stdout rows stay bare. Combined table
output recommends --paginate without implying a union continuation offset.

## Consequences

Consumers can distinguish observed truncation without English parsing. Existing
.data and NDJSON stdout readers retain their shapes. Envelope-schema validators
must accept the additive meta field. The flag describes existing detection evidence,
not a server snapshot or a guarantee against silent server-side result clamps.
The envelope remains owned by output formatting; paging policy stays in search.

## Considered & rejected

- **Keep prose only.** verified: issue #1331 Expected requires programmatic
  truncation evidence, so this does not meet the requested contract.
- **Use explicit progress only.** verified: operator D22 requires automatic NDJSON
  truncation events without --progress; JSON additionally requires metadata.
- **Wrap NDJSON rows.** verified: accepted ADR0007 Decision2 keeps NDJSON records bare.
- **One cursor for combined my.** judgment: an overlapping union of independently
  queried categories has no truthful shared numeric continuation from this result.
- **Optional metadata only when truncated.** verified: operator D240 requires
  true or false for the affected JSON result commands.

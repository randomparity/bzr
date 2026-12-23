# 0243 — Align all-unknown bug-view fields with exit 7 in the next major

## Status

Accepted; scheduled for the next major release, not implemented by this record.

## Context

[Issue #1380](https://github.com/randomparity/bzr/issues/1380) separates the
current `bug view` projection contract from its future alignment.
[ADR 0010](0010-uniform-fields-projection.md) deliberately left bug verbs
unchanged while giving generic resource projection strict input validation.
Today a successful single-ID JSON bug view with only unknown `--fields` tokens
warns on stderr, returns an empty object in `data`, and exits 0.

## Decision

In the next major release, `bug view` will reject a `--fields` include list
containing only unknown field names with input-validation exit 7 when projecting
bug records, aligning that case with the list-style bug commands and ADR 0010's
validation contract. The `--web` path continues to ignore field selection.
The runtime change belongs to the next-major maintainers; this documentation
change leaves current behavior intact.

Valid dynamic Bugzilla `cf_*` fields remain valid selections. Their values
need not be present in a particular server response. This decision does not
make a missing dynamic value an unknown field, reject mixed valid/unknown
includes, or change empty projections caused by `--exclude-fields`.

## Consequences

Scripts using exit 0 as evidence of valid include names must inspect stderr
under the current contract. The CLI reference documents that current behavior
separately from this scheduled change. Next-major implementation must preserve
dynamic-field handling while covering the all-unknown include error.

## Considered & rejected

- **Change the exit now.** judgment: the approved next-major timing preserves
  the currently published exit behavior until a breaking release.
- **Keep all-unknown includes permanently lenient.** judgment: a successful empty
  projection can hide misspelled field names from scripts.
- **Reject an include because its dynamic field is absent in the response.**
  judgment: response presence and recognized field selection are different facts.

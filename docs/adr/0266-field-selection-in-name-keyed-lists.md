# ADR 0266: Field selection applies inside the entries of a name-keyed list

## Status

Accepted (2026-12-24)

## Context

ADR 0010 defines `--fields` / `--exclude-fields` as a filter on the top-level keys of an object, or
of each element of an array. `template list` and `query list` print neither: they print one object
whose keys are the names that the user chose. Applied there, the filter would select saved names
instead of fields, and a template named `product` would pass for the field `product`. ADR 0259
plans to print one NDJSON line per entry in the next major, with `name` first.

## Decision

1. For `template list` and `query list`, the selection applies to each entry. Every entry name stays
   in the output, and an entry that has none of the selected fields stays as an empty object.
2. `name` is not a selectable field of these lists: naming it exits 7. The selectable names are the
   keys of an entry.
3. `template show` and `query show` print one record with `name` as an ordinary key, so there `name`
   can be selected and dropped.

The other rules of ADR 0010 apply unchanged.

## Consequences

- The rules hold under ADR 0259: a list line keeps `name` whatever is selected, and an entry
  without the selected fields still has its line.
- With the same flags, `show` can print a record without `name`, and a list cannot. The accepted
  field names of a list are those of `show` without `name`.
- A later command that prints a map keyed by user-chosen names follows rules 1 and 2.
  `config show` does not: its map of servers is a nested value, kept or dropped whole.

## Considered & rejected

- **Leave out an entry that has none of the selected fields.** judgment: the result would look as if
  the template or query did not exist.
- **Accept `name` on the lists and ignore it.** judgment: `--exclude-fields name` would do nothing
  without saying so, and `--fields name` would print only empty objects.
- **Always keep `name` on `show`.** judgment: the caller has just typed the name, so nothing is lost,
  and `product view` and the other single-record reads have no such exception.
- **No selection on the lists.** judgment: they are where a selection saves the most output, and
  #1376 asks for it.

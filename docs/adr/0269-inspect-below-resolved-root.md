# ADR 0269: Inspect installed skills below the resolved root

## Status

Accepted (2026-12-24), under the approved #1471 scope. Partly supersedes ADR 0254: its
rule against following links no longer covers the selected root and its ancestors.

## Context

`skills install` resolves the selected home or project folder and then refuses links below
it. ADR 0254 opens every component from the filesystem root without following links, so
`skills list` reports a valid installation as `foreign` when the folder, or a parent such
as `/home`, is a link.

## Decision

- `inventory_for` resolves the selected root with `Path::canonicalize`, as install does,
  and starts the held no-follow traversal from the result.
- Below the root nothing changes: links and reparse points are never followed and make a
  skill `foreign`.
- When the root cannot be resolved, inspection uses the path as given. A missing root still
  reports `missing`, a dangling or looping link still reports `foreign`, and other
  filesystem errors still surface from the reader.
- Reported paths, and the absolute and Unicode checks, keep using the root as selected.

## Consequences

- Reported paths can differ from those `skills install` prints, which are resolved.
- The user's choice of root now decides which links are trusted. A link swapped after
  resolution is not followed, because the reader still rejects links on the resolved path.
- A linked root whose target cannot be read now yields a filesystem error, as the target's
  own path does, instead of `foreign`.

## Considered & rejected

- **Leave listing unchanged and document it.** judgment: the listing is wrong for every
  system whose `/home` is a link.
- **Report the resolved path.** verified: at 6d753526 on Linux, `--project real/.` reports
  `real/./.claude/...`, so resolving would also change output for unlinked roots.
- **Fail when the root cannot be resolved, as install does.** judgment: a missing root is a
  documented `missing` result, not an error.
- **Let the reader follow links down to the root.** judgment: it adds a second traversal
  mode on two platforms for what one standard-library call does.

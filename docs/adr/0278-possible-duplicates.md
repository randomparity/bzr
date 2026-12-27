# ADR 0278 — Search for duplicate candidates before filing

## Status

Accepted for #1504 on 2026-12-27.

## Context

A reporter may know only a summary. A triager may have a bug number.
The filing skill needs the same check without changing either report.

## Decision

Expose `bzr bug possible-duplicates (--summary TEXT | --id ID) [--product NAME]`.
Use XML-RPC in each API mode. Keep Bugzilla's order and original selection.
Product limits the reports searched. When a matching duplicate points into a
different product, keep the original if Bugzilla returns it. Remove the supplied
ID. Return candidate records with id, summary, status and resolution.

## Consequences

The answer depends on visibility, indexing and server limits. An empty list
means only that the lookup returned no other candidates. Distinguish a summary
without searchable words (7) and missing XML-RPC support (15) from success.
A REST login token cannot authorize the lookup. Filing remains a separate decision.

## Considered & rejected

- **Keep manual search.** verified: #1504 requires a pre-filing check that returns
  the original for a matching duplicate.
- **Use a positional ID and the name duplicates.** judgment: explicit inputs and
  the qualifier make the distinction from a confirmed relationship clearer.
- **Filter originals by product too.** verified: the operator chose visible
  cross-product originals in the [scope decision](https://github.com/randomparity/bzr/issues/1504#issuecomment-8112400296).

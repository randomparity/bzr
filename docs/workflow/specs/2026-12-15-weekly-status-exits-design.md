# Weekly status validation exits

## Problem and scope

Issue #1264 restores the comparison and publication exits specified by the weekly skill and
[ADR 0145](../../adr/0145-embedded-reporting-runtime.md).
The comparison recipe leaks jq's false result as selector status 1. The publisher can exit
127 while constructing its first jq expression. Both paths operate on local evidence.

## Global Constraints

Keep the installed POSIX sh layout, Python 3.9+ byte validator and shared jq predicates.
Keep Rust 1.89.0 and existing targets. No new dependencies, schema or public interface.
Unrelated utility statuses stay with the ADR 0145 reporting owners.

## Success

- The recipe's `validate_snapshot_file` returns 0 on success, 2 for invalid input including
  prohibited keys, 3 for I/O and 4 for unavailable validation. Only selector no-match uses 1.
  Preserve the byte validator result. Mirror `select-baseline.sh` for jq streaming exits
  (1, 4 or 5 → 2, 2 → 3, remaining errors → 4), even in a shell conditional.
- The publisher checks jq before constructing its contract. An absent jq or failed module
  setup exits 4 before publication, with the existing unavailable diagnostic.
- Exercise both regressions on source and installed files. Rebuild via `make skills-test`.

Keep the two call sites and their existing callers. A new executable to share exit translation
would change the installed layout for two local corrections. Mapping only false would still
leak other jq statuses. No new reporting decision is needed.

## Failure model

- Actors and deployments
  - Local users and agents running installed shell recipes, including offline operation.
- Invariants and assets at stake
  - Invalid evidence cannot be classified as missing history. Unavailable validation stops publication.
- Accepted failure classes
  - Changing files between reads fall outside the documented immutable-input requirement.
- Covered elsewhere
  - ADR 0145 owns JSON syntax, prohibited-key policy and selector compatibility.

### Input boundaries

No new or widened boundary. Treat local snapshot data as untrusted. Keep the existing byte
check before streaming original keys through the installed module. Trust installed programs
and documented utilities. The status translation adds no payload to diagnostics. Changes
to the installed programs by other parties fall outside this local execution model.

## Validation

Test the executable shell function in the skill rather than comparing Markdown text.
Use deterministic exit assertions for valid input, prohibited keys, missing input, unavailable
validation and simulated jq stream failures. A private PATH retaining Python and shell tools
isolates absent jq. Run the same checks on the phase 18c installation in phase 18g.

# Shared functional test ID validation

## Problem

The static checker and `test_begin` independently define phase and slug
patterns, format semantic IDs and match duplicates in newline-delimited history.
The static checker also verifies runner-to-disk coverage and call definitions,
including branches that a runtime run can skip.

## Scope

Put the shared patterns, ID formatting and history membership in a source-only
Bash helper beside `lib.sh`. The checker resolves it relative to its own
location, so the supplied repository root remains a runner and phase input.
Share the regex definitions in the callers’ existing locales: C for the
checker, inherited for runtime. The static checker keeps runner
coverage, canonical binding, phase ownership and literal call checks. Runtime
keeps argument validation, failure status, diagnostic wording and the current
point at which it records an ID relative to rendering the preceding result.
Keep the newline-delimited history that #1049 carries across phases. Update
the functional runtime environment, regular config and comparison config
fixture copy lists and the shell lint inputs. Phase execution stays with
#1049. Integration with #1049 must include the helper in its new phase fixture.

### Failure model

The static guard rejects invalid definitions and missing phase coverage
without starting a server. It inventories regular and standard comparison
phases. RHBZ’s dynamic IDs keep their runtime coverage. Duplicate declarations
in mutually exclusive branches still fail the guard. Runtime rejects malformed
calls and duplicate executed IDs with status 2 before changing test state.
Different phases and the comparison prefix remain
distinct namespaces. The helper uses Bash 3.2 builtins and adds no processes.

## Success

Use shared patterns, canonical formatting and membership while preserving the
checks unique to each entry point and the ID history consumed by phase isolation.

## Validation

- focused-test: Extend `tools/check-functional-test-ids-tests.sh` with a duplicate
  in exclusive branches, an allowed repeated slug across phases and a rejected
  duplicate attempt with a pending comparison PASS. A duplicate must keep the
  pending result intact and produce no stdout. The next accepted call renders
  that result before its own header. Disable duplicate checking and move
  rendering before validation to prove rejection and output failures, then
  restore and run `make check-functional-test-ids` under native Bash 3.2.
- focused-test: Run `make check-shell`, the configuration-isolation fixtures and
  the real Bugzilla functional runner to verify the source wiring. Remove the
  helper from a fixture copy list to verify the affected runner fails to load.
  Exercise an ID through each comparison entry point in the config fixture.

# Keep Git fixture writes out of the caller's worktrees

## Problem

A Git hook can export a linked worktree's Git directory. In #1251, fixture initialization
changed the repository's shared `core.bare`. Changing the working directory alone leaves
the hook's environment in force.

## Scope and success

- C1. Filter inherited `GIT_*` names from direct fixture commands in the Python comparison
  tests. Scope the same filter to the test module so Git reads inside comparison code
  also see the intended checkout. Restore the process environment on module cleanup.
- C2. Clear the same prefix at entry to both Bash test scripts so the hook and changelog
  generator inherit the fixture context. A list of familiar variables misses other
  destinations such as `GIT_OBJECT_DIRECTORY` and `GIT_TRACE`.
- C3. Exercise the three suites under a disposable linked worktree's environment.
  Require success, unchanged shared config (including `core.bare`) and index, and no
  trace output to the supplied file. The audit found four Python initializations
  (two source state cases, checkout and nested repo) and one in each shell suite.

Keep the filter local to each test entry point. Moving it into the comparison tool, hook
or generator would change ordinary use and still miss fixture construction.

## Global Constraints

Use existing Python unittest, Git, Bash, jq and Make on macOS and Linux.
Keep Bash 3.2 compatibility and existing entry points. Add no dependencies.

## Failure model

- Actors and deployments
  - Developers and CI invoking these suites directly or from hooks.
- Invariants and assets at stake
  - No caller repository writes through inherited Git variables, even if a test fails.
  - The fixture's own checkout and staged files remain available to descendants.
- Accepted failure classes
  - Missing test tools can fail the suite visibly. Silently skipping would hide the defect.
- Covered elsewhere
  - None.

## Threat model

- Boundaries. Existing test processes inherit local environment values. The regression
  adds child invocations with temporary paths. No production boundary widens.
- Actors. Treat inherited Git settings as unreliable even from a trusted developer.
- Controls. Drop Git variables by name before use. Pass paths as arguments, report child
  failures and let temporary directory cleanup remove the disposable caller.
- Out of scope. A compromised Git executable or hostile system configuration already
  controls local execution independently of the inherited variables in #1251.

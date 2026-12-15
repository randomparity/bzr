# RHBZ comparison binary selection

## Problem

In #1250, Make inserts the selected binary into a shell command. The shell
expands dollar signs in the pathname, and the target builds a release even
when the caller already supplied a binary.

## Scope

Extend the Makefile’s existing literal environment export and conditional
release prerequisite to `functional-compare-rhbz`. Remove the recipe’s inline
assignment. Mark the target phony so a same-named file cannot skip the runner.
Escaping a second copy would duplicate the selection rule.
Ownership stays with Make and the existing runner. Preserve the isolated
reset, run and stop sequence from ADR 0073.

### Failure model

- Actors and deployments — Developers and CI running GNU Make on macOS or Linux.
- Invariants and assets at stake — The runner receives the selected path intact.
  The default comparison uses a freshly requested release.
- Accepted failure classes — None.
- Covered elsewhere — The RHBZ runner checks executable availability.
  GNU Make processes command-line assignments under its existing syntax.

## Success

For #1250, a nonempty environment `BZR_COMPARE_BIN` reaches the RHBZ
runner unchanged, including spaces and dollar signs, without invoking
`release`. With the variable unset or empty, Make builds the release before
running the comparison and leaves the runner’s fallback in effect.

## Validation

Replace the obsolete Make recipe checks in `tests/functional/pybz/container-tests.sh`
with behavior checks in the existing Python Make fixture. Keep runner and workflow checks.

- Mode: focused-test — Supplied path and skipped build. Expect a changed
  path or unexpected Cargo call on the original recipe. Include a same-named
  file to expose a skipped runner when the release prerequisite disappears.
- Mode: focused-test — Default release selection. Removing the prerequisite
  must fail the unset and empty cases because no release build precedes the runner.

Run both with
`python3 tests/functional/pybz/test_comparison_artifacts.py CargoArtifactTests.test_rhbz_binary_selection`.
Confirm both paths against a real server with `make functional-compare-rhbz`.

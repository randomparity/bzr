# Deduplicate MSRV test execution (#1007)

## Problem

MSRV and Test run the same full suite on Ubuntu with Rust 1.89.0. The pinned
Rust action embeds that version; several CI comments incorrectly say stable.

## Scope

One CI unit: retain MSRV as test owner and replace Test's duplicated checkout,
packages, toolchain, cache, and test steps with a dependent result check.
Preserve both required check names. Run Test with `if: always()` and
`needs: msrv`; pass the prerequisite result through an environment variable.
Its Bash step accepts only `success`, failing for every other result.
Correct CI action comments to 1.89.0 and the local toolchain explanation.
Release/stable policy and branch protection remain operator-owned, as approved
by the operator's “approve” decision in the campaign dispatch.
No compiler, action pin, dependency, instruction, or runtime behavior changes.
Authority: #1007, parent #999, and frozen scope q1007-aabd6f06.

### Failure model

CI on pushes and pull requests to main: failed, skipped, or cancelled MSRV must
never produce a successful Test result. Test executes after prerequisite
completion; cancellation may terminate the workflow and cannot imply success.
Toolchain drift outside these two local files remains operator-owned.

## Success

MSRV and Test names remain unchanged; exactly one of these jobs executes
`cargo test --locked --features test-helpers`. Test reflects success only after
MSRV succeeds. Toolchain comments match the existing pinned 1.89.0 action.

## Validation

- Mode: focused-test. A private Ruby YAML contract probe checks job names,
  unique test execution, `needs`, `always()`, and environment wiring, then runs
  the extracted Bash gate for success/failure/cancelled/skipped/empty results.
  Require an unconditional step with failure propagation; mutate
  `continue-on-error` to prove this assertion fails.
  Expected red: existing Test lacks its prerequisite; green command:
  `ruby .agent/sdd/ci-contract.rb`. Mutate gate acceptance to prove rejection.
- Mode: task-test-not-applicable. Human toolchain comment corrections have no
  executable effect; inspect against the SHA-pinned action source and local
  toolchain file instead of asserting prose.
- Run `actionlint .github/workflows/ci.yml`, `zizmor .github/workflows/ci.yml`,
  `make lint`, and the full default-container `make functional-test` tier.
  The mandatory push hook owns the final full local suite; use a Cargo wrapper
  to execute the locked, test-helpers command through its `make test` recipe.
  GitHub CI verifies the actual dependent job on the published commit.

# Portable comparison SHA-256

## Problem

Issue #1134: attachment comparisons require `shasum`, while RHBZ provenance requires
`sha256sum`. Failed substitutions in equality expressions can accept different bytes.

## Scope

One comparison-harness unit introduces a comparison-owned SHA-256 helper, preferring
`sha256sum` and falling back to `shasum -a 256`. Both host runners check availability
before container operations. Attachment comparisons capture each digest successfully
before equality; RHBZ provenance uses the same helper. `make setup` checks availability
with an `ensure-checksum-prereq` target and gives an installation remedy when absent.
No installer policy changes. #1048 owns readiness, #1049 phase state, #1050 broad
comparison consolidation, and #1051 test IDs. No ADR or migration is needed.

### Failure model

Supported hosts provide either checksum command through PATH. Missing commands, failed
hashing (including partial output), and malformed/empty successful output must fail.
Different bytes must fail attachment comparison. Host command compromise and unrelated
server/proxy behavior are outside this repair. Helpers and fixtures preserve exit status
without relying on `errexit` or `pipefail` at conditional call sites.

## Success

Both SHA-256 implementations produce the same validated digest. A broken preferred tool
fails rather than silently falling back. Missing tools name both supported alternatives.
Failed digest calls cannot become successful equality. Setup and each runner reject
missing tools early. Existing installer behavior and comparison test IDs remain intact.

## Validation

- focused-test: `tools/compare-sha256-tests.sh` covers sha256sum-only, shasum-only,
  preference, neither, command failure/partial output, malformed output, differing bytes,
  and the real setup prerequisite. Red: missing helper or incorrect status/digest.
  Green: `bash tools/compare-sha256-tests.sh`, also executed by `make check-shell`.
- focused-test: `tests/functional/pybz/container-tests.sh` extends attachment fixtures
  with failing digest commands. Red: public or either private download incorrectly passes.
  Assert FAIL for each affected existing ID, including private REST and XML-RPC.
  Green: `bash tests/functional/pybz/container-tests.sh`.
- focused-test: `tools/compare-config-isolation-tests.sh` stages the helper for both
  real runners; shasum-only RHBZ provenance must hash the selected executable and
  stop before phases on hash failure. Red: wrong digest/status; green: `make test-one
  T=comparison_runners_isolate_inherited_config`.
- Integration: `make lint`, `make functional-compare-all`, minimum `make functional-test`,
  and the mandatory pre-push `make test`. Record first runs and actual limitations.

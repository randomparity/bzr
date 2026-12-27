# Share JSON contexts across resource command tests

## Problem

Repeated context setup hides the command and its assertions (#1542). The shared
`json_context` in `src/test_helpers.rs` already selects JSON, leaves server and API
selection at their defaults and copies the caller's explicit config path (ADR-0002).

## Approach

Import that helper and replace only equivalent inline context arguments under
`src/commands`. Keep actions, error handling and captured writers local. A wrapper
around execution would hide the entry point and require different signatures.

At `ef2440ff`, 129 fully qualified calls pass `config_path` or its clone. The same
defaults appear in 21 relative calls, one component call using `config` and one
template helper taking a borrowed path. Keep separate contexts, additional
options such as dry-run, other formats and calls without an override unchanged.
Bug, query and attachment upload tests belong to #1541, #1543 and #1544.

## Global Constraints

Keep Rust 1.89.0, existing dependencies, production behavior, platform gates,
test names, CI policy and functional coverage unchanged (#1540, #1542).

## Failure model

- Actors and deployments — developers and CI running Rust tests in parallel.
- Invariants and assets at stake — isolated config, distinct cases, request and output checks.
- Accepted failure classes — none.
- Covered elsewhere — the functional suite checks live Bugzilla behavior.

## Success and validation

- Map the 152 substitutions by file, function and call order. Preserve each
  entry point, action, format, path, context option, mock, request matcher and
  count, writer, stdout, stderr and error assertion (#1542). Report retained cases
  and net line savings including helper edits.
- On base and candidate, inject an incorrect JSON envelope version and require
  the same named output assertion failures across the 11 resource families.
  Restore the fault and verify green (#1542).
- Compare production file and line pairs hit in equivalent locked workspace
  all-feature LCOV runs on one platform and toolchain. Require no lost hits.
  Pass focused checks, `make lint`, `make test` and `make functional-test` (#1542).

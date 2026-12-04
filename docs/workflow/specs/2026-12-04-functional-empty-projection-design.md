# Avoid projecting empty functional stdout

## Problem

The functional harness uses `jq` to detect the JSON envelope even when a command
produces no stdout. The Bugzilla 5.0 baseline at `ae7105e3` observed 1,031 probes,
of which 157 read zero bytes, and 798 separate payload projections. See #1098.

## Scope

For a readable, zero-byte regular capture, `_project_envelope` truncates projected
stdout with the Bash `:` builtin. The three bzr wrappers and `_run_pybz_command`
keep their capture files, exit status and stderr. The envelope probe and
passthrough still handle nonempty input, including JSON selected implicitly
by a raw caller.

The comparison image keeps resolving its mutable Python base. Three warm BuildKit
runs at #1142's `a5ea2027` spent 0.272, 0.296 and 0.304 seconds with both RUN layers
cached. This change needs no matrix handoff, comparison helper move or phase-state
change, which belong to #1142, #1050 and #1049 respectively.

### Failure model

Local and CI runs own separate capture files. CLI failures may emit either empty
or nonempty stdout, with stderr captured separately. Missing and unreadable input
keeps the existing fallback, and a failed destination write propagates from the
builtin. Concurrent modification of one run's private captures is outside the
ownership model. The comparison executables and image lifecycle keep their owners.

## Success

Each zero-byte capture clears previously projected stdout and saves one `jq` and
one `cp` execution. Raw bytes, nonempty projections, exit status and stderr retain
the existing behavior. The metric counts processes and makes no wall-time claim.

## Validation

- Mode: focused-test. Run this probe from the checkout root. The previous helper
  reports `jq=1 cp=1`. Skipping truncation leaves the stale bytes in place.

  ```bash
  bash <<'PROBE'
  set -euo pipefail
  SCRIPT_DIR="$PWD/tests/functional"
  source "$SCRIPT_DIR/lib.sh"
  jq_calls=0 cp_calls=0
  jq() { jq_calls=$((jq_calls + 1)); command jq "$@"; }
  cp() { cp_calls=$((cp_calls + 1)); command cp "$@"; }
  printf 'stale\n' >"$BZR_STDOUT"
  _project_envelope
  printf 'jq=%s cp=%s\n' "$jq_calls" "$cp_calls"
  [[ -f $BZR_STDOUT && ! -s $BZR_STDOUT && $jq_calls == 0 && $cp_calls == 0 ]]
  PROBE
  ```

- Mode: focused-test. `make functional-test` on default Bugzilla exercises
  phase `18a-json-envelope` with projected credentialless JSON and empty projected
  stdout after a nonempty capture. The stale-output case fails if truncation is
  omitted. Compare matching phase sets and expect one fewer projection probe
  per readable empty regular capture.

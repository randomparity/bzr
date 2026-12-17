# Sequential matrix implementation (#1387)

Expected implementation size: 300–420 changed lines (M frozen complexity).
Branch feat/functional-memory-1387; BASE_BRANCH main, fork01153258.
Fixed denominator250 from live #1387/run-all-versions45 assessment. Full-spec;
Cast tightly coupled unit. Existing init proof and local guards passed at
f0235077; functional acceptance failed2259pass8fail31skip. No deferrals.
Current37f7b9db differs only in two Markdown version references. No baseline
claim supersedes the reproduced functional failure. Decision57 authorizes the
sequencing correction; retain actual evidence and do not retry transfers.
Guardrails: make lint; make check-commit; make functional-test-all with separate
VM grant. Only Decision 58 AGENTS.md runtime paragraph and no Makefile edits; private images are reused.

## Task 1: Cover and replace scheduling

Files: tools/functional-matrix-tests.sh (new), tools/functional-runtime-env-tests.sh,
tests/functional/run-all-versions.sh. Interfaces: existing setup start/stop,
run-tests.sh exit status; new self-test invoked by existing runtime-env gate.
Verification: Mode: focused-test. Test actual scheduler against mock boundaries;
seven cases cover exact no-overlap order, KEEP, one build/prebuilt reuse,
startup/suite/stop/build failures and deferred TERM cleanup.
Red: bash tools/functional-matrix-tests.sh exits nonzero on current concurrent
runner because expected complete serial ordering/exit0 is violated.
Green: same command exits0 with seven cases. Deliberately bypass cleanup_current
in record_version; same command must fail, then restore and pass.

Create this complete self-test first and observe the expected red:

```bash
#!/usr/bin/env bash
# Run the actual matrix scheduler with fake lifecycle, suites, and compilation.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
matrix_pid=''
# shellcheck disable=SC2329 # Invoked by the EXIT trap.
cleanup_fixture() {
  if [[ -n $matrix_pid ]]; then
    : >"$workspace/release"
    wait "$matrix_pid" 2>/dev/null || :
  fi
  rm -r "$workspace"
}
trap cleanup_fixture EXIT
runner="$workspace/checkout/tests/functional"
mkdir -p "$runner" "$workspace/bin" "$workspace/checkout/target/release"
cp "$root/tests/functional/run-all-versions.sh" "$runner/"
export TRACE="$workspace/trace" ACTIVE="$workspace/active" FIXTURE="$workspace"
export BZR_FUNC_KEEP=1
cat >"$workspace/bin/cargo" <<'STUB'
#!/bin/bash
set -euo pipefail
[[ $* == 'build --release' ]] || exit 90
echo build >>"$TRACE"
[[ $CASE != build-failure ]] || exit 25
printf '#!/bin/sh\nexit 0\n' >target/release/bzr
chmod +x target/release/bzr
STUB
cat >"$runner/setup-bugzilla.sh" <<'STUB'
#!/bin/bash
set -euo pipefail
printf '%s:%s\n' "$1" "$BZR_BZ_VERSION" >>"$TRACE"
if [[ $1 == start ]]; then
  [[ ! -e $ACTIVE ]] || { echo overlap >>"$TRACE"; exit 91; }
  printf '%s' "$BZR_BZ_VERSION" >"$ACTIVE"
  [[ $CASE != start-failure || $BZR_BZ_VERSION != bz52 ]] || exit 17
else
  [[ $CASE != stop-failure || $BZR_BZ_VERSION != bz52 ]] || exit 19
  [[ $(cat "$ACTIVE") == "$BZR_BZ_VERSION" ]] || exit 92
  unlink "$ACTIVE"
fi
STUB
cat >"$runner/run-tests.sh" <<'STUB'
#!/bin/bash
set -euo pipefail
[[ $BZR_FUNC_KEEP == 1 && -x $BZR_BIN ]]
[[ $(cat "$ACTIVE") == "$BZR_BZ_VERSION" ]]
printf 'run:%s\n' "$BZR_BZ_VERSION" >>"$TRACE"
if [[ $CASE == term && $BZR_BZ_VERSION == bz50 ]]; then
  : >"$FIXTURE/ready"
  for ((tick=0; tick<500; tick++)); do
    [[ ! -e $FIXTURE/release ]] || break
    sleep 0.02
  done
  [[ -e $FIXTURE/release ]] || exit 98
fi
printf 'end:%s\n' "$BZR_BZ_VERSION" >>"$TRACE"
[[ $CASE != suite-failure || $BZR_BZ_VERSION != bz52 ]] || exit 23
STUB
chmod +x "$workspace/bin/cargo" "$runner/"{setup-bugzilla,run-tests}.sh
export PATH="$workspace/bin:$PATH" CASE=''

run_case() {
  CASE=$1
  local expected=$2 actual=0
  : >"$TRACE"
  if [[ -e $ACTIVE ]]; then unlink "$ACTIVE"; fi
  BZR_BIN="$workspace/checkout/target/release/bzr" \
    bash "$runner/run-all-versions.sh" >"$workspace/out" 2>"$workspace/err" || actual=$?
  if [[ $actual != "$expected" ]]; then
    cat "$workspace/out" "$workspace/err" >&2
    echo "$CASE: expected exit $expected got $actual" >&2
    exit 1
  fi
}

expected_success() {
  local ver
  for ver in bz50 bz52 bz53; do
    printf 'start:%s\nrun:%s\nend:%s\nstop:%s\n' "$ver" "$ver" "$ver" "$ver"
  done
}
run_case success 0
{ echo build; expected_success; } >"$workspace/expected"
diff -u "$workspace/expected" "$TRACE"
for ver in bz50 bz52 bz53; do grep -Fq "$ver: PASSED" "$workspace/out"; done
run_case prebuilt 0
expected_success >"$workspace/expected"
diff -u "$workspace/expected" "$TRACE"
run_case suite-failure 1
diff -u "$workspace/expected" "$TRACE"
grep -Fq 'bz52: FAILED' "$workspace/out"
grep -Fq 'bz53: PASSED' "$workspace/out"
run_case start-failure 1
sed '/^run:bz52$/d; /^end:bz52$/d' "$workspace/expected" >"$workspace/start-expected"
diff -u "$workspace/start-expected" "$TRACE"
grep -Fq 'bz52: FAILED (container start)' "$workspace/out"
run_case stop-failure 1
printf '%s\n' start:bz50 run:bz50 end:bz50 stop:bz50 \
  start:bz52 run:bz52 end:bz52 stop:bz52 stop:bz52 >"$workspace/stop-expected"
diff -u "$workspace/stop-expected" "$TRACE"
grep -Fq 'bz53: NOT RUN' "$workspace/out"
unlink "$workspace/checkout/target/release/bzr"
run_case build-failure 25
[[ $(cat "$TRACE") == build ]]
# Restore the prebuilt fixture for the signal case.
printf '#!/bin/sh\nexit 0\n' >"$workspace/checkout/target/release/bzr"
chmod +x "$workspace/checkout/target/release/bzr"
CASE=term
: >"$TRACE"
BZR_BIN="$workspace/checkout/target/release/bzr" bash "$runner/run-all-versions.sh" \
  >"$workspace/out" 2>"$workspace/err" &
matrix_pid=$!
for ((tick=0; tick<250; tick++)); do
  [[ ! -e $workspace/ready ]] || break
  sleep 0.02
done
[[ -e $workspace/ready ]]
kill -TERM "$matrix_pid"
: >"$workspace/release"
actual=0
wait "$matrix_pid" || actual=$?
matrix_pid=''
[[ $actual == 143 ]]
printf 'start:bz50\nrun:bz50\nend:bz50\nstop:bz50\n' >"$workspace/term-expected"
diff -u "$workspace/term-expected" "$TRACE"
printf 'Functional matrix sequencing checks passed (seven cases).\n'

```

Replace the complete matrix runner with:

```bash
#!/bin/bash
# Run complete version suites serially, reclaiming each server before the next.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
VERSIONS=("bz50" "bz52" "bz53")
START_FAILED=99
FAILED=0
SHUTDOWN_FAILED=0
ACTIVE_VERSION=''
RESULTS=()

cleanup_current() {
  [[ -n "$ACTIVE_VERSION" ]] || return 0
  if BZR_BZ_VERSION="$ACTIVE_VERSION" "$SCRIPT_DIR/setup-bugzilla.sh" stop; then
    ACTIVE_VERSION=''
    return 0
  fi
  echo "ERROR: shutdown of $ACTIVE_VERSION was not verified; no next version will start." >&2
  return 1
}

# shellcheck disable=SC2329 # Invoked by the EXIT trap.
cleanup_on_exit() {
  local status=$?
  trap - EXIT
  if ! cleanup_current && [[ $status == 0 ]]; then status=1; fi
  exit "$status"
}
trap cleanup_on_exit EXIT
# Bash waits for the foreground suite before running the trap and its teardown.
trap 'exit 143' TERM
trap 'exit 130' INT

if [[ -z "${BZR_BIN:-}" || ! -x "$BZR_BIN" ]]; then
  echo 'Building release binary...'
  (cd "$REPO_ROOT" && cargo build --release)
  export BZR_BIN="$REPO_ROOT/target/release/bzr"
fi

run_version() {
  export BZR_BZ_VERSION="$1"
  "$SCRIPT_DIR/setup-bugzilla.sh" start || return "$START_FAILED"
  "$SCRIPT_DIR/run-tests.sh"
}

record_version() {
  local ver=$1 status=0
  ACTIVE_VERSION=$ver
  echo ""
  echo "Tests for $ver"
  if run_version "$ver"; then status=0; else status=$?; fi
  if ! cleanup_current; then
    RESULTS+=("$ver: FAILED (container shutdown)")
    FAILED=1
    SHUTDOWN_FAILED=1
    return 0
  fi
  case "$status" in
  0) RESULTS+=("$ver: PASSED") ;;
  "$START_FAILED") RESULTS+=("$ver: FAILED (container start)"); FAILED=1 ;;
  *) RESULTS+=("$ver: FAILED"); FAILED=1 ;;
  esac
}

echo "Running ${VERSIONS[*]} sequentially with verified shutdown between versions."
for ver in "${VERSIONS[@]}"; do
  if [[ $SHUTDOWN_FAILED == 1 ]]; then
    RESULTS+=("$ver: NOT RUN (previous container shutdown failed)")
  else
    record_version "$ver"
  fi
done
echo ''
echo 'Multi-Version Summary'
printf '  %s\n' "${RESULTS[@]}"
exit "$FAILED"

```

Append `bash "$ROOT/tools/functional-matrix-tests.sh"` to the existing runtime-env
self-test. Run bash tools/functional-runtime-env-tests.sh: existing environment,
init and new seven matrix cases green. Run shellcheck -s bash on the three new/
changed shell files and existing sourced container-env.sh where applicable;
shfmt -d -i 2 tools/functional-matrix-tests.sh and bash -n on the matrix runner.
Expected no warnings/syntax/format errors. Run canonical make lint and
make check-commit before the behavior commit; inspect the diff and retain hooks.

## Task 2: Document, measure and deliver

Files: tests/functional/README.md and AGENTS.md:246–252 runtime paragraph only. Interfaces unchanged make functional-test-all
and BZR_FUNC_KEEP; no new knob or server setting.
Verification: Mode: task-test-not-applicable. README prose explains the executable
contracts covered in Task1. The approved agent runtime paragraph is process guidance: it
describes scheduling and observed cost without changing a testing obligation; no
meaningful executable prose assertion would validate its truth.
Replace quick-start concurrency comments with sequential full-version execution
and verified teardown. Explain matrix always removes each container despite
KEEP; startup/suite failures still aggregate after cleanup, while unverified
shutdown stops subsequent starts and reports their coverage as not run.

After explicit VM grant, run original make functional-test-all with current
checkout release binary and private existing all-three source images, unchanged
fixtures/modes/assertions and no transfer retries. Record exact tested commit,
binary checksum/version, guest OOM before/after/kernel and per-container memory/
parentage/recycling evidence before teardown; verify own containers removed and
observer ended. Expect exit0 and no new guest/container OOM kills; report observed
duration rather than the earlier stale-image estimate. A residual failure returns
to the operator with evidence; no additional pool/host policy is authorized.

After a successful full run, replace only the approved AGENTS runtime paragraph:
describe sequential version execution, use the observed real seconds rounded up
to minutes with its actual image/build context, and retain the additional-time
warning for builds/slower hosts; retain the existing mod_perl/stale-CGI rebuild
guidance. Do not alter adjacent mandatory testing bullets
or the earlier host/target or command instructions. Verify the AGENTS diff has
only that original paragraph as its changed hunk against base blob
f1c5f5f793cb1c3e9cf22252cbf7d3565dca628c. No fabricated prose snapshot test.

Assembled-branch validation is these real functional and local guards. Reconcile
actual diff contracts to focused and prose modes, commit logical changes, retain
Forge result then branch/security reviews and CI. Hand off without merging.
Cleanup removes only this run's private observer/shim resources, never shared
images or another checkout. No deferred acceptance criteria or new issues.

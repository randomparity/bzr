#!/usr/bin/env bash
# Exercise the real phase loop without a Bugzilla container.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
phase_runner_pid=''
driver_cleanup() {
  if [[ -n $phase_runner_pid ]]; then
    : >"$workspace/trace.release"
    wait "$phase_runner_pid" 2>/dev/null || :
  fi
  rm -r "$workspace"
}
trap driver_cleanup EXIT
runner="$workspace/repo/tests/functional"
mkdir -p "$runner/phases"
cp "$root"/tests/functional/{run-tests,lib,container-env,test-ids}.sh "$runner/"
for phase in "$root"/tests/functional/phases/*.sh; do
  printf ':\n' >"$runner/phases/${phase##*/}"
done
# All eighteen clone/compound checks should skip when BUG3 is absent. An inherited CLONE_ID
# must never cause a lookup against a caller's unrelated fixture.
cp "$root/tests/functional/phases/10-bug-clone.sh" "$runner/phases/"
export CLONE_ID=9876
export TRACE="$workspace/trace" CASE='' BZR_FUNC_PORT=1234
unset BZR_FUNC_KEEP BZR_BIN
cat >"$runner/setup-bugzilla.sh" <<'SH'
#!/bin/bash
set -euo pipefail
[[ $1 == stop ]] || exit 1
printf 'parent-cleanup\n' >>"$TRACE"
SH
chmod +x "$runner/setup-bugzilla.sh"
cat >"$runner/phases/00-build.sh" <<'SH'
BZR_BIN=$'path with spaces\n\n'
export BZR_BIN
case "$CASE" in
fatal|configfail|capturefail)
  _tls_cleanup() { echo child-cleanup >>"$TRACE"; return 17; }
  redhat_shape_stop() { echo redhat-cleanup >>"$TRACE"; return 19; }
  exit 23 ;;
empty) exit 0 ;;
noclobber) set -C; FUNC_CONFIG_DIR="$TRACE.nonexistent" ;;
huge) PASS_COUNT=9223372036854775807 ;;
overflow) SKIP_COUNT=18446744073709551616 ;;

strict) test_begin fatal "fatal assertion"; BZR_EXIT=5; assert_success ;;
badcounter) trap 'printf "%s\0" wrong 0 0 ids bin >"$FUNC_CONFIG_DIR/phase-state"' EXIT ;;
short) trap 'printf "%s\0" 1 0 >"$FUNC_CONFIG_DIR/phase-state"' EXIT ;;
extra) trap 'printf "%s\0" extra >>"$FUNC_CONFIG_DIR/phase-state"' EXIT ;;
partial) trap 'printf dangling >>"$FUNC_CONFIG_DIR/phase-state"' EXIT ;;
term)
  trap 'echo child-cleanup >>"$TRACE"' EXIT
  printf 'ready\n' >>"$TRACE"
  for ((tick=0; tick<500; tick++)); do
    [[ ! -e $TRACE.release ]] || break
    sleep 0.02
  done
  [[ -e $TRACE.release ]] || exit 98 ;;
esac
test_begin first "first"; test_pass
export PRIVATE_EXPORT=leak
scratch_variable=leak
phase_function() { :; }
cd /
SH
cat >"$runner/phases/01-config.sh" <<'SH'
echo next-phase >>"$TRACE"
[[ ${PRIVATE_EXPORT+x}${scratch_variable+x} == '' && $PWD != / ]] || exit 1
! declare -F phase_function >/dev/null || exit 1
[[ $BZR_BIN == $'path with spaces\n\n' && $PASS_COUNT == 1 ]] || exit 1
[[ $(bash -c 'printf "%sX" "$BZR_BIN"') == $'path with spaces\n\nX' ]] || exit 1
[[ $SEEN_TEST_IDS == $'\n00-build/first\n' ]] || exit 1
BZR_BIN=unauthorized
test_begin skip "skip"; test_skip example
if [[ $CASE == counted || $CASE == regressed || $CASE == lostfailures ]]; then
  test_begin recorded "recorded failure"; test_fail example
  test_begin guarded "guarded assertion"; BZR_EXIT=5
  if assert_success; then exit 26; fi
  if assert_exit_code 3; then exit 26; fi
  if [[ $FAIL_COUNT != 2 || $LAST_TEST_REASON != 'expected exit 0, got 5' ]]; then
    printf 'unexpected failure count %s or reason %s\n' "$FAIL_COUNT" "$LAST_TEST_REASON" >&2
    exit 27
  fi
fi
SH
cat >"$runner/phases/08-bugs.sh" <<'SH'
[[ $BZR_BIN == $'path with spaces\n\n' && $SKIP_COUNT == 1 ]] || exit 1
BUG1=1 BUG2=2 BUG3='' BUG4=4
if [[ $CASE == badid ]]; then BUG2=some-alias; fi
if [[ $CASE == largeid ]]; then BUG2=18446744073709551616; fi
if [[ $CASE == regressed ]]; then FAIL_COUNT=0; fi
if [[ $CASE == lostids ]]; then SEEN_TEST_IDS=; fi
if [[ $CASE == totals ]]; then PASS_COUNT=9223372036854775807; fi
case "$CASE" in
lostfailures) FAILED_TEST_IDS=$'\n' ;;
unknown) FAIL_COUNT=1; FAILED_TEST_IDS=$'\n08-bugs/unseen\n' ;;
private)
  FAIL_COUNT=1
  SEEN_TEST_IDS+=$'08-bugs/private text\n'
  FAILED_TEST_IDS=$'\n08-bugs/private text\n' ;;
duplicate|partialid|miscount)
  test_begin once "once"; test_fail example
  case "$CASE" in
  duplicate) FAIL_COUNT=2; FAILED_TEST_IDS+=$'08-bugs/once\n' ;;
  partialid) FAILED_TEST_IDS=$'\n08-bugs/once' ;;
  miscount) FAIL_COUNT=2 ;;
  esac ;;
esac
SH
cat >"$runner/phases/08e-bugs-restricted-access.sh" <<'SH'
[[ "$BUG1:$BUG2:$BUG3:$BUG4" == '1:2::4' ]] || exit 1
RESTRICTED_BUG=91
SH
cat >"$runner/phases/99-sequences.sh" <<'SH'
[[ $RESTRICTED_BUG == 91 ]] || exit 1
if [[ $CASE == counted ]]; then
  [[ $FAIL_COUNT == 2 ]] || exit 1
  printf 'private response\n' >"$BZR_STDOUT"
  test_begin later "private description"; test_fail "private reason"
fi
test_begin last "last"; test_pass
SH
# Simulate a failure after deleting each owned resource so the regression itself
# leaves no captures or config directories behind.
export REAL_RM
REAL_RM=$(command -v rm)
mkdir "$workspace/bin"
cat >"$workspace/bin/rm" <<'SH'
#!/bin/bash
set -eu
"$REAL_RM" "$@"
case "$CASE:$1:$2" in
configfail:-rf:/tmp/bzr-func-config.*|capturefail:-f:/tmp/bzr-func-stdout.*)
    echo removal-failed >>"$TRACE"; exit 39 ;;
esac
SH
chmod +x "$workspace/bin/rm"
export PATH="$workspace/bin:$PATH"

run_case() {
  CASE=$1
  local expected=$2 actual=0
  : >"$TRACE"
  "$BASH" "$runner/run-tests.sh" >"$workspace/out" 2>"$workspace/err" || actual=$?
  if [[ $actual != "$expected" ]]; then
    cat "$workspace/out" "$workspace/err" >&2
    printf '%s: expected runner status %s, got %s\n' "$CASE" "$expected" "$actual" >&2
    exit 1
  fi
  [[ $(grep -cx 'parent-cleanup' "$TRACE") == 1 ]] || exit 1
}

check_failed_ids() {
  local summary actual
  summary=$(sed -n '/^  PASSED:/,$p' "${2:-$workspace/out}")
  if [[ $summary == *private* ]]; then
    printf 'private diagnostics copied into summary\n' >&2
    exit 1
  fi
  actual=$(sed '1,3d' <<<"$summary")
  if [[ $actual != "$1" ]]; then
    printf 'unexpected failure list after totals: <%s>\n' "$actual" >&2
    exit 1
  fi
}

run_case isolation 0
grep -Eq 'PASSED: 2 +FAILED: 0 +SKIPPED: 19' "$workspace/out"
check_failed_ids ''
run_case noclobber 0
for invalid in unknown private lostfailures duplicate partialid miscount; do
  run_case "$invalid" 1
  if ! grep -q 'ERROR: phase 08-bugs' "$workspace/err"; then
    printf '%s: runner accepted corrupt failure history\n' "$invalid" >&2
    exit 1
  fi
  if grep -Eq 'private text|TOTAL:' "$workspace/out" "$workspace/err"; then exit 1; fi
done
run_case counted 1
[[ $(grep -c 'FAIL  (' "$workspace/out") == 3 ]]
grep -Eq 'PASSED: 2 +FAILED: 3 +SKIPPED: 19' "$workspace/out"
grep -Fxq '  TOTAL:  24' "$workspace/out"
check_failed_ids '  Failed test IDs:
01-config/recorded
01-config/guarded
99-sequences/later'

comparison_summary() {
  # shellcheck source=/dev/null
  source "$root/tests/functional/lib.sh"
  # shellcheck source=/dev/null
  source "$root/tests/functional/compare-lib.sh"
  unset GITHUB_STEP_SUMMARY
  # shellcheck disable=SC2034 # Used by the sourced result helpers.
  TEST_ID_PREFIX=compare CURRENT_TEST_GROUP=20-pybz
  # Comparison fixtures start another run in the same shell by resetting counters
  # and the seen IDs (pybz/container-tests.sh).
  {
    test_begin previous "previous run"
    test_fail previous
    if test_summary; then exit 1; fi
  } >"$workspace/previous"
  # shellcheck disable=SC2034 # The sourced helpers use the fresh run state.
  FAIL_COUNT=0 SEEN_TEST_IDS=$'\n'
  test_begin expected "known gap"
  test_fail difference
  expect_gap 123
  test_begin resolved "unexpected pass"
  test_pass
  expect_gap 456
  test_begin pending "flushed on next start"
  test_fail first
  test_begin passed "success"
  test_pass
  test_begin final "flushed by summary"
  test_fail second
  status=0
  test_summary || status=$?
  [[ $status == 1 ]]
}
(comparison_summary) >"$workspace/comparison"
grep -Eq 'PASSED: 1 +FAILED: 3 +SKIPPED: 0 +GAPS: 1' "$workspace/comparison"
grep -Fxq '  TOTAL:  5' "$workspace/comparison"
check_failed_ids '  Failed test IDs:
compare/20-pybz/resolved
compare/20-pybz/pending
compare/20-pybz/final' "$workspace/comparison"

run_case fatal 23
[[ $(sort "$TRACE") == $'child-cleanup\nparent-cleanup\nredhat-cleanup' ]] || exit 1
[[ $(tail -n 1 "$TRACE") == parent-cleanup ]] || exit 1
for failed_remove in configfail capturefail; do
  run_case "$failed_remove" 23
  grep -qx removal-failed "$TRACE"
done
for invalid in regressed lostids badid largeid totals; do
  run_case "$invalid" 1
  grep -q 'ERROR: phase 08-bugs' "$workspace/err"
done
run_case strict 1
[[ $(cat "$TRACE") == parent-cleanup ]] || exit 1
for malformed in empty short badcounter extra partial huge overflow; do
  run_case "$malformed" 1
  [[ $(cat "$TRACE") == parent-cleanup ]] || exit 1
  grep -q 'ERROR: phase 00-build' "$workspace/err"
done

CASE=term
: >"$TRACE"
"$BASH" "$runner/run-tests.sh" >"$workspace/out" 2>"$workspace/err" &
phase_runner_pid=$!
for ((attempt = 0; attempt < 250; attempt++)); do
  if grep -qx ready "$TRACE"; then break; fi
  if ! kill -0 "$phase_runner_pid" 2>/dev/null; then break; fi
  sleep 0.02
done
if ! grep -qx ready "$TRACE"; then
  touch "$TRACE.release"
  wait "$phase_runner_pid" || :
  echo 'TERM fixture did not become ready' >&2
  exit 1
fi
kill -TERM "$phase_runner_pid"
touch "$TRACE.release"
status=0
wait "$phase_runner_pid" || status=$?
phase_runner_pid=''
[[ $status == 143 && $(cat "$TRACE") == $'ready\nchild-cleanup\nparent-cleanup' ]] || exit 1
printf 'Functional phase isolation, state, status and cleanup checks passed.\n'

# Exercise the same TLS cleanup the comparison runner calls before its remaining
# teardown. The stopped child cannot act on TERM and requires escalation.
(
  # shellcheck source=/dev/null
  source "$runner/lib.sh"
  # shellcheck disable=SC2016 # The child shell expands its positional argument.
  "$BASH" -c 'trap "" TERM; : >"$1"; exec /bin/sleep 60' fixture "$workspace/tls-ready" &
  TLS_FIXTURE_PID=$!
  tls_pid=$TLS_FIXTURE_PID
  # shellcheck disable=SC2329 # Invoked on unexpected exit before verified reaping.
  tls_test_cleanup() {
    local live_jobs
    live_jobs=$(
      jobs -pr
      jobs -ps
    )
    if [[ -n $tls_pid ]]; then
      if [[ $'\n'$live_jobs$'\n' == *$'\n'"$tls_pid"$'\n'* ]]; then
        builtin kill -KILL "$tls_pid" 2>/dev/null || :
      fi
      wait "$tls_pid" 2>/dev/null || :
    fi
    _cleanup_tmpfiles || :
  }
  trap tls_test_cleanup EXIT
  for ((attempt = 0; attempt < 100; attempt++)); do
    [[ ! -f "$workspace/tls-ready" ]] || break
    /bin/sleep 0.02
  done
  if [[ ! -f "$workspace/tls-ready" ]]; then
    kill -KILL "$tls_pid" 2>/dev/null || :
    wait "$tls_pid" 2>/dev/null || :
    exit 1
  fi
  kill -STOP "$tls_pid"
  # Keep the fixture deterministic without waiting the full production grace.
  # shellcheck disable=SC2329 # The shared stop helper calls sleep.
  sleep() { /bin/sleep 0.01; }
  _tls_cleanup
  [[ -z $TLS_FIXTURE_PID ]] || exit 1
  if kill -0 "$tls_pid" 2>/dev/null; then
    kill -KILL "$tls_pid" 2>/dev/null || :
    wait "$tls_pid" 2>/dev/null || :
    echo 'TLS cleanup returned with its fixture still alive' >&2
    exit 1
  fi
  tls_pid=''
  (exit 0) &
  TLS_FIXTURE_PID=$!
  wait "$TLS_FIXTURE_PID"
  _tls_cleanup
  _tls_cleanup
  /bin/sleep 60 &
  ordinary_pid=$!
  stop_fixture_process "$ordinary_pid" 2>"$workspace/normal-stop.err"
  if [[ -s "$workspace/normal-stop.err" ]]; then
    cat "$workspace/normal-stop.err" >&2
    exit 1
  fi
  /bin/sleep 60 &
  caller_pid=$!
  (stop_fixture_process "$caller_pid")
  if ! kill -0 "$caller_pid" 2>/dev/null; then
    echo 'phase signalled a process owned by its parent' >&2
    exit 1
  fi
  kill "$caller_pid" 2>/dev/null || :
  wait "$caller_pid" 2>/dev/null || :
  printf 'remaining-cleanup\n' >>"$TRACE"
)
grep -qx remaining-cleanup "$TRACE"

# A failed stop leaves ownership intact. A second start must refuse before it
# can allocate a new certificate directory or replace a saved PID or logfile.
for proxy_kind in tls redhat; do
  (
    # shellcheck source=/dev/null
    source "$runner/lib.sh"
    /bin/sleep 60 &
    owner=$!
    trap 'if fixture_job_active "$owner"; then builtin kill -KILL "$owner" 2>/dev/null || :; wait "$owner" 2>/dev/null || :; fi; _cleanup_tmpfiles || :' EXIT
    # shellcheck disable=SC2034 # Writes from the sourced start helpers must fail.
    readonly TLS_PORT REDHAT_SHAPE_PORT
    # shellcheck disable=SC2329 # Inject a signal failure into the actual stop helper.
    kill() { return 39; }
    # shellcheck disable=SC2329 # The shared stop helper polls during its grace period.
    sleep() { /bin/sleep 0.01; }
    if [[ $proxy_kind == tls ]]; then
      TLS_FIXTURE_PID=$owner TLS_FIXTURE_DIR="$workspace/retained-tls"
      mkdir "$TLS_FIXTURE_DIR"
      _tls_cleanup 2>"$workspace/stop.err"
      [[ $TLS_FIXTURE_PID == "$owner" ]] || exit 1
      if tls_fixture_start 1 >"$workspace/start.out" 2>&1; then exit 1; fi
      [[ $TLS_FIXTURE_PID == "$owner" && $TLS_FIXTURE_DIR == "$workspace/retained-tls" ]] || exit 1
    else
      REDHAT_SHAPE_PID=$owner REDHAT_SHAPE_LOG="$workspace/retained-log"
      if redhat_shape_stop 2>"$workspace/stop.err"; then exit 1; fi
      if redhat_shape_start 1 >"$workspace/start.out" 2>&1; then exit 1; fi
      [[ $REDHAT_SHAPE_PID == "$owner" && $REDHAT_SHAPE_LOG == "$workspace/retained-log" ]] || exit 1
    fi
    grep -q "could not stop fixture process $owner" "$workspace/stop.err"
    grep -q 'still owns' "$workspace/start.out"
    unset -f kill
    if [[ $proxy_kind == tls ]]; then _tls_cleanup; else redhat_shape_stop; fi
    if kill -0 "$owner" 2>/dev/null; then exit 1; fi
    echo "released-$proxy_kind" >>"$TRACE"
  )
  grep -qx "released-$proxy_kind" "$TRACE"
done

# The missing-Python path must never adopt an inherited PID or pathname.
(
  _http_fixture_port_file="$workspace/caller-file"
  printf sentinel >"$_http_fixture_port_file"
  /bin/sleep 60 &
  caller_pid=$!
  trap 'kill "$caller_pid" 2>/dev/null || :; wait "$caller_pid" 2>/dev/null || :' EXIT
  _http_fixture_pid=$caller_pid
  export _http_fixture_pid _http_fixture_port_file
  # shellcheck disable=SC2329 # Called by the sourced phase.
  command() {
    if [[ $* == '-v python3' ]]; then return 1; fi
    builtin command "$@"
  }
  # shellcheck disable=SC2329 # Called by the sourced phase or its EXIT trap.
  phase_cleanup() { printf 'cleanup\n' >>"$workspace/skip-cleanup"; }
  # shellcheck disable=SC2329
  test_begin() { :; }
  # shellcheck disable=SC2329
  test_fail() { :; }
  (
    # shellcheck source=/dev/null
    source "$root/tests/functional/phases/18b-http-error-preview.sh"
    [[ -z $_http_fixture_pid && -z $_http_fixture_port_file ]] || exit 1
  )
  if [[ ! -f "$workspace/skip-cleanup" || $(<"$workspace/skip-cleanup") != cleanup ]]; then
    echo 'missing-Python phase must invoke cleanup exactly once' >&2
    exit 1
  fi
  kill -0 "$caller_pid" 2>/dev/null && [[ -f "$workspace/caller-file" ]] || exit 1
  (
    # shellcheck source=/dev/null
    source "$root/tests/functional/phases/18b-http-error-preview.sh"
    # The other resource must be released even if process cleanup reports failure.
    # shellcheck disable=SC2329 # stop_http_fixture calls this injected failure.
    stop_fixture_process() { return 39; }
    _http_fixture_pid=fixture
    _http_fixture_port_file="$workspace/owned-port"
    : >"$_http_fixture_port_file"
    if stop_http_fixture; then exit 1; fi
    [[ $_http_fixture_pid == fixture && -z $_http_fixture_port_file ]] || exit 1
    [[ ! -e "$workspace/owned-port" ]] || exit 1
    _http_fixture_pid=''
  )

)
printf 'TLS teardown and HTTP fixture ownership checks passed.\n'

# Run the real HTTP phase with TERM-resistant fixture processes. The double
# publishes its real PID and port file so postconditions inspect owned resources.
mkdir "$workspace/http-bin"
cat >"$workspace/http-bin/python3" <<'SH'
#!/bin/bash
set -euo pipefail
trap '' TERM
port_file=$3
printf '%s\t%s\n' "$$" "$port_file" >>"$HTTP_FIXTURES"
printf '1\n' >"$port_file"
exec /bin/sleep 60
SH
chmod +x "$workspace/http-bin/python3"
# Only these two allocations belong to the synthetic HTTP subprocesses.
export REAL_MKTEMP
REAL_MKTEMP=$(command -v mktemp)
cat >"$workspace/http-bin/mktemp" <<'SH'
#!/bin/bash
set -euo pipefail
case "$1" in
/tmp/bzr-func-http-error-port.XXXXXX|/tmp/bzr-func-oversize-port.XXXXXX)
  exec "$REAL_MKTEMP" "$TEST_WORKSPACE/${1##*/}" ;;
*) exec "$REAL_MKTEMP" "$@" ;;
esac
SH
chmod +x "$workspace/http-bin/mktemp"
export HTTP_FIXTURES="$workspace/http-fixtures"
cat >"$workspace/http-case.sh" <<'SH'
set -euo pipefail
source "$PHASE_ROOT/tests/functional/lib.sh"
export PATH="$TEST_WORKSPACE/http-bin:$PATH"
TEST_ID_PREFIX='' CURRENT_TEST_GROUP='18b-http-error-preview'
phase_cleanup() { _cleanup_tmpfiles; }
run_bzr() { [[ $HTTP_CASE != early ]] || exit 37; }
run_bzr_raw() { :; }
assert_exit_code() { :; }
assert_stderr_json() { :; }
assert_success() { :; }
assert_raw_json() { :; }
sleep() { /bin/sleep 0.01; }
source "$PHASE_ROOT/tests/functional/phases/18b-http-error-preview.sh"
SH
for http_case in normal early; do
  : >"$HTTP_FIXTURES"
  # The child runs in a fresh Bash so a guarded wait cannot disable errexit.
  export HTTP_CASE=$http_case PHASE_ROOT=$root TEST_WORKSPACE=$workspace
  status=0
  "$BASH" "$workspace/http-case.sh" >"$workspace/http-out" 2>&1 || status=$?
  expected=0 count=2
  if [[ $http_case == early ]]; then expected=37 count=1; fi
  [[ $status == "$expected" && $(wc -l <"$HTTP_FIXTURES") -eq $count ]] || {
    cat "$workspace/http-out" >&2
    exit 1
  }
  while IFS=$'\t' read -r fixture_pid port_file; do
    if kill -0 "$fixture_pid" 2>/dev/null; then
      printf 'HTTP %s cleanup left a running fixture process\n' "$http_case" >&2
      exit 1
    fi
    [[ $port_file == "$workspace/"* ]] || exit 1
    if [[ -e $port_file ]]; then
      printf 'HTTP %s cleanup left its port file\n' "$http_case" >&2
      exit 1
    fi
  done <"$HTTP_FIXTURES"
done
printf 'HTTP fixtures stopped and were reaped on normal and early exits.\n'

# Keep the real runner, phases and result accounting. Simulate CLI responses
# and container operations so only the two fixture removals can fail.
cp "$root"/tests/functional/phases/{08b-bugs-paging,09c-bug-links}.sh "$runner/phases/"
cat >>"$runner/lib.sh" <<'SH'
make_bug() { echo 1; }
run_bzr() {
  echo '{"id":1,"marker":"prior-cli-output"}' >"$BZR_STDOUT"
  printf '{"event":"page","marker":"prior-cli-output"}\n%.0s' 1 2 3 >"$BZR_STDERR"
}
run_bzr_raw() { run_bzr; }
assert_success() { :; }
assert_failure() { :; }
assert_exit_code() { :; }
assert_json() { :; }
assert_raw_json() { :; }
assert_stderr_empty() { :; }
assert_json_exists() { :; }
assert_json_array_length() { :; }
assert_count() { :; }
assert_stdout_contains() { :; }
assert_stderr_contains() { :; }
assert_stderr_json() { :; }
container_runtime() { echo fixture_runtime; }
bugzilla_container_name() { echo fixture_container; }
fixture_runtime() {
  if [[ $1 == exec && $3 == rm ]]; then
    printf '%s\n' "$*" >>"$TRACE"
    if [[ $CASE == removal_failure ]]; then return 39; fi
  fi
}
SH
check_removal() {
  local id="$1/fixture-cleanup" remote="/var/www/html/bugzilla/$2" result
  [[ $(grep -Fxc "exec fixture_container rm -f $remote" "$TRACE") == 1 ]]
  result=$(grep -F "[$id]" "$workspace/out") || {
    echo "Missing cleanup result for $id" >&2
    exit 1
  }
  if [[ $CASE == removal_failure ]]; then
    [[ $result == *"FAIL  ("*"$remote"* ]]
  else
    [[ $result == *"PASS" ]]
  fi
}
run_case removal_success 0
check_removal 08b-bugs-paging rest-empty-search.cgi
check_removal 09c-bug-links redhat-links.cgi
grep -Eq 'FAILED: 0 +' "$workspace/out"
run_case removal_failure 1
check_removal 08b-bugs-paging rest-empty-search.cgi
check_removal 09c-bug-links redhat-links.cgi
grep -Eq 'FAILED: 2 +' "$workspace/out"
if grep -Fq prior-cli-output "$workspace/out"; then
  echo "Cleanup showed output from the previous CLI command" >&2
  exit 1
fi
printf 'Server fixture removal results passed.\n'

# Generic previews remove NULs only from the displayed first five lines.
(
  # shellcheck source=/dev/null
  source "$root/tests/functional/lib.sh"
  # shellcheck disable=SC2034 # Read by sourced test_begin.
  CURRENT_TEST_GROUP=16-attachments
  BZR_BIN=/bin/bash
  run_bzr_raw -c 'exit 11'
  printf 'out-one\000continued\nout-two\nout-three\nout-four\nout-five\nhidden\000stdout\n' \
    >"$BZR_STDOUT"
  printf 'err-one\000continued\nerr-two\nerr-three\nerr-four\nerr-five\nhidden\000stderr\n' \
    >"$BZR_STDERR"
  cp "$BZR_STDOUT" "$workspace/preview.stdout.before"
  cp "$BZR_STDERR" "$workspace/preview.stderr.before"
  passes=$PASS_COUNT failures=$FAIL_COUNT
  test_begin binary-preview "binary preview" >"$workspace/preview.report"
  if assert_success >>"$workspace/preview.report" 2>"$workspace/preview.diagnostics"; then
    exit 1
  fi
  [[ ! -s "$workspace/preview.diagnostics" ]] || {
    echo 'generic binary previews emitted shell diagnostics' >&2
    exit 1
  }
  [[ $BZR_EXIT == 11 && $PASS_COUNT == "$passes" && $FAIL_COUNT == $((failures + 1)) ]]
  cmp "$BZR_STDOUT" "$workspace/preview.stdout.before"
  cmp "$BZR_STDERR" "$workspace/preview.stderr.before"
  cat >"$workspace/preview.expected" <<'TEXT'
    stdout: out-onecontinued
out-two
out-three
out-four
out-five
    stderr: err-onecontinued
err-two
err-three
err-four
err-five
TEXT
  sed -n '/^    stdout:/,$p' "$workspace/preview.report" >"$workspace/preview.actual"
  cmp "$workspace/preview.actual" "$workspace/preview.expected"
)
printf 'Generic binary preview format and capture preservation checks passed.\n'

# Both invocation wrappers must preserve arbitrary captures without jq diagnostics.
(
  # shellcheck source=/dev/null
  source "$root/tests/functional/lib.sh"
  # shellcheck disable=SC2034 # Read by sourced test_begin.
  CURRENT_TEST_GROUP=16-attachments
  export PROJECTION_CAPTURE="$workspace/projection.input" PROJECTION_EXIT=0
  BZR_BIN="$workspace/projection-bzr"
  cat >"$BZR_BIN" <<'SH'
#!/bin/bash
set -euo pipefail
cat "$PROJECTION_CAPTURE"
printf 'fixture stderr\n' >&2
exit "$PROJECTION_EXIT"
SH
  chmod +x "$BZR_BIN"
  projection_index=0
  projection_case() {
    local label=$1 wrapper=$2
    local passes=$PASS_COUNT failures=$FAIL_COUNT
    "$wrapper" bug view 1 >"$workspace/projection.out" 2>"$workspace/projection.err"
    [[ ! -s "$workspace/projection.out" && ! -s "$workspace/projection.err" ]] || {
      printf 'projection %s/%s emitted wrapper diagnostics\n' "$wrapper" "$label" >&2
      exit 1
    }
    cmp "$BZR_STDOUT_RAW" "$PROJECTION_CAPTURE"
    cmp "$BZR_STDOUT" "$workspace/projection.expected"
    [[ $(<"$BZR_STDERR") == 'fixture stderr' && $BZR_EXIT == "$PROJECTION_EXIT" ]]
    [[ $PASS_COUNT == "$passes" && $FAIL_COUNT == "$failures" ]]
    projection_index=$((projection_index + 1))
    test_begin "projection-$projection_index" projection >"$workspace/projection.report"
    if [[ $PROJECTION_EXIT == 0 ]]; then
      assert_success >>"$workspace/projection.report"
      test_pass >>"$workspace/projection.report"
      [[ $PASS_COUNT == $((passes + 1)) && $FAIL_COUNT == "$failures" ]]
    else
      if assert_success >>"$workspace/projection.report"; then exit 1; fi
      [[ $PASS_COUNT == "$passes" && $FAIL_COUNT == $((failures + 1)) ]]
    fi
    cmp "$BZR_STDOUT_RAW" "$PROJECTION_CAPTURE"
    cmp "$BZR_STDOUT" "$workspace/projection.expected"
    if grep -Fq "$BZR_STDOUT_RAW" "$workspace/projection.report"; then exit 1; fi
  }
  envelope='{"schema_version":1,"data":{"id":7}}'
  for wrapper in run_bzr run_bzr_raw; do
    for PROJECTION_EXIT in 0 11; do
      printf '%s' "$envelope" >"$PROJECTION_CAPTURE"
      printf '{\n  "id": 7\n}\n' >"$workspace/projection.expected"
      projection_case envelope "$wrapper"
      for value in null false; do
        printf '{"schema_version":1,"data":%s}' "$value" >"$PROJECTION_CAPTURE"
        printf '%s\n' "$value" >"$workspace/projection.expected"
        projection_case "$value-data" "$wrapper"
      done
      for capture in '' $' \n\t' 'raw table output' '{"id":7}' 'null' '42' \
        $'{"id":1}\n{"id":2}\n' \
        "42 $envelope" "$envelope 42" "$envelope $envelope" \
        "{} $envelope" "$envelope {}" \
        '{' "$envelope {" "$envelope trailing"; do
        printf '%s' "$capture" >"$PROJECTION_CAPTURE"
        cp "$PROJECTION_CAPTURE" "$workspace/projection.expected"
        projection_case fallback "$wrapper"
      done
      for suffix in junk "$envelope"; do
        printf '%s\000%s' "$envelope" "$suffix" >"$PROJECTION_CAPTURE"
        cp "$PROJECTION_CAPTURE" "$workspace/projection.expected"
        projection_case binary "$wrapper"
      done
    done
  done
)
printf 'Whole-capture projection and wrapper outcome checks passed.\n'

# Drive captured batch failures through the real invocation and assertion boundary.
(
  # shellcheck source=/dev/null
  source "$root/tests/functional/lib.sh"
  # shellcheck source=/dev/null
  source "$root/tests/functional/compare-lib.sh"
  export BATCH_CAPTURE="$workspace/batch.json"
  BZR_BIN="$workspace/batch-bzr"
  cat >"$BZR_BIN" <<'SH'
#!/bin/bash
set -euo pipefail
cat "$BATCH_CAPTURE"
printf 'SENSITIVE_STDERR authorization=fixture-secret\n' >&2
exit 11
SH
  chmod +x "$BZR_BIN"
  # shellcheck disable=SC2034 # Read by sourced test_begin.
  CURRENT_TEST_GROUP=16-attachments
  batch_case() {
    local label=$1 expected=$2
    shift 2
    run_bzr "$@"
    cp "$BZR_STDOUT_RAW" "$workspace/raw.before"
    cp "$BZR_STDOUT" "$workspace/projected.before"
    cp "$BZR_STDERR" "$workspace/stderr.before"
    local failures=$FAIL_COUNT
    test_begin "$label" "$label" >"$workspace/batch.report"
    if assert_success >>"$workspace/batch.report"; then exit 1; fi
    [[ $BZR_EXIT == 11 && $FAIL_COUNT == $((failures + 1)) ]] || exit 1
    cmp "$BZR_STDOUT_RAW" "$workspace/raw.before"
    cmp "$BZR_STDOUT" "$workspace/projected.before"
    cmp "$BZR_STDERR" "$workspace/stderr.before"
    if ! grep -Fq "$expected" "$workspace/batch.report"; then
      printf 'batch fixture %s did not report %s\n' "$label" "$expected" >&2
      exit 1
    fi
    if grep -Eq 'SENSITIVE|fixture-secret|PAYLOAD' "$workspace/batch.report"; then
      printf 'batch fixture %s disclosed captured data\n' "$label" >&2
      exit 1
    fi
    [[ $(wc -c <"$workspace/batch.report") -lt 700 ]] || exit 1
  }
  jq -n '{schema_version:1,data:{bug_results:[],attachment_results:
    ([range(100)|{attachment_id:.,status:"ok",path:"PAYLOAD"}] +
    [{attachment_id:777,bug_id:99,status:"error",error:"request timed out SENSITIVE"}])}}' \
    >"$BATCH_CAPTURE"
  batch_case late 'attachment 777: timeout' attachment download 1 777
  batch_case joined-value 'attachment 777: timeout' \
    attachment download --out-dir=MARKER:--out 1 777
  batch_case separate-value 'attachment 777: timeout' \
    attachment download --out-dir MARKER:--out 1 777
  for assertion_mode in ordinary compare signed; do
    TEST_ID_PREFIX=''
    if [[ $assertion_mode == compare ]]; then TEST_ID_PREFIX=compare; fi
    if [[ $assertion_mode == signed ]]; then
      run_bzr attachment download +1 777
    else
      run_bzr attachment download 1 777
    fi
    test_begin "captured-reason-$assertion_mode" "captured assertion reason" \
      >"$workspace/batch.report"
    failures=$FAIL_COUNT
    if assert_json '.attachment_results[-1].error' unexpected >>"$workspace/batch.report"; then
      exit 1
    fi
    [[ $LAST_TEST_REASON == *SENSITIVE* && $BZR_EXIT == 11 &&
      $FAIL_COUNT == $((failures + 1)) ]] || exit 1
    if [[ $TEST_ID_PREFIX == compare ]]; then
      _render_test_result >>"$workspace/batch.report"
    fi
    if grep -Eq 'SENSITIVE|fixture-secret|PAYLOAD' "$workspace/batch.report"; then
      printf 'batch assertion reason disclosed captured data\n' >&2
      exit 1
    fi
    grep -Fq 'attachment 777: timeout' "$workspace/batch.report"
    [[ $(wc -c <"$workspace/batch.report") -lt 700 ]] || exit 1
  done
  # An unexpected comparison gap has no capture preview and retains its fixed reason.
  TEST_ID_PREFIX=compare
  test_begin resolved-gap "resolved gap" >"$workspace/batch.report"
  test_pass >>"$workspace/batch.report"
  expect_gap 123 >>"$workspace/batch.report"
  grep -Fq 'expected gap issue #123 appears resolved' "$workspace/batch.report"
  TEST_ID_PREFIX=''
  batch_case flags 'attachment 777: timeout' attachment -vv --api rest download 1 777 --timeout 10
  jq -n '{bug_results:[{bug_id:888,status:"error",error:"not found SENSITIVE"}],
    attachment_results:[]}' >"$BATCH_CAPTURE"
  batch_case bug 'bug 888: not found' --server public attachment download --bug 888
  category_index=0
  for category in 'access denied' 'I/O failure' 'transfer failed'; do
    case "$category" in
    'access denied') error='Permission denied SENSITIVE' ;;
    'I/O failure') error='failed to write SENSITIVE' ;;
    *) error='SENSITIVE opaque message' ;;
    esac
    jq -n --arg error "$error" '{bug_results:[],attachment_results:
      [{attachment_id:777,status:"error",error:$error}]}' >"$BATCH_CAPTURE"
    category_index=$((category_index + 1))
    batch_case "category-$category_index" "$category" attachment download 1 777
  done
  jq -n '{bug_results:[range(7)|{bug_id:.,status:"error",error:("SENSITIVE"*100000)}],
    attachment_results:[]}' >"$BATCH_CAPTURE"
  batch_case bounded '2 additional failures omitted' attachment download --bug 1
  [[ $(grep -c '^    bug [0-9]' "$workspace/batch.report") == 5 ]] || exit 1
  malformed_index=0
  for malformed in 'SENSITIVE invalid JSON' '{}' 'null' '{}{}' \
    '{"bug_results":{},"attachment_results":[]}' \
    '{"bug_results":[],"attachment_results":[]}' \
    '{"bug_results":[null,1,"SENSITIVE"],"attachment_results":[]}'; do
    printf '%s' "$malformed" >"$BATCH_CAPTURE"
    malformed_index=$((malformed_index + 1))
    batch_case "fallback-$malformed_index" 'attachment batch: details unavailable' \
      attachment download --bug 1
  done
  jq -n '{bug_results:[],attachment_results:
    [{status:"error",attachment_id:"SENSITIVE",error:42}]}' \
    >"$BATCH_CAPTURE"
  batch_case invalid-id 'attachment unknown: transfer failed' attachment download 1 2
  unlink "$BZR_STDOUT"
  test_begin missing missing >"$workspace/batch.report"
  test_fail missing >>"$workspace/batch.report"
  grep -Fq 'attachment batch: details unavailable' "$workspace/batch.report"
  # All capture producers share projection; an ordinary next projection resets context.
  printf ordinary >"$BZR_STDOUT_RAW"
  printf ordinary-stderr >"$BZR_STDERR"
  _project_envelope
  test_begin ordinary ordinary >"$workspace/batch.report"
  test_fail ordinary >>"$workspace/batch.report"
  grep -Fq 'stdout: ordinary' "$workspace/batch.report"
  for single_args in implicit explicit signed-single numeric-option \
    short-attached short-separate raw unrelated; do
    printf ordinary >"$BATCH_CAPTURE"
    case "$single_args" in
    implicit) run_bzr attachment download 777 ;;
    explicit) run_bzr attachment download 777 --out result ;;
    signed-single) run_bzr attachment download +777 ;;
    numeric-option) run_bzr attachment download 777 --timeout 10 ;;
    short-attached) run_bzr attachment download 777 -vo123 ;;
    short-separate) run_bzr attachment download 777 -vo 123 ;;
    raw) run_bzr_raw attachment download 1 2 ;;
    unrelated)
      run_bzr bug create --product FuncTestProd --component Backend \
        --summary attachment --description download --blocks 1 --depends-on 2
      ;;
    esac
    test_begin "single-$single_args" single >"$workspace/batch.report"
    test_fail single >>"$workspace/batch.report"
    grep -Fq 'stdout: ordinary' "$workspace/batch.report"
  done

  # Load the real phase assertion without running its live setup commands.
  sed -n '/^_assert_attachment_batch_preview()/,/^}/p' \
    "$root/tests/functional/phases/16-attachments.sh" >"$workspace/phase-preview-helper.sh"
  # shellcheck source=/dev/null
  source "$workspace/phase-preview-helper.sh"
  declare -F _assert_attachment_batch_preview >/dev/null
  FUNC_CONFIG_DIR=$workspace
  [[ -d $FUNC_CONFIG_DIR ]]
  phase_proof_case() {
    local label=$1 expected=$2 target=$3
    local passes=$PASS_COUNT failures=$FAIL_COUNT
    if [[ $target == bug ]]; then
      run_bzr attachment download --bug 5 --bug 999999
    else
      run_bzr attachment download 5 999999
    fi
    test_begin "target-proof-$label" "target proof" >"$workspace/batch.report"
    _assert_attachment_batch_preview "$target 999999: not found" >>"$workspace/batch.report"
    case "$expected" in
    pass) [[ $PASS_COUNT == $((passes + 1)) && $FAIL_COUNT == "$failures" ]] ;;
    fail) [[ $PASS_COUNT == "$passes" && $FAIL_COUNT == $((failures + 1)) ]] ;;
    esac || {
      printf 'phase target proof %s produced the wrong outcome\n' "$label" >&2
      exit 1
    }
    [[ $BZR_EXIT == 11 ]] || exit 1
  }
  printf '%s' '{"bug_results":[],"attachment_results":[
    {"attachment_id":5,"status":"error","error":"access denied"},
    {"attachment_id":999999,"status":"error","error":"not found"}],
    "summary":{"succeeded":0,"failed":2}}' >"$BATCH_CAPTURE"
  phase_proof_case positional-failed fail attachment
  printf '%s' '{"bug_results":[
    {"bug_id":5,"status":"error","files":[
      {"attachment_id":51,"path":"fixture-a","bytes":1},
      {"attachment_id":52,"path":"fixture-b","bytes":1},
      {"attachment_id":53,"path":"fixture-c","bytes":1}],"error":"write failed"},
    {"bug_id":999999,"status":"error","error":"not found"}],
    "attachment_results":[],"summary":{"succeeded":3,"failed":2}}' >"$BATCH_CAPTURE"
  phase_proof_case bug-failed fail bug
  printf '%s' '{"bug_results":[
    {"bug_id":5,"status":"ok","files":[
      {"attachment_id":51,"path":"fixture-a","bytes":1},
      {"attachment_id":52,"path":"fixture-b","bytes":1},
      {"attachment_id":53,"path":"fixture-c","bytes":1}]},
    {"bug_id":999999,"status":"error","error":"not found"}],
    "attachment_results":[],"summary":{"succeeded":3,"failed":1}}' >"$BATCH_CAPTURE"
  phase_proof_case bug-partial pass bug
  printf '%s' '{"bug_results":[],"attachment_results":[
    {"attachment_id":5,"status":"ok"},
    {"attachment_id":999999,"status":"error","error":"not found"}],
    "summary":{"succeeded":1,"failed":1}}' >"$BATCH_CAPTURE"
  phase_proof_case positional-partial pass attachment
)
printf 'Attachment batch safe failure preview checks passed.\n'

# Exercise the real mutation assertions and renderer without a live server.
(
  # shellcheck source=/dev/null
  source "$root/tests/functional/lib.sh"
  sed -n '/^_assert_attachment_mutation_results()/,/^}/p' \
    "$root/tests/functional/phases/16-attachments.sh" >"$workspace/mutation-helper.sh"
  sed -n '/^_check_attachment_mutation_results()/,/^}/p' \
    "$root/tests/functional/phases/16-attachments.sh" >>"$workspace/mutation-helper.sh"
  # shellcheck source=/dev/null
  source "$workspace/mutation-helper.sh"
  for required_helper in _assert_attachment_mutation_results _check_attachment_mutation_results; do
    if ! declare -F "$required_helper" >/dev/null; then
      printf 'missing mutation preview helper: %s; restore the phase helper\n' \
        "$required_helper" >&2
      exit 1
    fi
  done
  export BATCH_PROOF_MODE BATCH_PROOF_CALLS="$workspace/mutation.calls"
  export BATCH_PROOF_ALLOCATIONS="$workspace/mutation.allocations"
  export BATCH_PROOF_GOOD="$workspace/mutation.good.json"
  export BATCH_PROOF_BAD="$workspace/mutation.bad.json"
  jq -n '{attachment_results:[
    {path:"PAYLOAD",attachment_id:42,status:"ok"},
    {error:("not found SENSITIVE"*100),attachment_id:999999,status:"error"}],
    bug_results:[],resource:"attachment",action:"downloaded",
    summary:{succeeded:1,failed:1,total_bytes:1}}' >"$BATCH_PROOF_GOOD"
  jq '.attachment_results[0]={error:("not found SENSITIVE"*100),
    attachment_id:42,status:"error"} | .summary.succeeded=0 | .summary.failed=2' \
    "$BATCH_PROOF_GOOD" >"$BATCH_PROOF_BAD"
  BZR_BIN="$workspace/mutation-bzr"
  cat >"$BZR_BIN" <<'MOCK'
#!/bin/bash
set -euo pipefail
printf 'CLI\n' >>"$BATCH_PROOF_CALLS"
if [[ ${1:-} == ordinary ]]; then
  printf 'ordinary-stdout\n'
  printf 'ordinary-stderr\n' >&2
  exit 1
fi
format=json
while [[ $# -gt 0 ]]; do
  if [[ $1 == --output ]]; then format=$2; shift; fi
  shift
done
capture=$BATCH_PROOF_GOOD
if [[ $BATCH_PROOF_MODE == json-failure ||
  ( $BATCH_PROOF_MODE == ndjson-failure && $format == ndjson ) ]]; then
  capture=$BATCH_PROOF_BAD
fi
if [[ $format == json ]]; then
  jq '{schema_version:"4.0.9",data:.}' "$capture"
else
  jq -c . "$capture"
fi
printf 'SENSITIVE_STDERR\n' >&2
exit 11
MOCK
  chmod +x "$BZR_BIN"
  # shellcheck disable=SC2034 # Read by sourced test_begin.
  CURRENT_TEST_GROUP=16-attachments
  FUNC_CONFIG_DIR=$workspace
  # shellcheck disable=SC2034 # Read by the sourced mutation helper.
  ATTACH_ID=42
  # shellcheck disable=SC2329 # Invoked by the sourced helper through command substitution.
  mktemp() {
    printf 'allocation\n' >>"$BATCH_PROOF_ALLOCATIONS"
    if [[ $BATCH_PROOF_MODE == allocation &&
      $(wc -l <"$BATCH_PROOF_ALLOCATIONS") -gt 1 ]]; then
      return 1
    fi
    command mktemp "$@"
  }
  for BATCH_PROOF_MODE in json-failure ndjson-failure allocation ordinary; do
    expected_calls=1
    if [[ $BATCH_PROOF_MODE == ndjson-failure ]]; then expected_calls=2; fi
    failures=$FAIL_COUNT
    : >"$BATCH_PROOF_CALLS"
    : >"$BATCH_PROOF_ALLOCATIONS"
    test_begin "mutation-preview-$BATCH_PROOF_MODE" "mutation preview $BATCH_PROOF_MODE" \
      >"$workspace/mutation.report"
    if [[ $BATCH_PROOF_MODE == ordinary ]]; then
      run_bzr_raw ordinary
      test_fail 'ordinary failure' >>"$workspace/mutation.report"
    elif _check_attachment_mutation_results >>"$workspace/mutation.report" 2>&1; then
      printf 'mutation preview fixture unexpectedly passed: %s\n' "$BATCH_PROOF_MODE" >&2
      exit 1
    fi
    _render_test_result >>"$workspace/mutation.report"
    [[ $FAIL_COUNT == $((failures + 1)) && $BZR_ATTACHMENT_BATCH == 0 &&
      $(wc -l <"$BATCH_PROOF_CALLS") -eq "$expected_calls" ]] || exit 1
    if [[ $BATCH_PROOF_MODE == ordinary ]]; then
      grep -Fq 'stdout: ordinary-stdout' "$workspace/mutation.report"
      grep -Fq 'stderr: ordinary-stderr' "$workspace/mutation.report"
    else
      if grep -Eq 'SENSITIVE|PAYLOAD|stdout:|stderr:' "$workspace/mutation.report"; then
        printf 'mutation preview disclosed captured data: %s\n' "$BATCH_PROOF_MODE" >&2
        exit 1
      fi
      [[ $(wc -c <"$workspace/mutation.report") -lt 700 ]] || exit 1
      if [[ $BATCH_PROOF_MODE == allocation ]]; then
        grep -Fq 'cannot create attachment test directory' "$workspace/mutation.report"
        [[ $(wc -l <"$BATCH_PROOF_ALLOCATIONS") -eq 2 ]] || exit 1
        grep -Fq 'PAYLOAD' "$BZR_STDOUT"
        grep -Fq 'SENSITIVE' "$BZR_STDERR"
        if grep -Fq 'attachment 999999:' "$workspace/mutation.report"; then exit 1; fi
      else
        grep -Fq 'attachment 42: not found' "$workspace/mutation.report"
        grep -Fq 'attachment 999999: not found' "$workspace/mutation.report"
      fi
    fi
    printf 'mutation preview proof %s: PASS\n' "$BATCH_PROOF_MODE"
  done
)
printf 'Mutation assertion preview scope checks passed.\n'

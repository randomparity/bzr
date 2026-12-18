#!/usr/bin/env bash
# Run the actual matrix scheduler with fake lifecycle, suites, and compilation.
set -euo pipefail
if [[ ${TMPDIR:-/tmp} == *:* ]]; then
  echo 'Unsafe fixture path: TMPDIR contains a PATH separator.' >&2
  exit 1
fi
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
matrix_pid=''
# shellcheck disable=SC2329 # Invoked by the EXIT trap.
cleanup_fixture() {
  local status=$?
  trap - EXIT
  if [[ -n $matrix_pid ]]; then
    : >"$workspace/release"
    wait "$matrix_pid" 2>/dev/null || :
  fi
  if ! rm -r "$workspace" && [[ $status == 0 ]]; then status=1; fi
  exit "$status"
}
trap cleanup_fixture EXIT
if [[ $workspace != /* || $workspace == *:* ]]; then
  echo 'Unsafe fixture path: use an absolute, colon-free temporary directory.' >&2
  exit 1
fi
runner="$workspace/checkout/tests/functional"
mkdir -p "$runner" "$workspace/bin" "$workspace/checkout/target/release"
for tool in dirname chmod cat unlink sleep; do
  tool_bin=$(type -P "$tool")
  if [[ $tool_bin != /* || $tool_bin == *:* ]]; then
    echo "Unsafe fixture lookup: $tool must resolve to an absolute, colon-free executable." >&2
    exit 1
  fi
  ln -s "$tool_bin" "$workspace/bin/$tool"
done
cp "$root/tests/functional/run-all-versions.sh" "$runner/"
export TRACE="$workspace/trace" ACTIVE="$workspace/active" FIXTURE="$workspace"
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
[[ ${BZR_FUNC_KEEP-unset} == "$CALLER_KEEP" ]] || exit 95
printf '%s:%s\n' "$1" "$BZR_BZ_VERSION" >>"$TRACE"
if [[ $1 == start ]]; then
  [[ ! -e $ACTIVE ]] || { echo overlap >>"$TRACE"; exit 91; }
  printf '%s' "$BZR_BZ_VERSION" >"$ACTIVE"
  [[ $CASE != start-failure || $BZR_BZ_VERSION != bz52 ]] || exit 17
else
  if [[ $CASE == transient-stop-failure && $BZR_BZ_VERSION == bz50 &&
    ! -e $FIXTURE/stop-attempt ]]; then
    : >"$FIXTURE/stop-attempt"
    exit 19
  fi
  [[ $CASE != stop-failure || $BZR_BZ_VERSION != bz52 ]] || exit 19
  [[ $(cat "$ACTIVE") == "$BZR_BZ_VERSION" ]] || exit 92
  unlink "$ACTIVE"
fi
STUB
cat >"$runner/run-tests.sh" <<'STUB'
#!/bin/bash
set -euo pipefail
[[ ${BZR_FUNC_KEEP:-} == 1 && -x $BZR_BIN ]] || exit 94
[[ $(cat "$ACTIVE") == "$BZR_BZ_VERSION" ]] || exit 96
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
CASE=''
SENTINEL="$workspace/lookup-sentinel"
cargo() {
  printf 'unexpected fixture lookup\n' >>"$SENTINEL"
  return 93
}
dirname() { cargo; }
export -f cargo dirname
export SENTINEL
fixture_environment=(PATH="$workspace/bin" TRACE="$TRACE" ACTIVE="$ACTIVE"
  FIXTURE="$FIXTURE" BZR_BIN="$workspace/checkout/target/release/bzr")

run_case() {
  CASE=$1
  local expected=$2 actual=0 caller_keep=${3:-operator-keep}
  local environment=("${fixture_environment[@]}" CASE="$CASE" CALLER_KEEP="$caller_keep")
  [[ $caller_keep == unset ]] || environment+=(BZR_FUNC_KEEP="$caller_keep")
  : >"$TRACE"
  if [[ -e $ACTIVE ]]; then unlink "$ACTIVE"; fi
  if [[ -e $workspace/stop-attempt ]]; then unlink "$workspace/stop-attempt"; fi
  /usr/bin/env -i "${environment[@]}" /bin/bash --noprofile --norc \
    "$runner/run-all-versions.sh" >"$workspace/out" 2>"$workspace/err" || actual=$?
  [[ ! -e $SENTINEL ]] || {
    echo 'Fixture lookup escaped isolation.' >&2
    exit 1
  }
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
run_case success 0 unset
{
  echo build
  expected_success
} >"$workspace/expected"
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
for caller_keep in unset operator-keep; do
  run_case transient-stop-failure 1 "$caller_keep"
  printf '%s\n' start:bz50 run:bz50 end:bz50 stop:bz50 stop:bz50 \
    >"$workspace/transient-expected"
  diff -u "$workspace/transient-expected" "$TRACE"
  grep -Fq 'bz50: FAILED (container shutdown)' "$workspace/out"
  [[ $(grep -c 'NOT RUN' "$workspace/out") == 2 && ! -e $ACTIVE ]] || exit 1
done
unlink "$workspace/checkout/target/release/bzr"
run_case build-failure 25
[[ $(cat "$TRACE") == build ]] || exit 1
# Restore the prebuilt fixture for the signal case.
printf '#!/bin/sh\nexit 0\n' >"$workspace/checkout/target/release/bzr"
chmod +x "$workspace/checkout/target/release/bzr"
CASE=term
: >"$TRACE"
/usr/bin/env -i "${fixture_environment[@]}" CASE=term CALLER_KEEP=operator-keep \
  BZR_FUNC_KEEP=operator-keep /bin/bash --noprofile --norc "$runner/run-all-versions.sh" \
  >"$workspace/out" 2>"$workspace/err" &
matrix_pid=$!
for ((tick = 0; tick < 250; tick++)); do
  [[ ! -e $workspace/ready ]] || break
  sleep 0.02
done
[[ ! -e $SENTINEL ]] || {
  echo 'Fixture lookup escaped isolation.' >&2
  exit 1
}
[[ -e $workspace/ready ]] || exit 1
kill -TERM "$matrix_pid"
: >"$workspace/release"
actual=0
wait "$matrix_pid" || actual=$?
matrix_pid=''
[[ $actual == 143 ]] || exit 1
printf 'start:bz50\nrun:bz50\nend:bz50\nstop:bz50\n' >"$workspace/term-expected"
diff -u "$workspace/term-expected" "$TRACE"
mkdir "$workspace/unsafe:path"
if /usr/bin/env -i PATH=/usr/bin:/bin TMPDIR="$workspace/unsafe:path" \
  /bin/bash --noprofile --norc "$root/tools/functional-matrix-tests.sh" \
  >"$workspace/unsafe-out" 2>"$workspace/unsafe-err"; then
  echo 'Unsafe temporary path was accepted.' >&2
  exit 1
fi
grep -Fq 'Unsafe fixture path:' "$workspace/unsafe-err"
printf 'Functional matrix sequencing checks passed (nine cases).\n'

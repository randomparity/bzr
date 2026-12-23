#!/usr/bin/env bash
# Exercise the real stop command with a fake external container runtime.
set -euo pipefail
if [[ ${TMPDIR:-/tmp} == *:* ]]; then
  echo 'Unsafe fixture path: TMPDIR contains a PATH separator. Use a colon-free directory.' >&2
  exit 1
fi
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
trap 'rm -r "$workspace"' EXIT
if [[ $workspace != /* || $workspace == *:* ]]; then
  echo 'Unsafe fixture path: use an absolute, colon-free temporary directory.' >&2
  exit 1
fi
mkdir -p "$workspace/bin" "$workspace/checkout/tests/functional"
dirname_bin=$(type -P dirname)
if [[ $dirname_bin != /* || $dirname_bin == *:* ]]; then
  echo 'Unsafe fixture lookup: dirname must resolve to an absolute, colon-free executable.' >&2
  exit 1
fi
ln -s "$dirname_bin" "$workspace/bin/dirname"
cp "$root/tests/functional/"{setup-bugzilla,container-env}.sh \
  "$workspace/checkout/tests/functional/"
cat >"$workspace/bin/podman" <<'STUB'
#!/bin/bash
set -euo pipefail
printf '%s\n' "$@" >>"$STOP_TRACE"
case "$1" in
rm)
  [[ $2 == -f && $3 == "$BZR_FUNC_CONTAINER" ]]
  [[ $CASE == removed || $CASE == removed-list-failure ]] && exit 0
  exit 125
  ;;
container) exit 125 ;;
version) exit 0 ;;
ps)
  [[ $# == 4 && $2 == -a && $3 == --format && $4 == '{{.Names}}' ]]
  case "$CASE" in
  list-failure|removed-list-failure) exit 125 ;;
  survivor|slash-survivor) printf 'unrelated\nfixture.name\n' ;;
  similar|slash-similar) printf 'fixture.name-other\nother-fixture.name\nfixtureXname\n' ;;
  case-neighbor) printf 'FIXTURE.name\n' ;;
  absent|removed) : ;;
  *) exit 91 ;;
  esac
  ;;
*) exit 92 ;;
esac
STUB
chmod +x "$workspace/bin/podman"
STOP_TRACE="$workspace/trace"
SENTINEL="$workspace/runtime-sentinel"
podman() {
  printf 'unexpected runtime function\n' >>"$SENTINEL"
  return 93
}
docker() { podman; }
export -f podman docker
export SENTINEL

run_case() {
  CASE=$1
  local expected=$2 actual=0
  BZR_FUNC_CONTAINER=fixture.name
  [[ $CASE != slash-* ]] || BZR_FUNC_CONTAINER=/fixture.name
  : >"$STOP_TRACE"
  /usr/bin/env -i PATH="$workspace/bin" CASE="$CASE" STOP_TRACE="$STOP_TRACE" \
    BZR_BZ_VERSION=bz50 BZR_FUNC_CONTAINER="$BZR_FUNC_CONTAINER" \
    /bin/bash --noprofile --norc -O nocasematch \
    "$workspace/checkout/tests/functional/setup-bugzilla.sh" stop \
    >"$workspace/out" 2>"$workspace/err" || actual=$?
  [[ ! -e $SENTINEL ]] || {
    echo 'Inherited runtime function escaped isolation.' >&2
    exit 1
  }
  printf '%s\n' rm -f "$BZR_FUNC_CONTAINER" ps -a --format '{{.Names}}' \
    >"$workspace/expected-trace"
  diff -u "$workspace/expected-trace" "$STOP_TRACE"
  if [[ $actual != "$expected" ]]; then
    cat "$workspace/out" "$workspace/err" >&2
    echo "$CASE: expected exit $expected got $actual" >&2
    exit 1
  fi
  if [[ $expected == 0 ]]; then
    grep -Fq 'Container removed.' "$workspace/out"
  else
    if grep -Fq 'Container removed.' "$workspace/out"; then
      echo "$CASE: reported successful removal" >&2
      exit 1
    fi
    if [[ $CASE == *list-failure ]]; then
      grep -Fq 'Could not confirm' "$workspace/err"
    else
      grep -Fq 'survived removal' "$workspace/err"
    fi
  fi
}

run_case survivor 1
run_case absent 0
run_case similar 0
run_case list-failure 1
run_case removed 0
run_case removed-list-failure 1
run_case slash-survivor 1
run_case slash-similar 0
run_case case-neighbor 0
# Exhaust scan setup only after the captured listing, using the actual functions.
scan_functions="$workspace/checkout/tests/functional/scan-functions.sh"
awk '
  $0 == "case \"${1:-}\" in" { exit }
  /^    while \[\[ -n \$names \]\]/ { print "    ulimit -n 3" }
  { print }
' "$workspace/checkout/tests/functional/setup-bugzilla.sh" >"$scan_functions"
[[ $(grep -c 'ulimit -n 3' "$scan_functions") == 1 ]] || exit 1
cat >"$workspace/scan-test.sh" <<'STUB'
#!/bin/bash
set -euo pipefail
source "$1"
err() { builtin printf '%s\n' "$*"; }
podman() {
  case "$1" in
  rm) return 125 ;;
  ps) printf 'unrelated\nfixture.name\n' ;;
  *) return 92 ;;
  esac
}
cmd_start() { printf 'UNEXPECTED_START\n'; }
if "$2"; then exit 0; else exit $?; fi
STUB
for operation in cmd_stop cmd_reset; do
  actual=0
  /usr/bin/env -i PATH="$workspace/bin" BZR_BZ_VERSION=bz50 \
    BZR_FUNC_CONTAINER=fixture.name /bin/bash --noprofile --norc -O nocasematch \
    "$workspace/scan-test.sh" "$scan_functions" "$operation" \
    >"$workspace/scan-out" 2>"$workspace/scan-err" || actual=$?
  [[ $actual == 1 ]] || {
    echo "$operation: scan setup exhaustion accepted a surviving container" >&2
    exit 1
  }
  if grep -Eq 'Container removed\.|UNEXPECTED_START' "$workspace/scan-out"; then
    echo "$operation: scan setup exhaustion reported success or restarted" >&2
    exit 1
  fi
  grep -Fq 'survived removal' "$workspace/scan-out"
done
mkdir "$workspace/unsafe:path"
if /usr/bin/env -i PATH=/usr/bin:/bin TMPDIR="$workspace/unsafe:path" \
  /bin/bash --noprofile --norc "$root/tools/functional-stop-tests.sh" \
  >"$workspace/unsafe-out" 2>"$workspace/unsafe-err"; then
  echo 'Unsafe temporary path was accepted.' >&2
  exit 1
fi
grep -Fq 'Unsafe fixture path:' "$workspace/unsafe-err"
printf 'Functional stop verification checks passed (eleven cases).\n'

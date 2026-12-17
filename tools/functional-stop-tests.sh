#!/usr/bin/env bash
# Exercise the real stop command with a fake external container runtime.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
trap 'rm -r "$workspace"' EXIT
mkdir -p "$workspace/bin" "$workspace/checkout/tests/functional"
cp "$root/tests/functional/"{setup-bugzilla,container-env}.sh \
  "$workspace/checkout/tests/functional/"
cat >"$workspace/bin/podman" <<'STUB'
#!/bin/bash
set -euo pipefail
case "$1" in
rm)
  printf 'rm\n%s\n%s\n' "$2" "$3" >>"$STOP_TRACE"
  [[ $2 == -f && $3 == "$BZR_FUNC_CONTAINER" ]]
  [[ $CASE == removed || $CASE == removed-list-failure ]] && exit 0
  exit 125
  ;;
container) exit 125 ;;
version) exit 0 ;;
ps)
  printf 'ps\n%s\n%s\n%s\n' "$2" "$3" "$4" >>"$STOP_TRACE"
  [[ $# == 4 && $2 == -a && $3 == --format && $4 == '{{.Names}}' ]]
  case "$CASE" in
  list-failure|removed-list-failure) exit 125 ;;
  survivor|slash-survivor) printf 'unrelated\nfixture.name\n' ;;
  similar|slash-similar) printf 'fixture.name-other\nother-fixture.name\nfixtureXname\n' ;;
  absent|removed) : ;;
  *) exit 91 ;;
  esac
  ;;
*) exit 92 ;;
esac
STUB
chmod +x "$workspace/bin/podman"
export PATH="$workspace/bin:$PATH" CASE BZR_FUNC_CONTAINER=fixture.name
export STOP_TRACE="$workspace/trace"

run_case() {
  CASE=$1
  local expected=$2 actual=0
  BZR_FUNC_CONTAINER=fixture.name
  [[ $CASE != slash-* ]] || BZR_FUNC_CONTAINER=/fixture.name
  : >"$STOP_TRACE"
  bash "$workspace/checkout/tests/functional/setup-bugzilla.sh" stop \
    >"$workspace/out" 2>"$workspace/err" || actual=$?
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
printf 'Functional stop verification checks passed (eight cases).\n'

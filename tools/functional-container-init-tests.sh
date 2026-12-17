#!/usr/bin/env bash
# Exercise actual container creation without a runtime daemon or network.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
trap 'rm -r "$workspace"' EXIT
runner="$workspace/checkout/tests/functional"
mkdir -p "$runner" "$workspace/bin"
cp "$root/tests/functional/"{setup-bugzilla,container-env}.sh "$runner/"
for tool in dirname cksum cut seq grep head python3; do
  ln -s "$(command -v "$tool")" "$workspace/bin/$tool"
done
cat >"$workspace/bin/curl" <<'SH'
#!/bin/bash
printf '{}\n'
SH
cat >"$workspace/runtime" <<'SH'
#!/bin/bash
set -euo pipefail
printf '%s\n' "$*" >>"$TRACE"
case "$1 $2" in
'container inspect') exit 1 ;;
'image inspect') exit 0 ;;
'run -d')
  printf '%s\n' "$@" >"$ARGV"
  exit "${CREATE_EXIT:-0}" ;;
'port '*) printf '0.0.0.0:12345\n' ;;
'exec '*) exit 0 ;;
*) exit 90 ;;
esac
SH
chmod +x "$workspace/runtime" "$workspace/bin/curl"
export TRACE="$workspace/trace" ARGV="$workspace/argv"
for runtime in podman docker; do
  ln -s "$workspace/runtime" "$workspace/bin/$runtime"
  for status in 0 42; do
    : >"$TRACE"
    actual=0
    PATH="$workspace/bin" CREATE_EXIT=$status BZR_BZ_VERSION=bz52 \
      BZR_FUNC_CONTAINER=init-fixture BZR_FUNC_PORT=12345 \
      BZR_FUNC_IMAGE=fixture-image /bin/bash "$runner/setup-bugzilla.sh" start \
      >"$workspace/out" 2>"$workspace/err" || actual=$?
    if [[ $actual != "$status" ]]; then
      cat "$workspace/out" "$workspace/err" >&2
      echo "$runtime: expected $status, got $actual" >&2
      exit 1
    fi
    grep -qx -- --init "$ARGV"
    grep -qx -- fixture-image "$ARGV"
    if [[ $status == 42 ]] && grep -q '^port ' "$TRACE"; then
      echo 'failed creation reached health probing' >&2
      exit 1
    fi
  done
  unlink "$workspace/bin/$runtime"
done
printf 'Functional container init checks passed (two runtimes, success and failure).\n'

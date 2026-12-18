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
  BZR_FUNC_KEEP=1 "$SCRIPT_DIR/run-tests.sh"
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
  "$START_FAILED")
    RESULTS+=("$ver: FAILED (container start)")
    FAILED=1
    ;;
  *)
    RESULTS+=("$ver: FAILED")
    FAILED=1
    ;;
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

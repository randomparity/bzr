#!/bin/bash
# Run functional tests against all supported Bugzilla versions, concurrently.
# Each version has its own container, host port, and temp state, so the runs
# are independent; their output is buffered and printed whole, in version
# order, so the logs do not interleave.
# SC2329: cleanup_all is invoked through the EXIT trap.
# shellcheck disable=SC2329
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
VERSIONS=("bz50" "bz52" "bz53")
START_FAILED=99
FAILED=0
RESULTS=()
PIDS=()
LOG_DIR=$(mktemp -d /tmp/bzr-func-all.XXXXXX) || exit 1

cleanup_all() {
    [[ ${#PIDS[@]} -eq 0 ]] || kill "${PIDS[@]}" 2>/dev/null
    for ver in "${VERSIONS[@]}"; do
        BZR_BZ_VERSION="$ver" "$SCRIPT_DIR/setup-bugzilla.sh" stop 2>/dev/null || true
    done
    rm -rf "$LOG_DIR"
    return 0
}
trap cleanup_all EXIT

# Build once up front: otherwise every version's build phase queues on cargo's
# build-directory lock.
if [[ -z "${BZR_BIN:-}" || ! -x "$BZR_BIN" ]]; then
    echo "Building release binary..."
    (cd "$REPO_ROOT" && cargo build --release) || exit 1
    export BZR_BIN="$REPO_ROOT/target/release/bzr"
fi

run_version() {
    export BZR_BZ_VERSION="$1"
    "$SCRIPT_DIR/setup-bugzilla.sh" start || return "$START_FAILED"
    "$SCRIPT_DIR/run-tests.sh"
}

echo "Running ${VERSIONS[*]} concurrently; each version's output prints when it finishes."
for ver in "${VERSIONS[@]}"; do
    run_version "$ver" >"$LOG_DIR/$ver.log" 2>&1 &
    PIDS+=("$!")
done

for i in "${!VERSIONS[@]}"; do
    ver="${VERSIONS[$i]}"
    wait "${PIDS[$i]}"
    status=$?
    echo ""
    echo "╔══════════════════════════════════════════════════════════"
    echo "║  Tests for ${ver}"
    echo "╚══════════════════════════════════════════════════════════"
    echo ""
    cat "$LOG_DIR/$ver.log"
    case "$status" in
    0) RESULTS+=("${ver}: PASSED") ;;
    "$START_FAILED")
        RESULTS+=("${ver}: FAILED (container start)")
        FAILED=1
        ;;
    *)
        RESULTS+=("${ver}: FAILED")
        FAILED=1
        ;;
    esac
done
PIDS=()

echo ""
echo "╔══════════════════════════════════════════════════════════"
echo "║  Multi-Version Summary"
echo "╚══════════════════════════════════════════════════════════"
for r in "${RESULTS[@]}"; do
    echo "  $r"
done
echo ""

exit $FAILED

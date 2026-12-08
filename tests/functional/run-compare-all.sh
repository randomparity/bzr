#!/bin/bash
# Run the comparison harness against every supported Bugzilla version.
# SC2317/SC2329: cleanup_all is invoked through the EXIT trap; the diagnostic code differs between
# supported ShellCheck versions.
# shellcheck disable=SC1091,SC2317,SC2329
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VERSIONS=("bz50" "bz52" "bz53")
source "$SCRIPT_DIR/compare-executable.sh"
comparison_select_executable "$(cd "$SCRIPT_DIR/../.." && pwd)" || exit 1
_matrix_selected=$BZR_BIN
attempted=()
FAILED=0
RESULTS=()
_matrix_pair_dir=$(mktemp -d /tmp/bzr-compare-pair.XXXXXX) || exit 1

cleanup_all() {
    rm -rf "$_matrix_pair_dir"
    for ver in ${attempted[@]+"${attempted[@]}"}; do
        BZR_BZ_VERSION="$ver" "$SCRIPT_DIR/setup-bugzilla.sh" stop 2>/dev/null || true
    done
    return 0
}
trap cleanup_all EXIT

for ver in "${VERSIONS[@]}"; do
    echo ""
    echo "╔══════════════════════════════════════════════════════════"
    echo "║  Starting comparison for ${ver}"
    echo "╚══════════════════════════════════════════════════════════"
    echo ""

    export BZR_BZ_VERSION="$ver"
    attempted+=("$ver")
    if ! "$SCRIPT_DIR/setup-bugzilla.sh" reset; then
        RESULTS+=("${ver}: FAILED (container start)")
        FAILED=1
        continue
    fi

    # A fresh subshell isolates capture globals and the per-version EXIT trap.
    # Run outside an if condition so the runner retains errexit.
    # shellcheck disable=SC1091
    (source "$SCRIPT_DIR/run-compare.sh")
    version_status=$?
    if [[ $version_status -eq 0 ]]; then
        RESULTS+=("${ver}: PASSED")
    else
        RESULTS+=("${ver}: FAILED")
        FAILED=1
        [[ ! -e "$_matrix_pair_dir/preflight-failed" ]] || break
    fi
done

echo ""
echo "╔══════════════════════════════════════════════════════════"
echo "║  Comparison Multi-Version Summary"
echo "╚══════════════════════════════════════════════════════════"
for result in "${RESULTS[@]}"; do
    echo "  $result"
done
echo ""

exit "$FAILED"

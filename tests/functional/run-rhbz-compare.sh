#!/bin/bash
# shellcheck disable=SC1090,SC1091,SC2034
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/lib.sh"
source "$SCRIPT_DIR/compare-lib.sh"
source "$SCRIPT_DIR/compare-sha256.sh"
comparison_sha256_tool >/dev/null
[[ $BZ_VERSION == rhbz ]] || { echo "ERROR: requires BZR_BZ_VERSION=rhbz" >&2; exit 2; }
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
runtime=$(container_runtime)
container=$(bugzilla_container_name)
port=$(bugzilla_container_port "$runtime" "$container")
export BZ_URL="http://127.0.0.1:${port}"
export BZR_BIN="${BZR_COMPARE_BIN:-$REPO_ROOT/target/release/bzr}"
if [[ $BZR_BIN != */* ]]; then
    if ! _compare_binary_path=$(type -P -- "$BZR_BIN" && printf .); then
        printf 'ERROR: bzr comparison executable not found on PATH: %s\n' "$BZR_BIN" >&2
        printf 'Use an executable pathname or put it on PATH.\n' >&2
        exit 1
    fi
    BZR_BIN=${_compare_binary_path%$'\n.'}
fi
[[ $BZR_BIN == /* ]] || BZR_BIN="$PWD/$BZR_BIN"
[[ -f $BZR_BIN && -x $BZR_BIN ]] || { echo "ERROR: bzr comparison binary is not executable: $BZR_BIN" >&2; exit 1; }
printf 'RHBZ comparison binary: %s\n' "$BZR_BIN"
TEST_ID_PREFIX=compare
umask 077
FUNC_CONFIG_DIR=$(mktemp -d /tmp/bzr-rhbz-compare-config.XXXXXX)
COMPARE_EXCHANGE_DIR="$FUNC_CONFIG_DIR/compare"
mkdir -p "$COMPARE_EXCHANGE_DIR"
COMPARE_ADMIN_EMAIL="admin@test.bzr"
BZR_COMPARE_API_KEY="FuncTest0123456789abcdef0123456789abcdef"
export FUNC_CONFIG_DIR COMPARE_EXCHANGE_DIR COMPARE_ADMIN_EMAIL BZR_COMPARE_API_KEY
export XDG_CONFIG_HOME="$FUNC_CONFIG_DIR"
# BZR_CONFIG overrides XDG and may select a caller-owned config.
unset BZR_CONFIG
cp "$SCRIPT_DIR/compare/python-bugzilla-adapter.py" "$COMPARE_EXCHANGE_DIR/"
chmod 600 "$COMPARE_EXCHANGE_DIR/python-bugzilla-adapter.py"
cleanup() {
    local status=$?
    if [[ -n ${PYBZ_RUNTIME:-} ]] && ! pybz_sidecar_stop "$runtime"; then
        [[ $status -ne 0 ]] || status=1
    fi
    if ! rm -rf "$FUNC_CONFIG_DIR"; then
        [[ $status -ne 0 ]] || status=1
    fi
    exit "$status"
}
trap cleanup EXIT
pybz_sidecar_start "$runtime" "$container"
resource_init
server_revision=$("$runtime" exec "$container" git -C /var/www/html/bugzilla rev-parse HEAD)
binary_revision=$(git -C "$REPO_ROOT" rev-parse HEAD)
binary_checksum=$(comparison_sha256 "$BZR_BIN")
if [[ ! $server_revision =~ ^[0-9a-f]{40}$ ]] ||
    [[ ! $binary_revision =~ ^[0-9a-f]{40}$ ]] ||
    [[ ! $binary_checksum =~ ^[0-9a-f]{64}$ ]]; then
    echo "ERROR: RHBZ comparison provenance is malformed" >&2
    exit 1
fi
printf 'RHBZ server source revision: %s\n' "$server_revision"
printf 'RHBZ binary source revision: %s\n' "$binary_revision"
printf 'RHBZ binary SHA-256: %s\n' "$binary_checksum"
CURRENT_TEST_GROUP=07-rhbz-smoke
source "$SCRIPT_DIR/compare/rhbz/07-rhbz-smoke.sh"
_render_test_result
CURRENT_TEST_GROUP=09-rhbz-fields
source "$SCRIPT_DIR/compare/rhbz/09-rhbz-fields.sh"
_render_test_result
CURRENT_TEST_GROUP=08-rhbz-externalbugs
source "$SCRIPT_DIR/compare/rhbz/08-rhbz-externalbugs.sh"
_render_test_result
CURRENT_TEST_GROUP=10-rhbz-core
source "$SCRIPT_DIR/compare/rhbz/10-rhbz-core.sh"
_render_test_result
test_summary

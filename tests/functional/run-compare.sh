#!/bin/bash
# Compare bzr with python-bugzilla against one real Bugzilla instance.
# SC1091: lib.sh and compare-lib.sh are resolved from the computed script directory.
# SC2317/SC2329: cleanup is invoked through the EXIT trap.
# shellcheck disable=SC1090,SC1091,SC2034,SC2043,SC2317,SC2329
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

source "$SCRIPT_DIR/lib.sh"
source "$SCRIPT_DIR/compare-lib.sh"

# comparison_directories isolates XDG_CONFIG_HOME; the runtime needs the caller's.
FUNC_XDG_ORIG="${XDG_CONFIG_HOME:-}"
FUNC_HOME_ORIG="${HOME:-}"
FUNC_XDG_ORIG_SET="${XDG_CONFIG_HOME+x}"
FUNC_HOME_ORIG_SET="${HOME+x}"
# cleanup deletes these directories, so never take their names from the caller.
COMPARE_ROOT=""
_compare_private_stage=""

# reclaim_bugzilla <owned-runtime> — stop the server container unless the caller
# keeps it or a sidecar that this run does not own is running (ADR 0246).
reclaim_bugzilla() {
    local owned="$1" runtime
    [[ -z ${BZR_FUNC_KEEP:-} ]] || return 0
    if [[ -z $owned ]] && runtime=$(container_runtime) &&
        with_runtime_environment pybz_sidecar_running "$runtime"; then
        echo "Leaving the Bugzilla container: another comparison's sidecar is running." >&2
        return 0
    fi
    BZR_BZ_VERSION="$BZ_VERSION" \
        with_runtime_environment "$SCRIPT_DIR/setup-bugzilla.sh" stop
}

cleanup() {
    local status=$? owned="$PYBZ_RUNTIME"

    if ! redhat_shape_stop; then
        [[ $status -ne 0 ]] || status=1
    fi
    if ! _tls_cleanup; then
        [[ $status -ne 0 ]] || status=1
    fi
    if ! resource_membership_cleanup; then
        [[ $status -ne 0 ]] || status=1
    fi
    if [[ -n $owned ]]; then
        if ! pybz_proxy_stop tls; then
            [[ $status -ne 0 ]] || status=1
        fi
        if ! pybz_proxy_stop redhat; then
            [[ $status -ne 0 ]] || status=1
        fi
        if ! pybz_sidecar_stop "$owned"; then
            [[ $status -ne 0 ]] || status=1
        fi
    fi
    if ! reclaim_bugzilla "$owned"; then
        [[ $status -ne 0 ]] || status=1
    fi
    [[ -z $COMPARE_ROOT ]] || rm -rf "$COMPARE_ROOT" || true
    [[ -z $_compare_private_stage ]] || rm -rf "$_compare_private_stage" || true
    _cleanup_tmpfiles || true
    trap - EXIT
    exit "$status"
}
# `make functional-compare` has already created the container, so every later
# exit reclaims it, including a failed executable or port lookup.
trap cleanup EXIT
# As in run-tests.sh: a TERM to this PID alone waits for the active command.
trap 'exit 143' TERM

comparison_sha256_tool >/dev/null

TEST_ID_PREFIX=compare
if [[ ${BASH_SOURCE[0]} != "$0" && -n ${_matrix_pair_dir:-} ]]; then
    BZR_BIN=${_matrix_selected:?matrix executable selection missing}
    [[ ! -f $_matrix_pair_dir/ready ]] || BZR_BIN="$_matrix_pair_dir/host-bzr"
else
    source "$SCRIPT_DIR/compare-executable.sh"
    comparison_select_executable "$REPO_ROOT"
fi
BZ_PORT="${BZR_FUNC_PORT:-}"
if [[ -z "$BZ_PORT" ]]; then
    _compare_runtime=$(container_runtime) || {
        echo "ERROR: neither podman nor docker found in PATH" >&2
        exit 1
    }
    _compare_container=$(bugzilla_container_name) || {
        echo "ERROR: could not derive the Bugzilla container name" >&2
        exit 1
    }
    BZ_PORT=$(bugzilla_container_port "$_compare_runtime" "$_compare_container") || {
        echo "ERROR: could not determine Bugzilla container port for" \
            "'$_compare_container'; is it running?" \
            "(tests/functional/setup-bugzilla.sh start)" >&2
        exit 1
    }
fi
BZ_URL="http://127.0.0.1:${BZ_PORT}"

seed_server_saved_search() {
    if [[ $# -ne 3 ]]; then
        printf 'seed_server_saved_search: expected LOGIN NAME BUG_ID\n' >&2
        return 2
    fi

    local login="$1" name="$2" id="$3"
    local runtime container helper query
    if [[ -z $login || -z $name || ${#name} -gt 64 || $name == *$'\n'* ||
        ! $id =~ ^[1-9][0-9]*$ ]]; then
        printf 'seed_server_saved_search: invalid login, name, or bug ID\n' >&2
        return 2
    fi
    runtime=$(container_runtime) || return 1
    container=$(bugzilla_container_name) || return 1
    helper="$SCRIPT_DIR/compare/seed-saved-search.pl"
    query="bug_id=${id}&bug_id_type=anyexact"
    if [[ ! -r $helper ]]; then
        printf 'seed_server_saved_search: helper is unreadable\n' >&2
        return 1
    fi
    "$runtime" exec -i --workdir /var/www/html/bugzilla "$container" perl -I. - \
        "$login" "$name" "$query" <"$helper"
}

umask 077
COMPARE_ROOT=$(mktemp -d /tmp/bzr-compare-config.XXXXXX)
comparison_directories "$COMPARE_ROOT"
COMPARE_ADMIN_EMAIL="admin@test.bzr"
COMPARE_ADMIN_PASSWORD="FuncTest1!"
BZR_COMPARE_API_KEY="FuncTest0123456789abcdef0123456789abcdef"
_compare_adapter="$SCRIPT_DIR/compare/python-bugzilla-adapter.py"
if [[ ! -r $_compare_adapter ]]; then
    echo "ERROR: comparison adapter is missing or unreadable: $_compare_adapter" >&2
    exit 1
fi
cp "$_compare_adapter" "$COMPARE_EXCHANGE_DIR/python-bugzilla-adapter.py"
chmod 600 "$COMPARE_EXCHANGE_DIR/python-bugzilla-adapter.py"
if [[ ! -r $COMPARE_EXCHANGE_DIR/python-bugzilla-adapter.py ]]; then
    echo "ERROR: comparison adapter staging failed" >&2
    exit 1
fi
pybz_stage_proxy "$SCRIPT_DIR/tls-proxy.py" tls-proxy.py >/dev/null
pybz_stage_proxy "$SCRIPT_DIR/redhat-shape-proxy.py" redhat-proxy.py >/dev/null
export BZ_URL BZR_BIN COMPARE_EXCHANGE_DIR COMPARE_ADMIN_EMAIL COMPARE_ADMIN_PASSWORD
export BZR_COMPARE_API_KEY
CURRENT_TEST_GROUP=""
_compare_runtime="${_compare_runtime:-}"

if [[ -z "$_compare_runtime" ]]; then
    _compare_runtime=$(container_runtime) || {
        echo "ERROR: neither podman nor docker found in PATH" >&2
        exit 1
    }
fi
_compare_container=$(bugzilla_container_name) || {
    echo "ERROR: could not derive the Bugzilla container name" >&2
    exit 1
}
pybz_sidecar_start "$_compare_runtime" "$_compare_container"
# Host executables stay outside the sidecar's writable /work mount.
if [[ ${BASH_SOURCE[0]} != "$0" && -n ${_matrix_pair_dir:-} ]]; then
    _pair_stage=$_matrix_pair_dir
else
    _compare_private_stage=$(mktemp -d /tmp/bzr-compare-pair.XXXXXX)
    _pair_stage=$_compare_private_stage
fi
_compare_sidecar=$(pybz_sidecar_name)
if ! python3 "$SCRIPT_DIR/pybz/comparison_artifacts.py" "$_compare_runtime" "$_compare_sidecar" \
    "$_pair_stage" "$BZR_BIN"; then
    touch "$_pair_stage/preflight-failed"
    exit 1
fi
BZR_BIN="$_pair_stage/host-bzr"
resource_init

for _phase in \
    00-products \
    01-bug-lifecycle \
    02-comments \
    03-attachments \
    04-users-groups \
    05-products-components \
    06-auth-config-tls; do
    if [[ $_phase == 03-attachments ]]; then
        seed_comparison_attachment_flag_type
    fi
    CURRENT_TEST_GROUP="$_phase"
    source "$SCRIPT_DIR/compare/${_phase}.sh"
    _render_test_result
done

echo "── Comparison cleanup (${BZ_VERSION}) ───────────────────────────"
echo "  Cleaning up temp files..."

if test_summary; then
    exit 0
else
    exit 1
fi

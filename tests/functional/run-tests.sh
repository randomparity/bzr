#!/bin/bash
# Functional test runner for bzr CLI against a real Bugzilla instance.
# Prerequisites: Bugzilla container running (see setup-bugzilla.sh).
#
# Orchestrator: this file owns setup (constants, shared globals, cleanup trap)
# and the summary. Each phase runs in its own foreground subshell. Constants
# and fixture inputs are consumed by the sourced phase files; shellcheck cannot
# follow the dynamic `source` in the phase loop, so disable its unused-variable
# warning for them here.
# SC1091: lib.sh is resolved from the computed script directory.
# SC2317/SC2329: cleanup is invoked through the EXIT trap (the diagnostic code
# differs between supported ShellCheck versions).
# shellcheck disable=SC1090,SC1091,SC2034,SC2317,SC2329
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

# ── Source helpers ───────────────────────────────────────────────────
source "$SCRIPT_DIR/lib.sh"
TEST_ID_PREFIX=

# ── Constants ────────────────────────────────────────────────────────
BZ_PORT="${BZR_FUNC_PORT:-}"
if [[ -z "$BZ_PORT" ]]; then
    _bz_runtime=$(container_runtime) || {
        echo "ERROR: neither podman nor docker found in PATH" >&2
        exit 1
    }
    _bz_container=$(bugzilla_container_name) || {
        echo "ERROR: could not derive the Bugzilla container name" >&2
        exit 1
    }
    BZ_PORT=$(bugzilla_container_port "$_bz_runtime" "$_bz_container") || {
        echo "ERROR: could not determine Bugzilla container port for" \
            "'$_bz_container'; is it running?" \
            "(tests/functional/setup-bugzilla.sh start)" >&2
        exit 1
    }
fi
BZ_URL="http://127.0.0.1:${BZ_PORT}"
ADMIN_EMAIL="admin@test.bzr"
ADMIN_PASSWORD="FuncTest1!"
API_KEY="FuncTest0123456789abcdef0123456789abcdef"

# Failed or skipped fixture creation leaves an empty ID, including when the
# caller has exported a variable with the same name.
BUG1=""
BUG2=""
BUG3=""
BUG4=""
RESTRICTED_BUG=""

# ── Config isolation ─────────────────────────────────────────────────
FUNC_CONFIG_DIR=$(mktemp -d /tmp/bzr-func-config.XXXXXX)
FUNC_XDG_ORIG="${XDG_CONFIG_HOME:-}"
FUNC_HOME_ORIG="${HOME:-}"
FUNC_XDG_ORIG_SET="${XDG_CONFIG_HOME+x}"
FUNC_HOME_ORIG_SET="${HOME+x}"
export XDG_CONFIG_HOME="$FUNC_CONFIG_DIR"
# BZR_CONFIG takes precedence over XDG_CONFIG_HOME and may name a caller's config.
unset BZR_CONFIG
# Server selection must come from each phase rather than the caller's shell.
unset BZR_SERVER
# An inherited RUST_LOG overrides the verbosity flags used by tracing assertions.
unset RUST_LOG
# Ordinary interaction controls must not inherit an agent's input policy.
unset BZR_NO_INPUT
FUNC_ATTACH_FILE="$FUNC_CONFIG_DIR/attach.txt"
FUNC_DOWNLOAD_FILE="$FUNC_CONFIG_DIR/downloaded.txt"
FUNC_PRIVATE_HYBRID_FILE="$FUNC_CONFIG_DIR/private-hybrid.txt"
FUNC_PRIVATE_XMLRPC_FILE="$FUNC_CONFIG_DIR/private-xmlrpc.txt"

cleanup() {
    rm -rf "$FUNC_CONFIG_DIR" || echo 'WARNING: could not remove functional config directory' >&2
    _cleanup_tmpfiles || echo 'WARNING: could not release functional capture files' >&2
    # Reclaim the container this run used (ADR 0067). Guarded: the script runs
    # under `set -e` and an EXIT trap must not change the run's exit status.
    # The runtime needs its original configuration even after isolation is removed.
    if [[ -z "${BZR_FUNC_KEEP:-}" ]]; then
        BZR_BZ_VERSION="$BZ_VERSION" \
            with_runtime_environment "$SCRIPT_DIR/setup-bugzilla.sh" stop ||
            echo "WARNING: could not reclaim the Bugzilla container (see above);" \
                "set BZR_FUNC_KEEP=1 to keep it deliberately." >&2
    fi
    return 0
}
trap cleanup EXIT

# Bash defers a trapped signal while waiting for a foreground command. A TERM
# to this PID alone must not remove the container underneath an active phase.
trap 'exit 143' TERM

phase_cleanup() {
    redhat_shape_stop || echo 'WARNING: could not stop phase Red Hat proxy' >&2
    _tls_cleanup || echo 'WARNING: could not clean up phase TLS fixture' >&2
    return 0
}

write_phase_state() {
    local field
    for field in "$@"; do
        printf '%s\0' "${!field}"
    done
}

valid_failed_test_ids() {
    local history=$1 seen=$2 expected=$3
    [[ $history == "$FAILED_TEST_IDS"* && $history == *$'\n' ]] || return 1

    local added=${history#"$FAILED_TEST_IDS"} id unique=$'\n'
    while [[ -n $added ]]; do
        id=${added%%$'\n'*}
        added=${added#*$'\n'}
        [[ $id =~ ^${_phase}/${FUNCTIONAL_TEST_SLUG_PATTERN}$ ]] || return 1
        functional_test_id_seen "$seen" "$id" || return 1
        if functional_test_id_seen "$unique" "$id"; then return 1; fi
        unique+="$id"$'\n'
        expected=$((expected - 1))
    done
    [[ $expected == 0 ]]
}

read_phase_state() {
    local field value normalized previous index=0 total=0
    local phase_failures phase_seen
    local values=()
    for field in "$@"; do
        if ! IFS= read -r -d '' value; then
            echo "ERROR: phase $_phase did not report $field" >&2
            return 1
        fi
        case "$field" in
            PASS_COUNT|FAIL_COUNT|SKIP_COUNT)
                previous=${!field}
                # Bash 3.2 clamps out-of-range printf values without failing.
                # Round-trip first so arithmetic only sees representable decimals.
                if [[ ! $value =~ ^(0|[1-9][0-9]*)$ ]] ||
                    ! printf -v normalized '%d' "$value" 2>/dev/null ||
                    [[ $normalized != "$value" ]] ||
                    ((value < previous || total + value < total)); then
                    echo "ERROR: phase $_phase reported an invalid $field" >&2
                    return 1
                fi
                total=$((total + value))
                if [[ $field == FAIL_COUNT ]]; then phase_failures=$((value - previous)); fi
                ;;
            SEEN_TEST_IDS)
                if [[ $value != "$SEEN_TEST_IDS"* || $value != *$'\n' ]]; then
                    echo "ERROR: phase $_phase lost or truncated test ID history" >&2
                    return 1
                fi
                phase_seen=$'\n'${value#"$SEEN_TEST_IDS"}
                ;;
            FAILED_TEST_IDS)
                if ! valid_failed_test_ids "$value" "$phase_seen" "$phase_failures"; then
                    echo "ERROR: phase $_phase reported invalid failed test IDs" >&2
                    return 1
                fi
                ;;
            BUG1|BUG2|BUG3|BUG4|RESTRICTED_BUG)
                if [[ -n $value ]] && {
                    [[ ! $value =~ ^[1-9][0-9]*$ ]] ||
                        ! printf -v normalized '%u' "$value" 2>/dev/null ||
                        [[ $normalized != "$value" ]]
                }; then
                    echo "ERROR: phase $_phase reported an invalid $field" >&2
                    return 1
                fi
                ;;
        esac
        values+=("$value")
    done
    if IFS= read -r -d '' value || [[ -n $value ]]; then
        echo "ERROR: phase $_phase reported extra data" >&2
        return 1
    fi
    for field in "$@"; do
        printf -v "$field" '%s' "${values[index]}"
        index=$((index + 1))
    done
}

for _phase in \
    00-build 01-config 02-server-auth 02c-tls-inline 03-products 04-components \
    05-fields-classifications 06-users 07-groups 08-bugs 08b-bugs-paging \
    08c-bugs-create-fields 08d-bug-update-from-json 08e-bugs-restricted-access \
    08f-bug-saved-search \
    08g-bug-arbitrary-fields \
    08h-terminal-escaping \
    08i-batch-error-escaping \
    09-bug-relationships 09b-bug-collision 09c-bug-links 09d-bug-undo \
    10-bug-clone 11-batch-update 11b-bug-verbs 12-my-bugs 13-templates 14-queries \
    15-comments 15b-comments-private 16-attachments 16b-attachments-private 16c-attachments-large \
    17-global-options 17b-arg-validation 17c-safe-status-retries 18-completion-schema 18a-json-envelope \
    18b-http-error-preview 18c-skills-install 18d-dependency-analysis \
    18e-release-readiness 18f-project-manager-reporting 18g-weekly-status 18h-cli-diagnostics 99-sequences; do
    reported=(PASS_COUNT FAIL_COUNT SKIP_COUNT SEEN_TEST_IDS FAILED_TEST_IDS)
    case "$_phase" in
        00-build) reported+=(BZR_BIN) ;;
        08-bugs) reported+=(BUG1 BUG2 BUG3 BUG4) ;;
        08e-bugs-restricted-access) reported+=(RESTRICTED_BUG) ;;
    esac
    (
        readonly -a reported
        trap phase_cleanup EXIT
        # shellcheck source=/dev/null
        CURRENT_TEST_GROUP="$_phase"
        source "$SCRIPT_DIR/phases/${_phase}.sh"
        write_phase_state "${reported[@]}" >&3
    ) 3>|"$FUNC_CONFIG_DIR/phase-state"
    read_phase_state "${reported[@]}" <"$FUNC_CONFIG_DIR/phase-state"
    if [[ $_phase == 00-build ]]; then export BZR_BIN; fi
done

# ══════════════════════════════════════════════════════════════════════
# Phase 17: Summary
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 17: Cleanup (${BZ_VERSION}) ──────────────────────────────"
echo "  Cleaning up temp files..."
# cleanup runs via trap

if test_summary; then
    exit 0
else
    exit 1
fi

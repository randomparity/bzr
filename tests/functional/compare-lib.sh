#!/bin/bash
# Comparison helpers for the python-bugzilla sidecar runners.
# Source after lib.sh, which owns SCRIPT_DIR, capture state and the test lifecycle.
# shellcheck source=tests/functional/compare-sha256.sh
source "${BASH_SOURCE[0]%/*}/compare-sha256.sh"

PYBZ_RUNTIME=""

# lib.sh _render_test_result reads the result fields this assigns.
# shellcheck disable=SC2034
expect_gap() {
    local issue="${1:-}"

    if [[ $# -ne 1 || ! $issue =~ ^[1-9][0-9]*$ ]]; then
        printf 'expect_gap: expected one positive decimal issue number\n' >&2
        return 2
    fi
    if [[ $GAP_APPLIED -ne 0 ]]; then
        printf 'expect_gap: an expected gap was already applied to this test\n' >&2
        return 2
    fi
    if [[ $TEST_RESULT_PENDING -ne 1 ]]; then
        printf 'expect_gap: the current test has no pass or fail outcome\n' >&2
        return 2
    fi

    case "$LAST_TEST_RESULT" in
    FAIL)
        FAIL_COUNT=$((FAIL_COUNT - 1))
        GAP_COUNT=$((GAP_COUNT + 1))
        LAST_TEST_RESULT="GAP"
        LAST_TEST_REASON=""
        LAST_GAP_ISSUE="$issue"
        LAST_TEST_SHOW_CAPTURE=0
        GAP_APPLIED=1
        _render_test_result
        ;;
    PASS)
        PASS_COUNT=$((PASS_COUNT - 1))
        FAIL_COUNT=$((FAIL_COUNT + 1))
        LAST_TEST_RESULT="FAIL"
        LAST_TEST_REASON="expected gap issue #$issue appears resolved"
        LAST_TEST_SHOW_CAPTURE=0
        GAP_APPLIED=1
        _render_test_result
        ;;
    *)
        printf 'expect_gap: the current test has no pass or fail outcome\n' >&2
        return 2
        ;;
    esac
    return 0
}

# Run the release artifact in the comparison sidecar. This is limited to
# fixtures that need the sidecar's private DNS aliases; production bzr always
# runs on the invoking host.
run_bzr_in_pybz() {
    if [[ -z ${PYBZ_RUNTIME:-} ]]; then
        return 2
    fi
    local sidecar
    sidecar=$(pybz_sidecar_name) || return 1
    set +e
    "$PYBZ_RUNTIME" exec --env XDG_CONFIG_HOME=/work/compare/bzr-config \
        --env BZR_COMPARE_API_KEY "$sidecar" /tmp/bzr-compare/bzr --json "$@" \
        >"$BZR_STDOUT_RAW" 2>"$BZR_STDERR"
    BZR_EXIT=$?
    set -e
    _project_envelope
    return 0
}

# The tag is the image's only input, so checkouts with the same Containerfile
# share one image and a different Containerfile cannot move their tag (ADR 0246).
pybz_image_name() {
    local digest

    digest=$(comparison_sha256 "$SCRIPT_DIR/pybz/Containerfile") || return 1
    printf 'localhost/bzr-pybz:%s' "$digest"
    return 0
}

pybz_image_ensure() {
    local runtime="$1" image

    image=$(pybz_image_name) || return 1
    if "$runtime" image inspect "$image" >/dev/null 2>&1; then
        return 0
    fi
    # Without a build context, a COPY fails instead of adding an unhashed input.
    "$runtime" build -t "$image" - <"$SCRIPT_DIR/pybz/Containerfile"
}

pybz_sidecar_name() {
    local checkout_id

    checkout_id=$(bugzilla_checkout_id) || return 1
    printf 'bzr-pybz-%s-%s' "$BZ_VERSION" "$checkout_id"
    return 0
}

pybz_sidecar_running() {
    local runtime="$1" sidecar state

    sidecar=$(pybz_sidecar_name) || return 1
    state=$("$runtime" container inspect --format '{{.State.Running}}' "$sidecar" 2>/dev/null) ||
        return 1
    [[ $state == true ]]
}

comparison_directories() {
    local root
    mkdir -p "$1/host" "$1/work/compare" || return 1
    root=$(cd "$1" && pwd -P) || return 1
    # shellcheck disable=SC2034 # Read by lib.sh host CLI invocation and auth fixtures.
    BZR_HOST_CONFIG_DIR="$root/host"
    FUNC_CONFIG_DIR="$root/work"
    COMPARE_EXCHANGE_DIR="$FUNC_CONFIG_DIR/compare"
    unset FUNC_HOME_ORIG_SET FUNC_XDG_ORIG_SET
}

pybz_sidecar_start() {
    if [[ $# -ne 2 ]]; then
        printf 'pybz_sidecar_start: expected runtime and Bugzilla container\n' >&2
        return 2
    fi
    if [[ ! -d ${FUNC_CONFIG_DIR:-} ]]; then
        printf 'pybz_sidecar_start: FUNC_CONFIG_DIR must name a directory\n' >&2
        return 2
    fi

    local runtime="$1"
    local bugzilla_container="$2"
    local image
    local sidecar

    image=$(pybz_image_name) || return 1
    sidecar=$(pybz_sidecar_name) || return 1
    if ! "$runtime" container inspect "$bugzilla_container" >/dev/null 2>&1; then
        printf 'pybz_sidecar_start: Bugzilla container not found: %s\n' "$bugzilla_container" >&2
        return 1
    fi
    if pybz_sidecar_running "$runtime"; then
        printf 'pybz_sidecar_start: sidecar is already running: %s; stop the active comparison first\n' \
            "$sidecar" >&2
        return 1
    fi
    pybz_image_ensure "$runtime" || return 1
    if "$runtime" container inspect "$sidecar" >/dev/null 2>&1; then
        "$runtime" rm "$sidecar" >/dev/null || return 1
    fi

    # Rootless runtimes and Docker Desktop map container root to the caller; a Docker
    # daemon that runs as root does not. A file in the real mount shows which one this
    # is. With --user, rootless Podman would write files as a subordinate ID instead.
    local options=(--volume "${FUNC_CONFIG_DIR}:/work:Z")
    local owner_probe="$FUNC_CONFIG_DIR/.sidecar-owner"
    if ! "$runtime" run --rm --network none "${options[@]}" "$image" \
        touch /work/.sidecar-owner || [[ ! -e $owner_probe ]]; then
        printf 'pybz_sidecar_start: a container could not create a file in %s; check that %s can mount it\n' \
            "$FUNC_CONFIG_DIR" "$runtime" >&2
        return 1
    fi
    if [[ ! -O $owner_probe ]]; then
        options+=(--user "$(id -u):$(id -g)" --env HOME=/tmp)
    fi
    rm -f "$owner_probe" || return 1

    # Own the sidecar before creating it: a failed run can leave a container behind.
    PYBZ_RUNTIME="$runtime"
    "$runtime" run -d \
        --name "$sidecar" \
        --network "container:${bugzilla_container}" \
        "${options[@]}" \
        "$image" >/dev/null || return 1
    return 0
}

pybz_auth_cache_clear() {
    if [[ -z ${PYBZ_RUNTIME:-} ]]; then
        printf 'pybz_auth_cache_clear: active sidecar required\n' >&2
        return 2
    fi

    local sidecar

    sidecar=$(pybz_sidecar_name) || return 1
    # shellcheck disable=SC2016 # HOME expands in the sidecar shell.
    "$PYBZ_RUNTIME" exec "$sidecar" sh -c '# pybz-auth-cache-clear
rm -f "$HOME/.cache/bzr-comparison/python-bugzilla-token" \
    "$HOME/.cache/bzr-comparison/python-bugzilla-stale-token"'
}

pybz_sidecar_stop() {
    if [[ $# -ne 1 ]]; then
        printf 'pybz_sidecar_stop: expected runtime\n' >&2
        return 2
    fi

    local runtime="$1"
    local sidecar

    sidecar=$(pybz_sidecar_name) || return 1
    if "$runtime" container inspect "$sidecar" >/dev/null 2>&1; then
        if ! "$runtime" rm -f "$sidecar" >/dev/null; then
            printf 'pybz_sidecar_stop: could not remove sidecar: %s\n' "$sidecar" >&2
            return 1
        fi
    fi
    PYBZ_RUNTIME=""
    return 0
}

pybz_stage_proxy() {
    if [[ $# -ne 2 || ! -f $1 || ! -r $1 || -L $1 || ! -d ${COMPARE_EXCHANGE_DIR:-} ]]; then
        printf 'pybz_stage_proxy: expected a readable repository file and exchange directory\n' >&2
        return 2
    fi
    local source="$1" destination="$2" source_dir staged
    source_dir=$(cd "$(dirname "$source")" && pwd -P) || return 1
    if [[ $source_dir != "$SCRIPT_DIR" || ! $destination =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]]; then
        printf 'pybz_stage_proxy: source or destination is outside the fixed proxy surface\n' >&2
        return 2
    fi
    staged="$COMPARE_EXCHANGE_DIR/$destination"
    cp "$source" "$staged" || return 1
    chmod 600 "$staged" || return 1
    printf '/work/compare/%s\n' "$destination"
}
_pybz_proxy_pid_alive() {
    local sidecar
    sidecar=$(pybz_sidecar_name) || return 1
    # shellcheck disable=SC2016 # $1 is expanded by the sidecar shell.
    "$PYBZ_RUNTIME" exec "$sidecar" sh -c '# pybz-proxy-alive
kill -0 "$1" 2>/dev/null' sh "$1"
}
pybz_proxy_start() {
    if [[ $# -lt 2 || $# -gt 3 || ! $2 =~ ^[0-9]+$ || ${#2} -gt 5 ||
        $2 -lt 1 || $2 -gt 65535 ||
        -z ${PYBZ_RUNTIME:-} || ! -d ${COMPARE_EXCHANGE_DIR:-} ]]; then
        printf 'pybz_proxy_start: expected kind, decimal port, and optional certificate directory\n' >&2
        return 2
    fi
    local kind="$1" port="$2" cert_dir="${3:-}" script log pid_file old_pid pid pid_temp
    case "$kind" in
    redhat)
        [[ $# -eq 2 ]] || return 2
        script=/work/compare/redhat-proxy.py
        ;;
    tls)
        if [[ $# -ne 3 || ! $cert_dir =~ ^[A-Za-z0-9][A-Za-z0-9._/-]*$ ||
            $cert_dir == *..* ]]; then
            printf 'pybz_proxy_start: invalid certificate directory\n' >&2
            return 2
        fi
        script=/work/compare/tls-proxy.py
        ;;
    *)
        printf 'pybz_proxy_start: kind must be tls or redhat\n' >&2
        return 2
        ;;
    esac
    local host_script="$COMPARE_EXCHANGE_DIR/${script##*/}"
    if [[ ! -f $host_script || ! -r $host_script || -L $host_script ]]; then
        printf 'pybz_proxy_start: staged proxy is missing or unreadable\n' >&2
        return 1
    fi
    if [[ $kind == tls &&
        (! -f ${FUNC_CONFIG_DIR:-}/$cert_dir/server.crt ||
            ! -f ${FUNC_CONFIG_DIR:-}/$cert_dir/server.key) ]]; then
        printf 'pybz_proxy_start: certificate material is missing\n' >&2
        return 1
    fi
    log="$COMPARE_EXCHANGE_DIR/${kind}.proxy.log"
    pid_file="$COMPARE_EXCHANGE_DIR/${kind}.proxy.pid"
    if [[ -e $pid_file ]]; then
        IFS= read -r old_pid <"$pid_file" || true
        if [[ ! $old_pid =~ ^[1-9][0-9]*$ ]]; then
            printf 'pybz_proxy_start: malformed prior PID for %s\n' "$kind" >&2
            return 1
        fi
        if _pybz_proxy_pid_alive "$old_pid"; then
            printf 'pybz_proxy_start: %s proxy is already running\n' "$kind" >&2
            return 1
        fi
        rm -f "$pid_file"
    fi
    local log_temp
    log_temp=$(mktemp "$COMPARE_EXCHANGE_DIR/.${kind}.proxy.log.XXXXXX") || return 1
    chmod 600 "$log_temp" || return 1
    mv "$log_temp" "$log" || return 1
    local sidecar
    sidecar=$(pybz_sidecar_name) || return 1
    # shellcheck disable=SC2016 # positional values expand only in the sidecar shell.
    pid=$("$PYBZ_RUNTIME" exec "$sidecar" sh -c '# pybz-proxy-start
set -eu
if [ "$1" = tls ]; then
  python "$2" "$3" 127.0.0.1 80 "/work/$4/server.crt" \
    "/work/$4/server.key" >"$5" 2>&1 &
else
  BZR_FUNC_REDHAT_MODE=bearer-auth python "$2" "$3" 80 >"$5" 2>&1 &
fi
printf "%s\n" "$!"' sh "$kind" "$script" "$port" "$cert_dir" \
        "/work/compare/${kind}.proxy.log") || return 1
    if [[ ! $pid =~ ^[1-9][0-9]*$ ]]; then
        printf 'pybz_proxy_start: proxy returned an invalid PID\n' >&2
        return 1
    fi
    pid_temp=$(mktemp "$COMPARE_EXCHANGE_DIR/.${kind}.proxy.pid.XXXXXX") || return 1
    printf '%s\n' "$pid" >"$pid_temp"
    chmod 600 "$pid_temp" || return 1
    mv "$pid_temp" "$pid_file" || return 1
    local attempt=0 ready_line
    while [[ $attempt -lt 30 ]]; do
        if IFS= read -r ready_line <"$log" &&
            [[ $ready_line == "BZR_PROXY_READY $((10#$port))" ]] &&
            "$PYBZ_RUNTIME" exec "$sidecar" python -c \
                'import socket, sys
socket.create_connection(("127.0.0.1", int(sys.argv[1])), 1).close()' \
                "$port" >/dev/null 2>&1; then
            if ! _pybz_proxy_pid_alive "$pid"; then
                printf 'pybz_proxy_start: %s proxy exited before readiness confirmation\n' \
                    "$kind" >&2
                pybz_proxy_stop "$kind" || true
                return 1
            fi
            printf '%s\n' "$log"
            return 0
        fi
        sleep 1
        attempt=$((attempt + 1))
    done
    local diagnostic='no startup detail'
    if grep -Fq 'Address already in use' "$log"; then
        diagnostic='port unavailable'
    elif [[ -s $log ]]; then
        diagnostic='proxy exited during startup'
    fi
    printf 'pybz_proxy_start: %s proxy was not ready after 30 attempts (%s)\n' \
        "$kind" "$diagnostic" >&2
    pybz_proxy_stop "$kind" || true
    return 1
}
pybz_proxy_stop() {
    if [[ $# -ne 1 || $1 != tls && $1 != redhat || -z ${PYBZ_RUNTIME:-} ||
        ! -d ${COMPARE_EXCHANGE_DIR:-} ]]; then
        printf 'pybz_proxy_stop: expected tls or redhat with an active sidecar\n' >&2
        return 2
    fi
    local kind="$1" pid_file="$COMPARE_EXCHANGE_DIR/${1}.proxy.pid" pid sidecar attempt
    [[ -e $pid_file ]] || return 0
    IFS= read -r pid <"$pid_file" || true
    if [[ ! $pid =~ ^[1-9][0-9]*$ ]]; then
        printf 'pybz_proxy_stop: malformed PID for %s\n' "$kind" >&2
        return 1
    fi
    sidecar=$(pybz_sidecar_name) || return 1
    if _pybz_proxy_pid_alive "$pid"; then
        # shellcheck disable=SC2016 # $1 is expanded by the sidecar shell.
        "$PYBZ_RUNTIME" exec "$sidecar" sh -c '# pybz-proxy-stop
kill -TERM "$1" 2>/dev/null || true' sh "$pid" || return 1
        attempt=0
        while _pybz_proxy_pid_alive "$pid" && [[ $attempt -lt 30 ]]; do
            sleep 0.1
            attempt=$((attempt + 1))
        done
        if _pybz_proxy_pid_alive "$pid"; then
            # shellcheck disable=SC2016 # $1 is expanded by the sidecar shell.
            "$PYBZ_RUNTIME" exec "$sidecar" sh -c 'kill -KILL "$1" 2>/dev/null || true' \
                sh "$pid" || return 1
        fi
    fi
    rm -f "$pid_file"
}
pybz_redhat_alias_install() {
    if [[ -z ${PYBZ_RUNTIME:-} ]]; then
        printf 'pybz_redhat_alias_install: expected an active sidecar\n' >&2
        return 2
    fi
    local sidecar
    sidecar=$(pybz_sidecar_name) || return 1
    "$PYBZ_RUNTIME" exec --user 0 "$sidecar" sh -c '# pybz-redhat-alias
grep -Eq "^[[:space:]]*127\\.0\\.0\\.1[[:space:]]+bugzilla\\.redhat\\.com([[:space:]]|$)" \
  /etc/hosts || printf "127.0.0.1 bugzilla.redhat.com\\n" >>/etc/hosts'
}
_run_pybz_command() {
    local command="$1"
    local sidecar
    shift

    if [[ -z $PYBZ_RUNTIME ]]; then
        printf '_run_pybz_command: sidecar has not been started\n' >&2
        return 2
    fi
    sidecar=$(pybz_sidecar_name) || return 1
    set +e
    "$PYBZ_RUNTIME" exec "$sidecar" "$command" "$@" >"$BZR_STDOUT_RAW" 2>"$BZR_STDERR"
    BZR_EXIT=$?
    set -e
    _project_envelope
    return 0
}

run_pybz() { _run_pybz_command bugzilla "$@"; }

run_pybz_adapter() {
    _run_pybz_command python /work/compare/python-bugzilla-adapter.py "$@"
}

pybz_write_api_key_identity_request() (
    if [[ $# -ne 4 || ! ${1:-} =~ ^[a-z0-9][a-z0-9-]*$ ||
        ! -d ${COMPARE_EXCHANGE_DIR:-} ]]; then
        printf 'pybz_write_api_key_identity_request: expected safe name, URL, API key, and username\n' >&2
        return 2
    fi
    local name="$1" url="$2" api_key="$3" username="$4"
    local output="$COMPARE_EXCHANGE_DIR/${name}.pybz.input.json"
    local url_source="$COMPARE_EXCHANGE_DIR/.api-key-identity.url.source" status=0
    local key_source="$COMPARE_EXCHANGE_DIR/.api-key-identity.key.source"
    local username_source="$COMPARE_EXCHANGE_DIR/.api-key-identity.username.source"
    umask 077
    trap 'rm -f -- "$url_source" "$key_source" "$username_source" || :' EXIT
    printf '%s' "$url" >"$url_source"
    printf '%s' "$api_key" >"$key_source"
    printf '%s' "$username" >"$username_source"
    jq -ecn --rawfile url "$url_source" --rawfile api_key "$key_source" \
        --rawfile username "$username_source" \
        '{url:$url, api_key:$api_key, username:$username}' >"$output" || status=$?
    if [[ $status -ne 0 ]]; then
        rm -f -- "$output"
        return "$status"
    fi
    chmod 600 "$output"
    printf '%s\n' "$output"
)
# Shared mechanics for resource comparison phases.
RESOURCE_GAP_ELIGIBLE=0
RESOURCE_GAP_FILE=""
RESOURCE_SERVER="compare-resource"
RESOURCE_MEMBERSHIPS=""

resource_init() {
    if [[ ! -d ${COMPARE_EXCHANGE_DIR:-} ]]; then
        printf 'resource_init: COMPARE_EXCHANGE_DIR must name a directory\n' >&2
        return 2
    fi
    run_bzr config set-server "$RESOURCE_SERVER" --url "$BZ_URL" \
        --api-key-env BZR_COMPARE_API_KEY --email "$COMPARE_ADMIN_EMAIL" \
        --auth-method query_param
    if [[ $BZR_EXIT -ne 0 ]]; then
        printf 'resource_init: could not configure matching query-parameter auth\n' >&2
        return 1
    fi
    RESOURCE_GAP_ELIGIBLE=0
    RESOURCE_GAP_FILE="$COMPARE_EXCHANGE_DIR/.resource-gap-eligible"
    RESOURCE_MEMBERSHIPS=""
}

resource_membership_record() {
    local user="$1" group="$2" entry

    entry="$user"$'\t'"$group"
    if [[ $'\n'${RESOURCE_MEMBERSHIPS}$'\n' != *$'\n'"$entry"$'\n'* ]]; then
        RESOURCE_MEMBERSHIPS="${RESOURCE_MEMBERSHIPS:+${RESOURCE_MEMBERSHIPS}$'\n'}$entry"
    fi
}

resource_membership_clear() {
    local user="$1" group="$2" entry candidate
    local remaining=""

    entry="$user"$'\t'"$group"
    while IFS= read -r candidate; do
        if [[ -n $candidate && $candidate != "$entry" ]]; then
            remaining="${remaining:+${remaining}$'\n'}$candidate"
        fi
    done <<<"$RESOURCE_MEMBERSHIPS"
    RESOURCE_MEMBERSHIPS="$remaining"
}

resource_membership_cleanup() {
    local entry user group status=0

    while IFS= read -r entry; do
        [[ -n $entry ]] || continue
        IFS=$'\t' read -r user group <<<"$entry"
        run_bzr --server "$RESOURCE_SERVER" group remove-user --group "$group" --user "$user"
        if [[ $BZR_EXIT -ne 0 ]]; then
            printf 'could not clean comparison membership for %s in %s\n' "$user" "$group" >&2
            status=1
        fi
    done <<<"$RESOURCE_MEMBERSHIPS"
    RESOURCE_MEMBERSHIPS=""
    return "$status"
}

resource_name_is_safe() {
    [[ $1 =~ ^[a-z0-9][a-z0-9-]*$ ]]
}

resource_capture_bzr() {
    local name="$1"

    cp "$BZR_STDOUT" "$COMPARE_EXCHANGE_DIR/${name}.bzr.stdout.json"
    cp "$BZR_STDOUT_RAW" "$COMPARE_EXCHANGE_DIR/${name}.bzr.raw"
    cp "$BZR_STDERR" "$COMPARE_EXCHANGE_DIR/${name}.bzr.stderr"
    printf '%s\n' "$BZR_EXIT" >"$COMPARE_EXCHANGE_DIR/${name}.bzr.exit"
}

resource_bzr() {
    local name="$1" api="$2" expected_transport="$3"
    shift 3

    if ! resource_name_is_safe "$name"; then
        test_fail "invalid resource capture name"
        return 1
    fi
    RUST_LOG=bzr=debug run_bzr --server "$RESOURCE_SERVER" --api "$api" "$@"
    resource_capture_bzr "$name"
    if [[ $BZR_EXIT -ne 0 ]]; then
        test_fail "bzr $name failed with exit $BZR_EXIT"
        return 1
    fi
    if ! jq -e . "$BZR_STDOUT" >/dev/null; then
        test_fail "bzr $name returned invalid JSON evidence"
        return 1
    fi
    if ! observe_bzr_transport || [[ $BZR_TRANSPORT != "$expected_transport" ]]; then
        test_fail "bzr $name did not prove $expected_transport transport"
        return 1
    fi
    printf '%s\n' "$BZR_TRANSPORT" >"$COMPARE_EXCHANGE_DIR/${name}.bzr.transport"
}

resource_pybz() {
    local name="$1" operation="$2" payload="$3" expected_transport="$4"
    local input output transport_filter

    if ! resource_name_is_safe "$name"; then
        test_fail "invalid resource capture name"
        return 1
    fi
    input="$COMPARE_EXCHANGE_DIR/${name}.pybz.input.json"
    output="$COMPARE_EXCHANGE_DIR/${name}.pybz.output.json"
    if ! jq -ecn --arg api_key "$BZR_COMPARE_API_KEY" --argjson payload "$payload" \
        '$payload | select(type == "object") | . + {api_key:$api_key}' >"$input"; then
        test_fail "python-bugzilla $name request is invalid"
        return 1
    fi
    chmod 600 "$input"
    run_pybz_adapter "$operation" "/work/compare/${input##*/}" \
        "/work/compare/${output##*/}"
    cp "$BZR_STDOUT" "$COMPARE_EXCHANGE_DIR/${name}.pybz.stdout"
    cp "$BZR_STDOUT_RAW" "$COMPARE_EXCHANGE_DIR/${name}.pybz.raw"
    cp "$BZR_STDERR" "$COMPARE_EXCHANGE_DIR/${name}.pybz.stderr"
    printf '%s\n' "$BZR_EXIT" >"$COMPARE_EXCHANGE_DIR/${name}.pybz.exit"
    if [[ $expected_transport == LOCAL ]]; then
        transport_filter='.transport == null'
    else
        transport_filter=".transport == \$expected"
    fi
    if [[ $BZR_EXIT -ne 0 || ! -r $output ]] ||
        ! jq -e --arg expected "$expected_transport" \
            "type == \"object\" and (keys | sort) == [\"result\",\"transport\"] and
             ($transport_filter)" "$output" >/dev/null; then
        test_fail "python-bugzilla $name failed to prove $expected_transport transport"
        return 1
    fi
    jq '.result' "$output" >"$COMPARE_EXCHANGE_DIR/${name}.pybz.result.json"
    jq -r '.transport // "LOCAL"' "$output" \
        >"$COMPARE_EXCHANGE_DIR/${name}.pybz.transport"
}

resource_positive_id() {
    local path="$1" expression="$2"

    jq -er "$expression | select(type == \"number\" and floor == . and . > 0)" "$path"
}

resource_require_positive_id() {
    local path="$1" expression="$2" label="$3"

    if ! resource_positive_id "$path" "$expression" >/dev/null; then
        test_fail "$label returned an invalid ID"
        return 1
    fi
}

resource_equal() {
    local name="$1" left="$2" right="$3"

    if ! diff -u "$left" "$right" >"$COMPARE_EXCHANGE_DIR/${name}.diff"; then
        test_fail "normalized $name differs"
        return 1
    fi
}

resource_gap_reset() {
    RESOURCE_GAP_ELIGIBLE=0
    rm -f "$RESOURCE_GAP_FILE"
}

resource_gap_allow() {
    RESOURCE_GAP_ELIGIBLE=1
    : >"$RESOURCE_GAP_FILE"
}

resource_expect_gap() {
    local issue="$1"

    if [[ $LAST_TEST_RESULT == PASS ]] ||
        [[ $RESOURCE_GAP_ELIGIBLE -eq 1 && -f $RESOURCE_GAP_FILE ]]; then
        expect_gap "$issue"
    fi
}

seed_comparison_attachment_flag_type() {
    local sql_file="$COMPARE_EXCHANGE_DIR/attachment-flag.sql"
    local result status=0

    printf '%s\n' \
        "INSERT INTO flagtypes (name, description, target_type, is_active," \
        "  is_requestable, is_requesteeble, is_multiplicable, sortkey)" \
        "SELECT 'bzr_compare_attachment_review'," \
        "  'bzr python-bugzilla comparison attachment flag', 'a', 1, 1, 1, 1, 30" \
        "WHERE NOT EXISTS (SELECT 1 FROM flagtypes" \
        "  WHERE name = 'bzr_compare_attachment_review' AND target_type = 'a');" \
        "INSERT INTO flaginclusions (type_id, product_id, component_id)" \
        "SELECT id, NULL, NULL FROM flagtypes" \
        "WHERE name = 'bzr_compare_attachment_review' AND target_type = 'a'" \
        "  AND NOT EXISTS (SELECT 1 FROM flaginclusions" \
        "    WHERE flaginclusions.type_id = flagtypes.id" \
        "      AND flaginclusions.product_id IS NULL" \
        "      AND flaginclusions.component_id IS NULL);" \
        "SELECT" \
        "  (SELECT COUNT(*) FROM flagtypes" \
        "    WHERE name = 'bzr_compare_attachment_review'" \
        "      AND target_type = 'a') AS flag_type_count," \
        "  (SELECT COUNT(*) FROM flaginclusions" \
        "    JOIN flagtypes ON flagtypes.id = flaginclusions.type_id" \
        "    WHERE flagtypes.name = 'bzr_compare_attachment_review'" \
        "      AND flagtypes.target_type = 'a'" \
        "      AND flaginclusions.product_id IS NULL" \
        "      AND flaginclusions.component_id IS NULL)" \
        "    AS unrestricted_inclusion_count;" >"$sql_file"
    chmod 600 "$sql_file"
    if ! result=$(run_bugzilla_sql_file "$sql_file"); then
        printf 'could not seed comparison attachment flag type\n' >&2
        status=1
    elif [[ ${result##*$'\n'} != $'1\t1' ]]; then
        printf 'comparison attachment flag type readback was not exactly one type and inclusion\n' >&2
        status=1
    fi
    rm -f "$sql_file"
    return "$status"
}

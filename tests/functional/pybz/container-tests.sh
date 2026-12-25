#!/bin/bash
# Focused fixtures for the python-bugzilla comparison sidecar.
# The sourced phase calls fixture functions dynamically; wrapper output is captured in a subshell.
# shellcheck disable=SC1090,SC2030,SC2031,SC2034,SC2329
set -euo pipefail

PYBZ_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=tests/functional/lib.sh
source "$PYBZ_DIR/../lib.sh"
# shellcheck source=tests/functional/compare-lib.sh
source "$PYBZ_DIR/../compare-lib.sh"
# Captured fixture verdicts must be identical on a terminal and in CI.
GREEN='' RED='' YELLOW='' CYAN='' RESET=''

assert_equals() {
    local expected="$1"
    local actual="$2"
    local label="$3"

    if [[ $actual != "$expected" ]]; then
        printf 'expected %s to be %s, got %s\n' "$label" "$expected" "$actual" >&2
        return 1
    fi
    return 0
}

file_mode() {
    local path="$1"
    local mode

    mode=$(stat -f '%Lp' "$path" 2>/dev/null || :)
    if [[ ! $mode =~ ^[0-7]{3,4}$ ]]; then
        mode=$(stat -c '%a' "$path")
    fi
    printf '%s\n' "$mode"
}

run_expected_gap_fixture() {
    local summary
    local result_output
    summary=$(mktemp)
    result_output=$(mktemp)
    trap 'rm -f "$summary" "$result_output"' RETURN
    export GITHUB_STEP_SUMMARY="$summary"
    TEST_ID_PREFIX=compare
    BZ_VERSION=bz50

    CURRENT_TEST_GROUP="20-pybz"
    {
        test_begin "expected-gap" "expected client gap"
        test_fail "known comparison difference"
        expect_gap 666
    } >"$result_output"
    assert_equals \
        '  TEST  [compare/20-pybz/expected-gap] expected client gap ... GAP (#666)' \
        "$(<"$result_output")" "expected-gap terminal output"
    assert_equals 0 "$PASS_COUNT" "pass count"
    assert_equals 0 "$FAIL_COUNT" "fail count"
    assert_equals 0 "$SKIP_COUNT" "skip count"
    assert_equals 1 "$GAP_COUNT" "gap count"
    if ! test_summary; then
        printf 'expected-gap-only summary failed\n' >&2
        return 1
    fi
    assert_equals $'## bzr/python-bugzilla comparison summary\n\n| Bugzilla | Passed | Failed | Skipped | Expected gaps |\n| --- | ---: | ---: | ---: | ---: |\n| bz50 | 0 | 0 | 0 | 1 |' \
        "$(<"$summary")" "comparison GitHub summary"

    if expect_gap 667; then
        printf 'expected gap was accepted twice\n' >&2
        return 1
    fi
    if expect_gap not-a-decimal-issue; then
        printf 'non-decimal issue was accepted\n' >&2
        return 1
    fi

    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    CURRENT_TEST_GROUP="20-pybz"
    {
        test_begin "stale-gap" "stale expected client gap"
        test_pass
        expect_gap 666
    } >"$result_output"
    assert_equals \
        '  TEST  [compare/20-pybz/stale-gap] stale expected client gap ... FAIL  (expected gap issue #666 appears resolved)' \
        "$(<"$result_output")" "stale-gap terminal output"
    assert_equals 0 "$PASS_COUNT" "stale pass count"
    assert_equals 1 "$FAIL_COUNT" "stale fail count"
    assert_equals 0 "$SKIP_COUNT" "stale skip count"
    assert_equals 0 "$GAP_COUNT" "stale gap count"
    if test_summary; then
        printf 'stale expected gap summary unexpectedly passed\n' >&2
        return 1
    fi
    return 0
}

run_summary_fixture() {
    local summary
    local ordinary_output
    summary=$(mktemp)
    trap 'rm -f "$summary"' RETURN
    export GITHUB_STEP_SUMMARY="$summary"

    PASS_COUNT=1
    FAIL_COUNT=0
    SKIP_COUNT=2
    GAP_COUNT=3
    TEST_ID_PREFIX=''
    BZ_VERSION=bz50
    ordinary_output=$(test_summary)
    assert_equals $'\n════════════════════════════════════════════════════════════\n  PASSED: 1  FAILED: 0  SKIPPED: 2\n  TOTAL:  3\n════════════════════════════════════════════════════════════' \
        "$ordinary_output" "ordinary terminal summary"
    assert_equals '' "$(<"$summary")" "ordinary GitHub summary"

    : >"$summary"
    TEST_ID_PREFIX=compare
    PASS_COUNT=1
    FAIL_COUNT=0
    SKIP_COUNT=2
    GAP_COUNT=3
    for BZ_VERSION in bz50 bz52 bz53; do
        test_summary >/dev/null
    done
    assert_equals $'## bzr/python-bugzilla comparison summary\n\n| Bugzilla | Passed | Failed | Skipped | Expected gaps |\n| --- | ---: | ---: | ---: | ---: |\n| bz50 | 1 | 0 | 2 | 3 |\n\n## bzr/python-bugzilla comparison summary\n\n| Bugzilla | Passed | Failed | Skipped | Expected gaps |\n| --- | ---: | ---: | ---: | ---: |\n| bz52 | 1 | 0 | 2 | 3 |\n\n## bzr/python-bugzilla comparison summary\n\n| Bugzilla | Passed | Failed | Skipped | Expected gaps |\n| --- | ---: | ---: | ---: | ---: |\n| bz53 | 1 | 0 | 2 | 3 |' \
        "$(<"$summary")" "multi-version comparison GitHub summary"
    return 0
}

run_product_normalization_fixture() (
    local fixture_output
    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    fixture_output=$(mktemp)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"; rm -f "$fixture_output"' EXIT

    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    TEST_ID_PREFIX=compare
    CURRENT_TEST_GROUP=00-products
    BZ_URL=http://127.0.0.1

    run_bzr() {
        printf '%s\n' \
            '[{"name":"Beta"},{"name":""},{"name":"Alpha"},{"name":"Alpha"}]' \
            >"$BZR_STDOUT"
        cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
        : >"$BZR_STDERR"
        BZR_EXIT=0
    }
    run_pybz() {
        printf '\nAlpha\nBeta\nBeta\n' >"$BZR_STDOUT"
        cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
        : >"$BZR_STDERR"
        BZR_EXIT=0
    }

    # shellcheck source=tests/functional/compare/00-products.sh
    source "$PYBZ_DIR/../compare/00-products.sh" >"$fixture_output"
    assert_equals 1 "$PASS_COUNT" "normalized product pass count"
    assert_equals 0 "$FAIL_COUNT" "normalized product fail count"
    assert_equals $'Alpha\nBeta' "$(<"$COMPARE_EXCHANGE_DIR/bzr-product-names")" \
        "normalized bzr product names"
    assert_equals $'Alpha\nBeta' "$(<"$COMPARE_EXCHANGE_DIR/pybz-product-names")" \
        "normalized python-bugzilla product names"
)

run_sidecar_wrapper_fixture() (
    local invoked
    invoked=$(mktemp)
    trap 'rm -f "$invoked"' EXIT
    BZ_VERSION=bz50 PYBZ_RUNTIME=fake_wrapper_runtime
    fake_wrapper_runtime() {
        printf '%s\n' "${*:3}" >"$invoked"
        printf '{"schema_version":"3.0.1","data":{"fixed":true}}\n'
        printf 'fixed stderr\n' >&2
        [[ $3 == bugzilla ]] && return 17
        return 19
    }

    run_pybz info
    assert_equals 'bugzilla info' "$(<"$invoked")" "fixed CLI command"
    assert_equals $'{\n  "fixed": true\n}' "$(<"$BZR_STDOUT")" "CLI projected stdout"
    assert_equals '{"schema_version":"3.0.1","data":{"fixed":true}}' \
        "$(<"$BZR_STDOUT_RAW")" "CLI raw stdout"
    assert_equals 'fixed stderr' "$(<"$BZR_STDERR")" "CLI stderr"
    assert_equals 17 "$BZR_EXIT" "CLI exit"

    run_pybz_adapter view /work/compare/in.json /work/compare/out.json
    assert_equals \
        'python /work/compare/python-bugzilla-adapter.py view /work/compare/in.json /work/compare/out.json' \
        "$(<"$invoked")" "fixed adapter command"
    assert_equals $'{\n  "fixed": true\n}' "$(<"$BZR_STDOUT")" "adapter projected stdout"
    assert_equals '{"schema_version":"3.0.1","data":{"fixed":true}}' \
        "$(<"$BZR_STDOUT_RAW")" "adapter raw stdout"
    assert_equals 'fixed stderr' "$(<"$BZR_STDERR")" "adapter stderr"
    assert_equals 19 "$BZR_EXIT" "adapter exit"
)

run_api_key_identity_request_fixture() (
    local request argv_log status
    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    argv_log=$(mktemp)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"; rm -f "$argv_log"' EXIT
    jq() {
        printf '%s\n' "$@" >>"$argv_log"
        if [[ ${FAIL_IDENTITY_JQ:-0} -eq 1 ]]; then
            return 23
        fi
        command jq "$@"
    }
    request=$(pybz_write_api_key_identity_request auth-placement \
        'http://identity-proxy.invalid:18080' 'identity-api-secret' \
        'identity-user@test.invalid')
    assert_equals "$COMPARE_EXCHANGE_DIR/auth-placement.pybz.input.json" "$request" \
        "API-key identity request path"
    assert_equals 600 \
        "$(file_mode "$request")" \
        "API-key identity request mode"
    assert_equals \
        '{"api_key":"identity-api-secret","url":"http://identity-proxy.invalid:18080","username":"identity-user@test.invalid"}' \
        "$(jq -cS . "$request")" "API-key identity request"
    if grep -Eq 'identity-api-secret|identity-proxy|identity-user' "$argv_log"; then
        printf 'API-key identity request value reached external argv\n' >&2
        return 1
    fi
    if compgen -G "$COMPARE_EXCHANGE_DIR/.api-key-identity.*.source" >/dev/null; then
        printf 'API-key identity request retained source files after success\n' >&2
        return 1
    fi
    FAIL_IDENTITY_JQ=1
    set +e
    pybz_write_api_key_identity_request auth-failure \
        'http://failure-proxy.invalid:18081' 'failure-api-secret' \
        'failure-user@test.invalid' >/dev/null
    status=$?
    set -e
    unset FAIL_IDENTITY_JQ
    assert_equals 23 "$status" "API-key identity jq failure status"
    if [[ -e $COMPARE_EXCHANGE_DIR/auth-failure.pybz.input.json ]] ||
        compgen -G "$COMPARE_EXCHANGE_DIR/.api-key-identity.*.source" >/dev/null; then
        printf 'API-key identity request retained private files after jq failure\n' >&2
        return 1
    fi
)
run_transport_observation_fixture() (
    if ! declare -F observe_bzr_transport >/dev/null; then
        printf 'observe_bzr_transport is not defined\n' >&2
        return 1
    fi
    printf 'DEBUG bzr::client::transport: API response\n' >"$BZR_STDERR"
    observe_bzr_transport
    assert_equals REST "$BZR_TRANSPORT" "single REST observation"

    printf '%s\n' \
        'DEBUG bzr::client::transport: API response' \
        'DEBUG bzr::client::transport: API response' >"$BZR_STDERR"
    observe_bzr_transport
    assert_equals REST "$BZR_TRANSPORT" "repeated REST observations"

    printf 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call\n' >"$BZR_STDERR"
    observe_bzr_transport
    assert_equals XMLRPC "$BZR_TRANSPORT" "single XML-RPC observation"

    printf 'INFO bzr::client: overriding header auth for XML-RPC calls\n' >"$BZR_STDERR"
    if observe_bzr_transport; then
        printf 'non-boundary transport decoy was accepted\n' >&2
        return 1
    fi
    printf '%s\n' 'DEBUG bzr::client::transport: API response' \
        'INFO bzr::client: overriding header auth for XML-RPC calls' >"$BZR_STDERR"
    observe_bzr_transport
    assert_equals REST "$BZR_TRANSPORT" "REST observation with XML-RPC decoy"

    for decoy in 'bzr::client::transport: API response' \
        'bzr::xmlrpc::protocol::client: XML-RPC call'; do
        printf 'DEBUG unrelated::target: %s\n' "$decoy" >"$BZR_STDERR"
        if observe_bzr_transport; then
            printf 'wrong-target transport decoy was accepted: %s\n' "$decoy" >&2
            return 1
        fi
    done

    for prefix in '' '2026-09-05T12:34:56.123456Z '; do
        for event in 'bzr::client::transport: API response' \
            'bzr::client::transport: strict API response' \
            'bzr::xmlrpc::protocol::client: XML-RPC call'; do
            printf '%sDEBUG %s status=200\n' "$prefix" "$event" >"$BZR_STDERR"
            observe_bzr_transport
            case "$event" in
            *XML-RPC*) assert_equals XMLRPC "$BZR_TRANSPORT" "outer XML-RPC record" ;;
            *) assert_equals REST "$BZR_TRANSPORT" "outer REST record" ;;
            esac
            for level in INFO DEBUG; do
                printf '%s%s unrelated::target: DEBUG %s\n' \
                    "$prefix" "$level" "$event" >"$BZR_STDERR"
                if observe_bzr_transport; then
                    printf 'nested transport record was accepted: %s\n' "$event" >&2
                    return 1
                fi
                assert_equals '' "$BZR_TRANSPORT" "rejected nested record clears observation"
            done
        done
    done

    : >"$BZR_STDERR"
    if observe_bzr_transport; then
        printf 'missing transport observation was accepted\n' >&2
        return 1
    fi

    printf '%s\n' \
        'DEBUG bzr::client::transport: API response' \
        'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >"$BZR_STDERR"
    if observe_bzr_transport; then
        printf 'mixed transport observations were accepted\n' >&2
        return 1
    fi
)

# Extract one column-0 shell function from a file, refusing anything that is not a
# single complete definition. Shared by the fixtures that exercise real functions
# rather than restating them.
extract_shell_function() {
    local name="$1" source_file="$2" destination="$3"

    awk -v fn="^${name}\\\\(\\\\) \\\\{$" '$0 ~ fn, /^\}$/' "$source_file" >"$destination"
    if [[ ! -s $destination ]] ||
        [[ $(head -1 "$destination") != "${name}() {" ]] ||
        [[ $(tail -1 "$destination") != '}' ]]; then
        printf '%s did not extract as one complete function\n' "$name" >&2
        return 1
    fi
}

# The row's discrimination rests on two guards that no row-level control can reach:
# lifecycle_require's double-count suppression, and lifecycle_ids_contain's refusal
# of an empty expectation. Both are exactly the kind of guard this issue exists to
# stop trusting untested, so they get direct coverage.
run_lifecycle_assert_helpers_fixture() (
    local phase="$PYBZ_DIR/../compare/01-bug-lifecycle.sh" extracted evidence status
    extracted=$(mktemp)
    evidence=$(mktemp)
    trap 'rm -f "$extracted" "$evidence"' EXIT

    extract_shell_function lifecycle_require "$phase" "$extracted" || return 1
    # shellcheck disable=SC1090 # the extracted function text is generated above.
    source "$extracted"
    extract_shell_function lifecycle_ids_contain "$phase" "$extracted" || return 1
    # shellcheck disable=SC1090 # the extracted function text is generated above.
    source "$extracted"

    FAIL_COUNT=0 TEST_RESULT_PENDING=0
    test_fail() {
        FAIL_COUNT=$((FAIL_COUNT + 1))
        TEST_RESULT_PENDING=1
        printf '%s\n' "$1" >>"$evidence"
    }

    # A helper that already recorded its own failure must not be counted twice.
    self_failing() {
        test_fail 'inner reason'
        return 1
    }
    set +e
    lifecycle_require 'outer reason' self_failing
    status=$?
    set -e
    assert_equals 1 "$status" "lifecycle_require propagates the helper's failure"
    assert_equals 1 "$FAIL_COUNT" "lifecycle_require does not double-count"
    assert_equals 'inner reason' "$(cat "$evidence")" "lifecycle_require keeps the inner reason"

    # A helper that fails silently must get the caller's reason.
    FAIL_COUNT=0 TEST_RESULT_PENDING=0
    : >"$evidence"
    set +e
    lifecycle_require 'outer reason' false
    status=$?
    set -e
    assert_equals 1 "$status" "lifecycle_require fails when its helper does"
    assert_equals 'outer reason' "$(cat "$evidence")" "lifecycle_require names the assertion"

    # An empty expectation would be vacuously satisfied, so it must be rejected.
    printf '[{"id":41}]\n' >"$extracted"
    FAIL_COUNT=0 TEST_RESULT_PENDING=0
    : >"$evidence"
    set +e
    lifecycle_ids_contain "$extracted" '[]'
    status=$?
    set -e
    assert_equals 1 "$status" "lifecycle_ids_contain rejects an empty expectation"
    assert_equals 'ID expectation was empty or malformed' "$(cat "$evidence")" \
        "lifecycle_ids_contain names the empty expectation"

    set +e
    lifecycle_ids_contain "$extracted" '[41]'
    status=$?
    lifecycle_ids_contain "$extracted" '[42]'
    local absent=$?
    set -e
    assert_equals 0 "$status" "lifecycle_ids_contain accepts a present ID"
    assert_equals 1 "$absent" "lifecycle_ids_contain rejects an absent ID"
)

run_saved_search_seed_fixture() (
    # Source the real function out of run-compare.sh rather than restating it: a
    # second hand-written copy is what let the arity change go untested before.
    local source_file="$PYBZ_DIR/../run-compare.sh" extracted status
    extracted=$(mktemp)
    trap 'rm -f "$extracted"' EXIT
    extract_shell_function seed_server_saved_search "$source_file" "$extracted" || return 1
    # shellcheck disable=SC1090 # the extracted function text is generated above.
    source "$extracted"

    SCRIPT_DIR=$(cd "$PYBZ_DIR/.." && pwd)
    container_runtime() { printf 'echo\n'; }
    bugzilla_container_name() { printf 'fixture-container\n'; }

    set +e
    seed_server_saved_search admin@test.bzr name >/dev/null 2>&1
    status=$?
    set -e
    assert_equals 2 "$status" "seed rejects a missing bug ID"

    set +e
    seed_server_saved_search admin@test.bzr name x >/dev/null 2>&1
    status=$?
    set -e
    assert_equals 2 "$status" "seed rejects a non-decimal bug ID"

    assert_equals 'bug_id=41&bug_id_type=anyexact' \
        "$(seed_server_saved_search admin@test.bzr fixture-name 41 | awk '{print $NF}')" \
        "seed builds a single-ID query"
)

run_lifecycle_phase_fixture() (
    local phase="$PYBZ_DIR/../compare/01-bug-lifecycle.sh"
    local fixture_output
    local control_failures=0
    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    fixture_output=$(mktemp)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"; rm -f "$fixture_output"' EXIT
    if [[ ! -r $phase ]]; then
        printf 'missing lifecycle phase IDs: compare/01-bug-lifecycle/{create,query,update,view,history}\n' >&2
        return 1
    fi
    umask 077
    PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
    TEST_ID_PREFIX=compare CURRENT_TEST_GROUP=01-bug-lifecycle BZ_VERSION=bz50
    BZ_URL=http://127.0.0.1 BZ_PORT=1 BZR_COMPARE_API_KEY=fixture-secret
    COMPARE_ADMIN_EMAIL=admin@test.bzr PYBZ_RUNTIME=fake_lifecycle_runtime
    LIFECYCLE_BZR_ARGS="$COMPARE_EXCHANGE_DIR/bzr.args"
    sleep() { :; }
    jq() {
        if [[ ${LIFECYCLE_DOWNSTREAM_ASSERTION_FAILED:-0} -eq 1 &&
            " $* " == *" --argjson expected "* &&
            " $* " == *" saved-search.bzr.stdout.json "* ]]; then
            return 2
        fi
        command jq "$@"
    }

    seed_server_saved_search() {
        [[ $1 == admin@test.bzr && -n $2 && ${#2} -le 64 && $# -eq 3 &&
            $3 =~ ^[1-9][0-9]*$ ]]
    }

    redhat_shape_start() {
        [[ $# -eq 1 && ${BZR_FUNC_REDHAT_MODE:-} == saved-search &&
            -n ${BZR_FUNC_SAVED_SEARCH_NAME:-} && -n ${BZR_FUNC_SAVED_SEARCH_IDS:-} ]] ||
            return 1
        REDHAT_SHAPE_PORT=59999
    }
    redhat_shape_stop() { REDHAT_SHAPE_PORT=""; }

    fixture_bug() {
        local id="$1" summary="$2"
        local initial_summary="$LIFECYCLE_BZR_SUMMARY" severity=normal priority=Normal url='' whiteboard=''
        [[ $id -eq 41 ]] || initial_summary="$LIFECYCLE_PYBZ_SUMMARY"
        if [[ ${LIFECYCLE_UPDATED:-0} -eq 1 ]]; then
            summary="$LIFECYCLE_UPDATED_SUMMARY" url="$LIFECYCLE_URL"
            whiteboard="$LIFECYCLE_WHITEBOARD" severity=major priority=High
        fi
        case "${LIFECYCLE_STATE_NOOP_FIELD:-}" in
        summary) summary="$initial_summary" ;;
        url) url='' ;;
        whiteboard) whiteboard='' ;;
        severity) severity=normal ;;
        priority) priority=Normal ;;
        esac
        jq -cn --argjson id "$id" --arg summary "$summary" --arg severity "$severity" \
            --arg priority "$priority" --arg url "$url" --arg whiteboard "$whiteboard" \
            '{id:$id,product:"TestProduct",component:"TestComponent",version:"unspecified",
              summary:$summary,op_sys:"Linux",platform:"PC",severity:$severity,priority:$priority,
              status:"NEW",resolution:"",url:$url,whiteboard:$whiteboard,
              cc:[],keywords:[]}'
    }
    reset_lifecycle_fixture() {
        PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
        SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0 LIFECYCLE_UPDATED=0
        LIFECYCLE_PYBZ_TAGGED=0 LIFECYCLE_GENERIC_CREATE_COUNT=0 LIFECYCLE_GENERIC_UPDATED=0
        LIFECYCLE_GENERIC_BZR_UPDATED=0
        : >"$LIFECYCLE_BZR_ARGS"
    }
    # `reason`, when given, is the assertion-specific test_fail text this control
    # must redden through. Checked before the success line is printed, so
    # "controlled red" is never emitted for a row that reddened somewhere else.
    run_lifecycle_failure_control() {
        local flag="$1" capability="$2" label="$3" value="${4:-1}" reason="${5:-}"

        reset_lifecycle_fixture
        printf -v "$flag" %s "$value"
        : >"$fixture_output"
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset "$flag"
        if [[ $FAIL_COUNT -eq 0 ]] ||
            ! grep -Fq "[compare/01-bug-lifecycle/${capability}] ${label} ... FAIL" \
                "$fixture_output"; then
            printf '%s control %s unexpectedly passed\n' "$capability" "$flag" >&2
            return 1
        fi
        if [[ -n $reason ]] && ! grep -Fq "$reason" "$fixture_output"; then
            printf '%s did not redden through its own assertion (%s)\n' \
                "$flag" "$reason" >&2
            return 1
        fi
        printf 'controlled red: %s %s=%s\n' "$capability" "$flag" "$value"
    }
    run_partial_stale_gap_control() {
        local flag="$1" issue="$2" capability="$3" label="$4"

        reset_lifecycle_fixture
        LIFECYCLE_STALE_GAPS=1
        printf -v "$flag" 1
        : >"$fixture_output"
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset "$flag" LIFECYCLE_STALE_GAPS
        if ! grep -Fq \
            "[compare/01-bug-lifecycle/${capability}] ${label} ... GAP (#${issue})" \
            "$fixture_output"; then
            printf '%s partial control %s did not remain a gap\n' "$capability" "$flag" >&2
            return 1
        fi
        printf 'controlled red: %s %s=1\n' "$capability" "$flag"
    }
    run_gap_ineligible_control() {
        local flag="$1" capability="$2" label="$3"

        reset_lifecycle_fixture
        LIFECYCLE_STALE_GAPS=1
        printf -v "$flag" 1
        : >"$fixture_output"
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset "$flag" LIFECYCLE_STALE_GAPS
        if [[ $FAIL_COUNT -eq 0 || $GAP_COUNT -ne 0 ]] ||
            ! grep -Fq \
                "[compare/01-bug-lifecycle/${capability}] ${label} ... FAIL" \
                "$fixture_output"; then
            printf '%s ineligible control %s became a gap\n' "$capability" "$flag" >&2
            cat "$fixture_output" >&2
            return 1
        fi
        printf 'controlled ineligible: %s %s=1\n' "$capability" "$flag"
    }
    run_repeated_transport_control() {
        reset_lifecycle_fixture
        LIFECYCLE_REPEATED_REST_EVENTS=1
        : >"$fixture_output"
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset LIFECYCLE_REPEATED_REST_EVENTS
        if [[ $FAIL_COUNT -ne 0 || $PASS_COUNT -ne 9 || $GAP_COUNT -ne 1 ]]; then
            printf 'repeated REST observations did not preserve lifecycle outcomes\n' >&2
            cat "$fixture_output" >&2
            return 1
        fi
    }
    run_observed_rest_transport_control() {
        reset_lifecycle_fixture
        LIFECYCLE_BUG_TAGS_OBSERVED_REST=1
        : >"$fixture_output"
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset LIFECYCLE_BUG_TAGS_OBSERVED_REST
        if [[ $FAIL_COUNT -eq 0 || $GAP_COUNT -ne 1 ]] ||
            ! grep -Fq \
                '[compare/01-bug-lifecycle/bug-tags] personal bug tags ... FAIL' \
                "$fixture_output"; then
            printf 'observed REST bug-tag operations did not fail\n' >&2
            cat "$fixture_output" >&2
            return 1
        fi
    }
    run_noop_stale_gap_control() {
        reset_lifecycle_fixture
        LIFECYCLE_NOOP_STALE_GAPS=1
        : >"$fixture_output"
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset LIFECYCLE_NOOP_STALE_GAPS
        # Both mutations are implemented, so a no-op must surface as a
        # genuine failure rather than an expected gap.
        if [[ $FAIL_COUNT -ne 2 || $GAP_COUNT -ne 1 ]] ||
            ! grep -Fq \
                '[compare/01-bug-lifecycle/update-options] comment tags and minor update ... FAIL' \
                "$fixture_output" ||
            ! grep -Fq '[compare/01-bug-lifecycle/bug-tags] personal bug tags ... FAIL' \
                "$fixture_output"; then
            printf 'no-op stale mutation controls did not behave as expected\n' >&2
            cat "$fixture_output" >&2
            return 1
        fi
    }
    fixture_finish_bzr() {
        local exit_code="$1"
        local transport=REST

        cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
        : >"$BZR_STDERR"
        BZR_EXIT="$exit_code"
        [[ $exit_code -eq 0 ]] || return 0
        if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == update-options-bzr-request ]]; then
            # Record-shaped message text must not make a local-only operation look dispatched.
            printf '%s\n' 'INFO unrelated::target: DEBUG bzr::client::transport: API response' \
                >"$BZR_STDERR"
            printf '%s %s\n' '2026-09-05T12:34:56.123456Z DEBUG unrelated::target:' \
                'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >>"$BZR_STDERR"
            if [[ ${LIFECYCLE_NO_DISPATCH_EVENT:-0} -eq 1 ]]; then
                printf 'DEBUG bzr::client::transport: API response\n' >>"$BZR_STDERR"
            fi
            if [[ ${LIFECYCLE_NO_DISPATCH_XMLRPC_EVENT:-0} -eq 1 ]]; then
                printf '%s %s\n' '2026-09-05T12:34:56.123456Z' \
                    'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >>"$BZR_STDERR"
            fi
            return 0
        fi
        if [[ ${LIFECYCLE_MISSING_BZR_EVENTS:-0} -eq 1 &&
            ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search ]]; then
            return 0
        fi
        if [[ ${LIFECYCLE_MIXED_BZR_EVENTS:-0} -eq 1 &&
            ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search ]]; then
            printf '%s\n' 'DEBUG bzr::client::transport: API response' \
                'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >"$BZR_STDERR"
            return 0
        fi
        [[ $args == *" --api xmlrpc "* ]] && transport=XMLRPC
        if [[ ${LIFECYCLE_BUG_TAGS_OBSERVED_REST:-0} -eq 1 &&
            ${LIFECYCLE_BZR_CALL_NAME:-} == bug-tags-* ]]; then
            transport=REST
        fi
        if [[ $transport == REST ]]; then
            printf 'DEBUG bzr::client::transport: API response\n' >"$BZR_STDERR"
            if [[ ${LIFECYCLE_REPEATED_REST_EVENTS:-0} -eq 1 ]]; then
                printf 'DEBUG bzr::client::transport: API response\n' >>"$BZR_STDERR"
            fi
        else
            printf 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call\n' >"$BZR_STDERR"
        fi
    }
    run_bzr() {
        local args=" $* " id=41 summary="$LIFECYCLE_BZR_SUMMARY" value diagnostic
        printf '%s\n' "$*" >>"$LIFECYCLE_BZR_ARGS"
        : >"$BZR_STDOUT"
        [[ $args == *" 42 "* ]] && id=42 && summary="$LIFECYCLE_PYBZ_SUMMARY"
        if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == view-bzr &&
            ${LIFECYCLE_WRONG_ID_TARGET:-} == bzr-view ]]; then id=99; fi
        if [[ ${LIFECYCLE_UPDATED:-0} -eq 1 ]]; then summary="$LIFECYCLE_UPDATED_SUMMARY"; fi
        if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search &&
            ( ${LIFECYCLE_WRONG_PARSER_DIAGNOSTIC:-0} -eq 1 ||
                ${LIFECYCLE_EXPECTED_DIAGNOSTIC_EXIT_ONE:-0} -eq 1 ) ]]; then
            diagnostic='{"error":{"type":"unsupported_server_capability","exit_code":15}}'
            [[ ${LIFECYCLE_WRONG_PARSER_DIAGNOSTIC:-0} -eq 0 ]] ||
                diagnostic='{"error":{"type":"input","exit_code":7}}'
            cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
            printf '%s\n' "$diagnostic" >"$BZR_STDERR"
            BZR_EXIT=15
            [[ ${LIFECYCLE_EXPECTED_DIAGNOSTIC_EXIT_ONE:-0} -eq 0 ]] || BZR_EXIT=1
            return 0
        fi
        if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search &&
            ${LIFECYCLE_CONNECTION_FAILURE:-0} -eq 1 ]]; then
            cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
            : >"$BZR_STDERR"
            BZR_EXIT=4
            return 0
        fi
        if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search &&
            ${LIFECYCLE_SERVER_COMMAND_ERROR:-0} -eq 1 ]]; then
            cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
            printf 'server rejected fixture operation\n' >"$BZR_STDERR"
            BZR_EXIT=5
            return 0
        fi
        if [[ ${LIFECYCLE_ELIGIBILITY_RESET_CONTROL:-0} -eq 1 &&
            ${LIFECYCLE_BZR_CALL_NAME:-} == bug-tags-add ]]; then
            cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
            : >"$BZR_STDERR"
            BZR_EXIT=4
            return 0
        fi
        if [[ ${LIFECYCLE_NOOP_STALE_GAPS:-0} -eq 1 &&
            ( $args == *" --comment-tag "* || $args == *" bug tag "* ) ]]; then
            printf '{}\n' >"$BZR_STDOUT"
            fixture_finish_bzr 0
            return 0
        fi
        if [[ ${LIFECYCLE_NOOP_STALE_GAPS:-0} -eq 1 && $args == *" bug list "* &&
            $args == *" --tag "* ]]; then
            if [[ $args == *" --tag $LIFECYCLE_BUG_TAG "* ]]; then
                printf '[{"id":42}]\n' >"$BZR_STDOUT"
            else
                printf '[]\n' >"$BZR_STDOUT"
            fi
            fixture_finish_bzr 0
            return 0
        fi
        if [[ ${LIFECYCLE_STALE_GAPS:-0} -eq 1 && $args == *" bug list "* &&
            $args == *" --tag "* ]]; then
            printf '[{"id":42}]\n' >"$BZR_STDOUT"
            fixture_finish_bzr 0
            return 0
        fi
        # --comment-tag / --minor-update are real flags (issue #672 shipped),
        # so they always dispatch successfully -- neither the "old bzr"
        # diagnostic branch below nor a stale-gap toggle applies to them.
        # This only populates $BZR_STDOUT; the unconditional injection-check
        # block below still applies (a control simulating a malformed
        # dry-run response must still be able to corrupt this output).
        if [[ $args == *" --comment-tag "* ]]; then
            if [[ $args == *" --dry-run "* ]]; then
                printf '{"changes":{"minor_update":true}}\n' >"$BZR_STDOUT"
            else
                printf '{}\n' >"$BZR_STDOUT"
            fi
        fi
        # The proxied control and filtered calls (ADR-0061).
        # LIFECYCLE_SAVED_SEARCH_UNFILTERED models a proxy or client that stopped
        # applying the filter; LIFECYCLE_SAVED_SEARCH_CONTROL_NARROW models a control
        # that no longer exceeds the seeded subset, making the comparison vacuous.
        if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search-control ]]; then
            if [[ ${LIFECYCLE_SAVED_SEARCH_CONTROL_NARROW:-0} -eq 1 ]]; then
                printf '[{"id":41}]\n' >"$BZR_STDOUT"
            else
                printf '[{"id":41},{"id":42}]\n' >"$BZR_STDOUT"
            fi
            fixture_finish_bzr 0
            return 0
        fi
        if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search-filtered ]]; then
            if [[ ${LIFECYCLE_SAVED_SEARCH_UNFILTERED:-0} -eq 1 ]]; then
                printf '[{"id":41},{"id":42}]\n' >"$BZR_STDOUT"
            else
                printf '[{"id":41}]\n' >"$BZR_STDOUT"
            fi
            fixture_finish_bzr 0
            return 0
        fi
        # --saved-search is a real flag too (issue #670 shipped), so it does not
        # take the "old bzr" diagnostic branch either. bzr refuses it before
        # dispatch because no supported image advertises the Red Hat extension
        # (ADR-0052), which is a capability error, not a parse error.
        if [[ ! -s $BZR_STDOUT && ${LIFECYCLE_STALE_GAPS:-0} -ne 1 &&
            $args == *" --saved-search "* ]]; then
            cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
            printf '%s\n' \
                '{"error":{"type":"unsupported_server_capability","exit_code":15}}' \
                >"$BZR_STDERR"
            BZR_EXIT=15
            return 0
        fi
        # --field is a real flag (issue #671 shipped) on the same terms, so it
        # always dispatches and its read-back is no longer stale-gap-only.
        if [[ $args == *" --field whiteboard="* ]]; then
            if [[ $args == *" bug create "* ]]; then
                printf '{"id":46}\n' >"$BZR_STDOUT"
            else
                LIFECYCLE_GENERIC_BZR_UPDATED=1
                printf '{}\n' >"$BZR_STDOUT"
            fi
        elif [[ $args == *" bug view 46 "* ]]; then
            value="$LIFECYCLE_FIELD_INITIAL"
            [[ ${LIFECYCLE_GENERIC_CREATE_NOOP:-0} -eq 0 ]] || value=''
            [[ ${LIFECYCLE_GENERIC_BZR_UPDATED:-0} -eq 0 ]] || value="$LIFECYCLE_FIELD_UPDATED"
            jq -cn --arg value "$value" '{id:46,whiteboard:$value}' >"$BZR_STDOUT"
        fi
        if [[ ! -s $BZR_STDOUT && $args == *" bug tag "* ]]; then
            printf '{}\n' >"$BZR_STDOUT"
        elif [[ ! -s $BZR_STDOUT && $args == *" bug list "* && $args == *" --tag "* ]]; then
            printf '[{"id":42}]\n' >"$BZR_STDOUT"
        fi
        if [[ ! -s $BZR_STDOUT &&
            $args == *" bug list "*" --status-whiteboard-type equals "* ]]; then
            printf '[{"id":44}]\n' >"$BZR_STDOUT"
        fi
        if [[ ! -s $BZR_STDOUT && ${LIFECYCLE_STALE_GAPS:-0} -eq 1 ]]; then
            case "$args" in
            *" --saved-search "*) printf '[{"id":41}]\n' >"$BZR_STDOUT" ;;
            *" bug list "*" --status-whiteboard-type equals "*) printf '[{"id":44}]\n' >"$BZR_STDOUT" ;;
            *" bug tag "*) printf '{}\n' >"$BZR_STDOUT" ;;
            *" bug list "*" --tag "*) printf '[{"id":42}]\n' >"$BZR_STDOUT" ;;
            *) : ;;
            esac
        fi
        if [[ -s $BZR_STDOUT ]]; then
            if [[ ${LIFECYCLE_MALFORMED_BZR_RESULT:-0} -eq 1 &&
                ${LIFECYCLE_BZR_CALL_NAME:-} == saved-search ]]; then
                printf '{invalid\n' >"$BZR_STDOUT"
            fi
            if [[ ${LIFECYCLE_INVALID_NO_DISPATCH_RESULT:-0} -eq 1 &&
                ${LIFECYCLE_BZR_CALL_NAME:-} == update-options-bzr-request ]]; then
                printf '{invalid\n' >"$BZR_STDOUT"
            fi
            if [[ ${LIFECYCLE_INVALID_NO_DISPATCH_SHAPE:-0} -eq 1 &&
                ${LIFECYCLE_BZR_CALL_NAME:-} == update-options-bzr-request ]]; then
                printf 'true\n' >"$BZR_STDOUT"
            fi
            fixture_finish_bzr 0
            return 0
        fi
        case "$args" in
        *" bug create "*) printf '{"id":41}\n' >"$BZR_STDOUT" ;;
        *" bug list "*)
            if [[ $args == *" --summary "* && ${LIFECYCLE_QUERY_EMPTY:-0} -eq 1 ]]; then
                printf '[]\n' >"$BZR_STDOUT"
            elif [[ $args == *" --summary "* && ${LIFECYCLE_QUERY_COLLISION:-0} -eq 1 ]]; then
                fixture_bug 41 "$LIFECYCLE_BZR_SUMMARY" | jq -s '. + [.[0] + {id:40}]' \
                    >"$BZR_STDOUT"
            else
                fixture_bug 41 "$LIFECYCLE_BZR_SUMMARY" | jq -s . >"$BZR_STDOUT"
            fi
            ;;
        *" bug update "*) LIFECYCLE_UPDATED=1; printf '{}\n' >"$BZR_STDOUT" ;;
        *" bug view "*) fixture_bug "$id" "$summary" >"$BZR_STDOUT" ;;
        *" comment list "*)
            # --comment-tag is a real flag (#672): the tagged round-trip is
            # unconditional, keyed on the named call rather than on a
            # stale-gap toggle. LIFECYCLE_NOOP_STALE_GAPS models a
            # regression where the update accepted the flag but had no real
            # effect, so it must fall through to the untagged default.
            if [[ ${LIFECYCLE_BZR_CALL_NAME:-} == update-options-bzr-comment &&
                ${LIFECYCLE_NOOP_STALE_GAPS:-0} -ne 1 ]]; then
                jq -cn --arg text "${LIFECYCLE_BZR_COMMENT:-$LIFECYCLE_COMMENT}" \
                    --arg tag "${LIFECYCLE_BZR_COMMENT_TAG:-$LIFECYCLE_COMMENT_TAG}" \
                    '[{text:$text,tags:[$tag]}]' >"$BZR_STDOUT"
            elif [[ ${LIFECYCLE_PYBZ_TAGGED:-0} -eq 1 && $args == *" 42 "* ]]; then
                jq -cn --arg text "$LIFECYCLE_COMMENT" --arg tag "$LIFECYCLE_COMMENT_TAG" \
                    '[{text:$text,tags:[$tag]}]' >"$BZR_STDOUT"
            else printf '[{"count":0,"text":"lifecycle description"}]\n' >"$BZR_STDOUT"; fi
            ;;
        *" bug history "*) jq -cn --arg old "$LIFECYCLE_BZR_SUMMARY" \
            --arg new "$LIFECYCLE_UPDATED_SUMMARY" --arg near "$LIFECYCLE_STEM [bzr] extra" \
            --arg omit "${LIFECYCLE_HISTORY_OMIT_FIELD:-}" \
            '[{field:"summary",old_value:$old,new_value:$new},
              {field:"summary",old_value:$near,new_value:"preserved"},
              {field:"url",old_value:"",new_value:"https://example.test/updated"},
              {field:"whiteboard",old_value:"",new_value:"updated"},
              {field:"severity",old_value:"normal",new_value:"major"},
              {field:"priority",old_value:"Normal",new_value:"High"}] |
              map(select(.field != $omit))' >"$BZR_STDOUT" ;;
        *)
            if [[ ${LIFECYCLE_STALE_GAPS:-0} -ne 1 ]]; then
                : >"$BZR_STDOUT"
                fixture_finish_bzr 2
                return 0
            fi
            return 2
            ;;
        esac
        fixture_finish_bzr 0
    }
    fake_lifecycle_runtime() {
        local operation="$5" output="$COMPARE_EXCHANGE_DIR/${7##*/}" result transport=XMLRPC
        local input="$COMPARE_EXCHANGE_DIR/${6##*/}" request value
        request=$(<"$input")
        case "$operation" in
        create) result='{"id":42}' ;;
        query)
            result=$(fixture_bug 42 "$LIFECYCLE_PYBZ_SUMMARY" | jq -s .)
            if [[ ${LIFECYCLE_QUERY_EMPTY:-0} -eq 1 && $request == *short_desc* ]]; then
                result='[]'
            elif [[ ${LIFECYCLE_QUERY_EXTRA:-0} -eq 1 && $request == *short_desc* ]]; then
                result=$(jq '. + [.[0] + {id:52}]' <<<"$result")
            elif [[ ${LIFECYCLE_QUERY_COLLISION:-0} -eq 1 && $request == *short_desc* ]]; then
                result=$(jq '. + [.[0] + {id:40}]' <<<"$result")
            fi
            ;;
        update) LIFECYCLE_UPDATED=1; result='{}' ;;
        view)
            result=$(fixture_bug 42 "$LIFECYCLE_UPDATED_SUMMARY")
            if [[ ${input##*/} == view.pybz.input.json &&
                ${LIFECYCLE_WRONG_ID_TARGET:-} == pybz-view ]]; then
                result=$(jq '.id=99' <<<"$result")
            fi
            [[ ${PYBZ_LIFECYCLE_MISMATCH:-0} -eq 0 ]] || result=$(jq '.priority="Wrong"' <<<"$result")
            ;;
        history)
            result=$(jq -cn --arg old "$LIFECYCLE_PYBZ_SUMMARY" \
                --arg new "$LIFECYCLE_UPDATED_SUMMARY" --arg near "$LIFECYCLE_STEM [bzr] extra" \
                '{bugs:[{id:42,history:[{changes:[{field_name:"summary",removed:$old,added:$new},
                  {field_name:"summary",removed:$near,added:"preserved"},
                  {field_name:"url",removed:"",added:"https://example.test/updated"},
                  {field_name:"whiteboard",removed:"",added:"updated"},
                  {field_name:"severity",removed:"normal",added:"major"},
                  {field_name:"priority",removed:"Normal",added:"High"}]}]}]}')
            if [[ ${LIFECYCLE_HISTORY_REVERSED:-0} -eq 1 ]]; then
                result=$(jq '.bugs[0].history[0].changes |= reverse' <<<"$result")
            fi
            if [[ -n ${LIFECYCLE_HISTORY_OMIT_FIELD:-} ]]; then
                result=$(jq --arg field "$LIFECYCLE_HISTORY_OMIT_FIELD" \
                    '.bugs[0].history[0].changes |= map(select(.field_name != $field))' <<<"$result")
            fi
            if [[ ${LIFECYCLE_WRONG_ID_TARGET:-} == history ]]; then
                result=$(jq '.bugs[0].id=99' <<<"$result")
            elif [[ ${LIFECYCLE_HISTORY_EXTRA:-0} -eq 1 ]]; then
                result=$(jq '.bugs += [(.bugs[0] | .id=52)]' <<<"$result")
            fi
            ;;
        saved_search)
            # An ignoring server returns the unfiltered set, which includes the
            # pybz bug the seeded query excludes.
            result='[{"id":41},{"id":42}]'
            [[ ${LIFECYCLE_SAVED_SEARCH_PYBZ_FILTERED:-0} -eq 0 ]] || result='[{"id":41}]'
            ;;
        generic_fields)
            if [[ $(jq -r '.action' <<<"$request") == create ]]; then
                LIFECYCLE_GENERIC_CREATE_COUNT=${LIFECYCLE_GENERIC_CREATE_COUNT:-0}
                LIFECYCLE_GENERIC_CREATE_COUNT=$((LIFECYCLE_GENERIC_CREATE_COUNT + 1))
                result=$(jq -cn --argjson id "$((42 + LIFECYCLE_GENERIC_CREATE_COUNT))" '{id:$id}')
            else LIFECYCLE_GENERIC_UPDATED=1; result='{}'; fi
            ;;
        match_type) result='[{"id":44}]' ;;
        update_options) LIFECYCLE_PYBZ_TAGGED=1; result='{}'; transport=REST ;;
        bug_tags) result='{"bugs":[{"id":42}],"update":{}}'; transport=XMLRPC ;;
        *) return 2 ;;
        esac
        if [[ $operation == view && $(jq -r '.bug_id // 0' <<<"$request") == 43 ]]; then
            value="$LIFECYCLE_FIELD_INITIAL"
            [[ ${LIFECYCLE_GENERIC_UPDATED:-0} -eq 0 ]] || value="$LIFECYCLE_FIELD_UPDATED"
            result=$(jq -cn --arg value "$value" \
                '{id:43,whiteboard:$value}')
        fi
        if [[ $operation == query && $request == *status_whiteboard* ]]; then
            result='[{"id":44},{"id":45}]'
        fi
        if [[ $operation == create && ${LIFECYCLE_UNKNOWN_PYBZ_TRANSPORT:-0} -eq 1 ]]; then
            transport=RESTFUL
        fi
        jq -cn --arg transport "$transport" --argjson result "$result" \
            '{transport:$transport,result:$result}' >"$output"
        return 0
    }

    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    if [[ $FAIL_COUNT -ne 0 ]]; then cat "$fixture_output" >&2; fi
    # update-options (#672) and arbitrary-fields (#671) now pass cleanly in the
    # default scenario too:
    # both flags are real, so it moves from the gap count to the pass count.
    assert_equals 9 "$PASS_COUNT" "lifecycle pass count"
    assert_equals 0 "$FAIL_COUNT" "lifecycle fail count"
    assert_equals 1 "$GAP_COUNT" "lifecycle gap count"
    for slug in create query update view history saved-search arbitrary-fields update-options \
        query-match-types bug-tags; do
        grep -Fq "compare/01-bug-lifecycle/$slug" "$fixture_output"
    done
    assert_equals \
        '[{"field":"summary","old_value":"'"$LIFECYCLE_STEM"'","new_value":"'"$LIFECYCLE_UPDATED_SUMMARY"'"},{"field":"summary","old_value":"'"$LIFECYCLE_STEM"' [bzr] extra","new_value":"preserved"},{"field":"url","old_value":"","new_value":"https://example.test/updated"},{"field":"whiteboard","old_value":"","new_value":"updated"},{"field":"severity","old_value":"normal","new_value":"major"},{"field":"priority","old_value":"Normal","new_value":"High"}]' \
        "$(jq -c . "$COMPARE_EXCHANGE_DIR/history.bzr.normalized.json")" \
        "exact-only ordered history normalization"
    if ! grep -Fq -- '--severity major' "$LIFECYCLE_BZR_ARGS" ||
        ! grep -Fq -- '--priority High' "$LIFECYCLE_BZR_ARGS" ||
        ! jq -e '.params.severity == "major"' \
            "$COMPARE_EXCHANGE_DIR/update-severity.pybz.input.json" >/dev/null ||
        ! jq -e '.params.priority == "High"' \
            "$COMPARE_EXCHANGE_DIR/update-priority.pybz.input.json" >/dev/null ||
        ! jq -se 'all(.[]; .severity == "major" and .priority == "High")' \
            "$COMPARE_EXCHANGE_DIR/update.bzr.normalized.json" \
            "$COMPARE_EXCHANGE_DIR/update.pybz.normalized.json" >/dev/null ||
        ! jq -se 'all(.[]; [.[] | select(.field == "severity" or .field == "priority")] ==
            [{field:"severity",old_value:"normal",new_value:"major"},
             {field:"priority",old_value:"Normal",new_value:"High"}])' \
            "$COMPARE_EXCHANGE_DIR/history.bzr.normalized.json" \
            "$COMPARE_EXCHANGE_DIR/history.pybz.normalized.json" >/dev/null; then
        printf 'update did not persist and preserve ordered severity/priority transitions\n' >&2
        control_failures=$((control_failures + 1))
    fi
    _run_token=${LIFECYCLE_RUN_TOKEN:-}
    if [[ ! $_run_token =~ ^[0-9a-f]+-[0-9a-f]+-[0-9a-f]+$ || ${#_run_token} -gt 18 ||
        $LIFECYCLE_STEM != "bzr-pybz-lifecycle-${BZ_VERSION}-${_run_token}" ||
        $LIFECYCLE_SAVED_SEARCH != "lifecycle-${BZ_VERSION}-${_run_token}" ||
        $LIFECYCLE_COMMENT != "tagged-comment-${_run_token}" ||
        $LIFECYCLE_BUG_TAG != "bug-tag-${_run_token}" || ${#LIFECYCLE_COMMENT_TAG} -gt 24 ||
        ${#LIFECYCLE_BZR_COMMENT_TAG} -gt 24 ]]; then
        printf 'lifecycle values did not reuse one bounded high-entropy run token\n' >&2
        control_failures=$((control_failures + 1))
    fi

    if ! run_lifecycle_failure_control LIFECYCLE_QUERY_EMPTY query 'bug query'; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_lifecycle_failure_control LIFECYCLE_QUERY_EXTRA query 'bug query'; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_lifecycle_failure_control LIFECYCLE_QUERY_COLLISION query 'bug query'; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_lifecycle_failure_control LIFECYCLE_HISTORY_REVERSED history 'bug history'; then
        control_failures=$((control_failures + 1))
    fi
    for field in summary url whiteboard severity priority; do
        if ! run_lifecycle_failure_control LIFECYCLE_STATE_NOOP_FIELD update 'bug update' "$field"; then
            control_failures=$((control_failures + 1))
        fi
        if ! run_lifecycle_failure_control LIFECYCLE_HISTORY_OMIT_FIELD history 'bug history' "$field"; then
            control_failures=$((control_failures + 1))
        fi
    done
    for target in bzr-view pybz-view; do
        if ! run_lifecycle_failure_control LIFECYCLE_WRONG_ID_TARGET view 'bug view' "$target"; then
            control_failures=$((control_failures + 1))
        fi
    done
    if ! run_lifecycle_failure_control LIFECYCLE_WRONG_ID_TARGET history 'bug history' history; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_lifecycle_failure_control LIFECYCLE_HISTORY_EXTRA history 'bug history'; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_lifecycle_failure_control LIFECYCLE_UNKNOWN_PYBZ_TRANSPORT create \
        'bug create and first description'; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_lifecycle_failure_control LIFECYCLE_GENERIC_CREATE_NOOP arbitrary-fields \
        'generic arbitrary fields'; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_noop_stale_gap_control; then
        control_failures=$((control_failures + 1))
    fi
    # Each control must redden through its OWN assertion. run_lifecycle_failure_control
    # only proves the row went FAIL, and all three would match that on the generic
    # reason, so pair each with the distinct reason the phase gives its assertion.
    # Descriptor 3: the loop body sources the phase, which would otherwise inherit
    # this heredoc on stdin and could silently eat control lines.
    while IFS='|' read -r control reason <&3; do
        if ! run_lifecycle_failure_control "$control" saved-search 'server saved search' \
            1 "$reason"; then
            control_failures=$((control_failures + 1))
        fi
    done 3<<'CONTROLS'
LIFECYCLE_SAVED_SEARCH_CONTROL_NARROW|saved-search control did not exceed the seeded subset
LIFECYCLE_SAVED_SEARCH_UNFILTERED|saved-search filtered result was not the seeded subset
LIFECYCLE_SAVED_SEARCH_PYBZ_FILTERED|python-bugzilla saved-search result was filtered
CONTROLS
    for control in \
        LIFECYCLE_MISSING_BZR_EVENTS \
        LIFECYCLE_MIXED_BZR_EVENTS \
        LIFECYCLE_CONNECTION_FAILURE \
        LIFECYCLE_SERVER_COMMAND_ERROR \
        LIFECYCLE_WRONG_PARSER_DIAGNOSTIC \
        LIFECYCLE_EXPECTED_DIAGNOSTIC_EXIT_ONE \
        LIFECYCLE_MALFORMED_BZR_RESULT \
        LIFECYCLE_DOWNSTREAM_ASSERTION_FAILED; do
        if ! run_gap_ineligible_control "$control" saved-search 'server saved search'; then
            control_failures=$((control_failures + 1))
        fi
    done
    for control in LIFECYCLE_NO_DISPATCH_EVENT LIFECYCLE_NO_DISPATCH_XMLRPC_EVENT \
        LIFECYCLE_INVALID_NO_DISPATCH_RESULT \
        LIFECYCLE_INVALID_NO_DISPATCH_SHAPE; do
        if ! run_gap_ineligible_control "$control" update-options \
            'comment tags and minor update'; then
            control_failures=$((control_failures + 1))
        fi
    done
    if ! run_repeated_transport_control; then
        control_failures=$((control_failures + 1))
    fi
    if ! run_observed_rest_transport_control; then
        control_failures=$((control_failures + 1))
    fi

    PYBZ_LIFECYCLE_MISMATCH=1
    PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
    SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0 LIFECYCLE_UPDATED=0
    source "$phase" >>"$fixture_output"
    _render_test_result >>"$fixture_output"
    if test_summary >>"$fixture_output"; then
        printf 'lifecycle mismatch unexpectedly passed\n' >&2
        return 1
    fi
    if ! grep -Fq 'compare/01-bug-lifecycle/view' "$fixture_output"; then
        printf 'lifecycle mismatch did not name the view capability\n' >&2
        return 1
    fi
    unset PYBZ_LIFECYCLE_MISMATCH

    LIFECYCLE_STALE_GAPS=1
    LIFECYCLE_PYBZ_TAGGED=0 LIFECYCLE_GENERIC_CREATE_COUNT=0 LIFECYCLE_GENERIC_UPDATED=0
    LIFECYCLE_GENERIC_BZR_UPDATED=0
    PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
    SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0 LIFECYCLE_UPDATED=0
    : >"$LIFECYCLE_BZR_ARGS"
    source "$phase" >>"$fixture_output"
    _render_test_result >>"$fixture_output"
    if test_summary >>"$fixture_output"; then
        printf 'stale gap controls unexpectedly passed\n' >&2
        return 1
    fi
    # #671 and #672 are not in this list: their flags are real now, with no
    # gap fallback left, so their `lifecycle_expect_gap` sentinels are gone
    # from the phase script and there is nothing left to detect as stale.
    if ! grep -Fq '#670 appears resolved' "$fixture_output"; then
        printf 'stale gap control did not name #670\n' >&2
        return 1
    fi
    assert_equals 1 "$FAIL_COUNT" "stale gap fail count"
    if ! jq -e '.minor_update == true' \
        "$COMPARE_EXCHANGE_DIR/update-options-bzr.request.json" >/dev/null; then
        printf 'stale update-options control omitted minor_update request payload\n' >&2
        return 1
    fi
    unset LIFECYCLE_STALE_GAPS
    if [[ $control_failures -ne 0 ]]; then
        return 1
    fi
)

run_parity_report_fixture() {
    local report="$PYBZ_DIR/../../../docs/dev/python-bugzilla-parity.md"
    local row
    # shellcheck disable=SC2016 # Markdown code spans are literal fixture data.
    local -a rows=(
        '| Bug create and first description | `bzr bug create`, `bzr comment list`, `bzr bug view` | parity | `compare/01-bug-lifecycle/create` |'
        '| Bug query | `bzr bug list` | parity | `compare/01-bug-lifecycle/query` |'
        '| Bug update | `bzr bug update` | parity | `compare/01-bug-lifecycle/update` |'
        '| Bug view | `bzr bug view` | parity | `compare/01-bug-lifecycle/view` |'
        '| Bug history | `bzr bug history` | parity | `compare/01-bug-lifecycle/history` |'
        '| Server saved search | `bzr bug search --saved-search` | stock: bzr errors, python-bugzilla returns unfiltered results (#670); Red-Hat-shaped proxy: bzr filters | `compare/01-bug-lifecycle/saved-search` |'
        '| Generic arbitrary fields | `bzr bug create/update --field` | parity | `compare/01-bug-lifecycle/arbitrary-fields` |'
        '| Comment tags and minor update | `bzr bug update --comment-tag --minor-update` | comment tags: parity; minor update — bz50/bz52: warns (no core support, mail sent anyway); bz53: parity | `compare/01-bug-lifecycle/update-options` |'
        '| Whiteboard match types | `bzr bug list --status-whiteboard-type` | supported | `compare/01-bug-lifecycle/query-match-types` |'
        '| Personal bug tags | `bzr bug tag`, `bzr bug list --tag` | parity | `compare/01-bug-lifecycle/bug-tags` |'
        '| Public comments | `bzr comment add`, `bzr comment list` | parity | `compare/02-comments/public-comments` |'
        '| Private comments over REST | `bzr comment add --private`, `bzr comment list` | parity | `compare/02-comments/private-comments-rest` |'
        '| Private comments over XML-RPC | `bzr comment add --private`, `bzr comment list` | parity | `compare/02-comments/private-comments-xmlrpc` |'
        '| Attachment upload metadata and comment | `bzr attachment upload`, `bzr attachment list`, `bzr comment list` | parity | `compare/03-attachments/upload-metadata-comment` |'
        '| Attachment download content | `bzr attachment download` | parity | `compare/03-attachments/download-content` |'
        '| Attachment flags | `bzr attachment update --flag` | parity | `compare/03-attachments/attachment-flags` |'
        '| Private attachments over REST | `bzr attachment list/view/download` | parity | `compare/03-attachments/private-attachments-rest` |'
        '| Private attachments over XML-RPC | `bzr attachment list/view/download` | parity | `compare/03-attachments/private-attachments-xmlrpc` |'
        '| Multi-bug attachment upload | `bzr attachment upload` | parity | `compare/03-attachments/multi-bug-upload` |'
        '| Ignore obsolete attachments | `bzr attachment download --bug --ignore-obsolete` | parity | `compare/03-attachments/ignore-obsolete` |'
        '| User create, get, and search | `bzr user create`, `bzr user search` | parity | `compare/04-users-groups/user-create-get-search` |'
        '| Group get and list | `bzr group view` | parity | `compare/04-users-groups/group-get-and-list` |'
        '| Membership add and remove | `bzr group add-user/remove-user`, `bzr user search` | parity | `compare/04-users-groups/membership-add-remove` |'
        '| Product catalogues | `bzr product list --type` | parity | `compare/05-products-components/product-catalogues` |'
        '| Component create | `bzr component create`, `bzr component view` | parity | `compare/05-products-components/component-create` |'
        '| RHBZ ExternalBugs add | `bzr bug external-bug add` | RHBZ XML-RPC parity | `compare/08-rhbz-externalbugs/add` |'
        '| RHBZ ExternalBugs update | `bzr bug external-bug update` | RHBZ XML-RPC parity | `compare/08-rhbz-externalbugs/update` |'
        '| RHBZ ExternalBugs remove | `bzr bug external-bug remove` | RHBZ XML-RPC parity | `compare/08-rhbz-externalbugs/remove` |'
        '| RHBZ component update | `bzr component update --product <P> --component <C>` | parity | `compare/08-rhbz-externalbugs/component-update` |'
        '| RHBZ sub-components | `bzr bug update --field-json -` with `rh_sub_components` | parity | `compare/09-rhbz-fields/sub-components` |'
        '| RHBZ target release | `bzr bug update --field target_release=...` | parity | `compare/09-rhbz-fields/target-release` |'
        '| RHBZ fixed-in | `bzr bug update --field cf_fixed_in=...` | parity | `compare/09-rhbz-fields/fixed-in` |'
        '| RHBZ whiteboards | `bzr bug update --field cf_*_whiteboard=...` | parity | `compare/09-rhbz-fields/whiteboards` |'
        '| API-key placement by server version | `bzr whoami` | bz50/bz52: both query; bz53: bzr header, python-bugzilla query | `compare/06-auth-config-tls/api-key-placement` |'
        '| Restricted password login | `bzr auth login --restrict-login` | parity | `compare/06-auth-config-tls/restricted-login` |'
        '| Cached login token reuse | persisted `token` configuration | parity | `compare/06-auth-config-tls/cached-token` |'
        '| Logout token invalidation | `bzr auth logout` | parity | `compare/06-auth-config-tls/logout` |'
        '| bugzillarc three-file precedence | no equivalent | python-bugzilla only | `compare/06-auth-config-tls/bugzillarc-precedence` |'
        '| bugzillarc default URL | no equivalent | python-bugzilla only | `compare/06-auth-config-tls/bugzillarc-default-url` |'
        '| bugzillarc URL-substring section | no equivalent | python-bugzilla only | `compare/06-auth-config-tls/bugzillarc-substring-section` |'
        '| Disable TLS verification | `--server-tls-insecure` | parity | `compare/06-auth-config-tls/nosslverify` |'
        '| Login-token request transport | persisted `token` configuration | parity | `compare/06-auth-config-tls/token-transport-gap` |'
        '| Login and logout commands | `bzr auth login`, `bzr auth logout` | parity | `compare/06-auth-config-tls/login-command-gap` |'
        '| bugzillarc API-key import | `bzr config import-bugzillarc` | parity; username/password and client certificates are reported unsupported | `compare/06-auth-config-tls/bugzillarc-import` |'
        '| Client certificate configuration | no equivalent | deliberate non-goal; #677 closed NOT_PLANNED | `compare/06-auth-config-tls/client-certificate-surface-gap` |'
        '| Red Hat Bearer API-key transport | automatic REST transport for `bugzilla.redhat.com` | parity | `compare/06-auth-config-tls/bearer-gap` |'
    )

    for row in "${rows[@]}"; do
        if [[ $(grep -Fxc "$row" "$report") -ne 1 ]]; then
            printf 'missing or duplicate parity report row: %s\n' "$row" >&2
            return 1
        fi
    done

    # The capability rows above prove individual operations.  The consolidation
    # matrix is a separate contract: it must retain every declared 3.3.0
    # reference-surface group, rather than silently returning to an unclassified
    # remainder as comparison phases evolve.
    # shellcheck disable=SC2016 # Markdown code spans are literal fixture data.
    local -a surface_groups=(
        '`--bugzilla`, `--verbose`, `--debug`, `--version`, `--bztype`'
        '`--nosslverify`, `--cert`'
        '`--login`, `--username`, `--password`, `--restrict-login`, `--ensure-logged-in`, `--no-cache-credentials`, `--cookiefile`, `--tokenfile`, `--api-key`, `pos_username`, `pos_password`'
        '`--full`, `--ids`, `--extra`, `--oneline`, `--json`, `--includefield`, `--extrafield`, `--excludefield`, `--raw`, `--outputformat`'
        '`--field`, `--field-json`'
        '`--product`, `--version`, `--component`, `--summary`, `--short_desc`, `--comment`, `--long_desc`, `--sub-component`, `--os`, `--arch`, `--severity`, `--priority`, `--alias`, `--status`, `--bug_status`, `--url`, `--target_milestone`, `--target_release`, `--blocked`, `--dependson`, `--keywords`, `--groups`, `--cc`, `--assigned_to`, `--assignee`, `--qa_contact`, `--private`, `--id`, `--bug_id`, `--reporter`'
        '`--quicksearch`, `--savedsearch`, `--savedsearch-sharer-id`, `--from-url`, `--emailtype`, `--components_file`, `--url_type`, `--keywords_type`, `--status_whiteboard_type`, `--fixed_in_type`'
        '`--products`, `--components`, `--component_owners`, `--versions`, `--active-components`'
        '`--close`, `--dupeid`, `--reset-assignee`, `--reset-qa-contact`, `--file`, `--description`, `--type`, `--get`, `--getall`, `--get-all`, `--ignore-obsolete`, `--comment-tag`, `--minor-update`, `--flag`, `--tags`, `--whiteboard`, `--status_whiteboard`, `--devel_whiteboard`, `--internal_whiteboard`, `--qa_whiteboard`, `--fixed_in`'
        '`url_to_query`, `fix_url`, `get_rcfile_default_url`, `bz_ver_major`, `bz_ver_minor`, `readconfig`, `connect`, `is_xmlrpc`, `is_rest`, `get_requests_session`, `disconnect`'
        '`login`, `interactive_save_api_key`, `interactive_login`, `logout`, `logged_in`'
        '`getbugfields`, `product_get`, `refresh_products`, `getproducts`, `getcomponentsdetails`, `getcomponentdetails`, `getcomponents`, `addcomponent`, `editcomponent`, `getbug`, `getbugs`, `get_comments`, `build_query`, `query_return_extra`, `query`, `pre_translation`, `post_translation`, `bugs_history_raw`'
        '`update_bugs`, `update_tags`, `update_flags`, `build_update`, `attachfile`, `openattachment_data`, `openattachment`, `updateattachmentflags`, `get_attachments`, `build_createbug`, `createbug`'
        '`getuser`, `getusers`, `searchusers`, `createuser`, `updateperms`, `getgroup`, `getgroups`'
        '`add_external_tracker`, `update_external_tracker`, `remove_external_tracker`'
    )
    for row in "${surface_groups[@]}"; do
        if [[ $(grep -Fc "| $row |" "$report") -ne 1 ]]; then
            printf 'missing or duplicate 3.3.0 reference-surface group: %s\n' "$row" >&2
            return 1
        fi
    done
    # shellcheck disable=SC2016 # Markdown code spans are literal fixture data.
    local -a classification_fragments=(
        'RHBZ sub-components and target release are proven writable and readable through `bzr bug view`;'
        'URL/whiteboard/email match types are parity.'
        'RHBZ whiteboard/fixed-in writes are parity.'
        'RHBZ component update is capability-gated XML-RPC parity.'
        'RHBZ `ExternalBugs` mutations are parity through `bzr bug external-bug`.'
    )
    for row in "${classification_fragments[@]}"; do
        if [[ $(grep -Fc "$row" "$report") -ne 1 ]]; then
            printf 'missing or duplicate parity classification: %s\n' "$row" >&2
            return 1
        fi
    done
    if grep -Eiq '^\|.*\|[^|]*\bunknown\b[^|]*\|' "$report"; then
        printf 'parity report contains an unclassified unknown row\n' >&2
        return 1
    fi

    local cli_doc="$PYBZ_DIR/../../../docs/bzr-cli.md"
    local commands="$PYBZ_DIR/../../../content/skills/bzr-reference/reference/commands.md"
    local cli_config="$PYBZ_DIR/../../../src/cli/config.rs"
    local cli_auth="$PYBZ_DIR/../../../src/cli/auth.rs"
    local cli_bug="$PYBZ_DIR/../../../src/cli/bug/mod.rs"
    local -a mappings=(
        "$cli_config|ImportBugzillarc|$cli_doc|│   ├── import-bugzillarc [--path <FILE>]"
        "$cli_config|ImportBugzillarc|$commands|bzr config import-bugzillarc [--path <file>]"
        "$cli_auth|AuthAction|$commands|## auth"
        "$cli_auth|restrict_login|$commands|--restrict-login"
        "$cli_bug|status-whiteboard-type|$commands|--status-whiteboard-type"
        "$cli_bug|url-type|$commands|--url-type"
        "$cli_bug|email-type|$commands|--email-type"
    )
    local mapping source source_term reference reference_term
    for mapping in "${mappings[@]}"; do
        IFS='|' read -r source source_term reference reference_term <<<"$mapping"
        if ! grep -Fq -- "$source_term" "$source" ||
            ! grep -Fq -- "$reference_term" "$reference"; then
            printf 'CLI reference mapping is missing: %s -> %s\n' \
                "$source_term" "$reference_term" >&2
            return 1
        fi
    done
}

run_sidecar_stop_failure_fixture() (
    local error_output
    error_output=$(mktemp)
    trap 'rm -f "$error_output"' EXIT
    BZ_VERSION=bz50
    PYBZ_RUNTIME=fake_runtime

    # Invoked indirectly through pybz_sidecar_stop's runtime argument.
    # shellcheck disable=SC2317,SC2329
    fake_runtime() {
        if [[ $1 == container && $2 == inspect ]]; then
            return 0
        fi
        if [[ $1 == rm && $2 == -f ]]; then
            return 1
        fi
        return 2
    }

    if pybz_sidecar_stop fake_runtime 2>"$error_output"; then
        printf 'sidecar removal failure was ignored\n' >&2
        return 1
    fi
    if ! grep -Fq 'pybz_sidecar_stop: could not remove sidecar:' "$error_output"; then
        printf 'sidecar removal failure omitted its diagnostic\n' >&2
        return 1
    fi
    assert_equals fake_runtime "$PYBZ_RUNTIME" "failed sidecar ownership"
)

check_host_login_fixture() (
    local file host_config="$BZR_HOST_CONFIG_DIR/bzr/config.toml"
    grep -Fxq 'token = "fixture-token"' "$host_config"
    shopt -s dotglob nullglob
    for file in "$COMPARE_EXCHANGE_DIR"/*; do
        printf 'host login left a file in the exchange: %s\n' "${file##*/}" >&2
        return 1
    done

    : >"$host_config"
    curl() { printf '{}\n'; }
    if r11_bzr_token_control || [[ -s $host_config ]]; then
        printf 'host login accepted a missing token\n' >&2
        return 1
    fi
    curl() {
        printf '{"token":"fixture-token"}\n'
        return 1
    }
    if r11_bzr_token_control || [[ -s $host_config ]]; then
        printf 'host login accepted a failed request\n' >&2
        return 1
    fi
)

check_auth_request_removal_failures() {
    local fixture_root="$1" result_case expected observed malformed_status=0
    printf 'not-json\n' >"$fixture_root/malformed"
    jq -e true "$fixture_root/malformed" >/dev/null 2>"$fixture_root/parser-error" ||
        malformed_status=$?
    [[ $malformed_status -gt 1 ]]
    for result_case in '0 1 1' "1 0 $malformed_status" "1 1 $malformed_status"; do
        read -r adapter_bad removal_fail expected <<<"$result_case"
        observed=0
        r11_auth_control login true 2>"$fixture_root/error" || observed=$?
        assert_equals "$expected" "$observed" "auth cleanup status"
        if [[ $removal_fail == 1 ]]; then
            [[ -f $mock_input ]]
            command rm "$mock_input"
        else
            [[ ! -e $mock_input ]]
        fi
    done
}

check_auth_request_write_failures() {
    local fixture_root="$1" input observed
    adapter_bad=0 removal_fail=0 temp_fail=1 observed=0
    r11_write_auth_request invalid >"$fixture_root/path" || observed=$?
    assert_equals 2 "$observed" "invalid auth operation before allocation"
    observed=0
    r11_write_auth_request login >"$fixture_root/path" || observed=$?
    assert_equals 43 "$observed" "auth input allocation failure"
    temp_fail=0 writer_fail=1 observed=0
    r11_write_auth_request login >"$fixture_root/path" || observed=$?
    assert_equals 42 "$observed" "partial auth writer status"
    [[ -f $fixture_root/writer-hit ]]
    for input in "$COMPARE_EXCHANGE_DIR"/r11-login.input.*; do [[ ! -e $input ]]; done
}

run_auth_request_files_fixture() (
    local fixture_root input attempt names mock_input='' adapter_bad=0 removal_fail=0
    local before writer_fail=0 temp_fail=0
    fixture_root=$(mktemp -d)
    trap 'command rm -r -- "$fixture_root"' EXIT
    comparison_directories "$fixture_root"
    names="$fixture_root/names"
    : >"$names"
    COMPARE_ADMIN_EMAIL=fixture@test.invalid COMPARE_ADMIN_PASSWORD=fixture-password
    sed '/^test_begin /,$d' "$PYBZ_DIR/../compare/06-auth-config-tls.sh" \
        >"$fixture_root/auth-helpers.sh"
    # shellcheck disable=SC1091 # Load actual helpers without executing phase cases.
    source "$fixture_root/auth-helpers.sh"
    run_pybz_adapter() {
        local output="$COMPARE_EXCHANGE_DIR/${3##*/}"
        mock_input="$COMPARE_EXCHANGE_DIR/${2##*/}"
        BZR_EXIT=9
        printf '%s\n' "${2##*/}" >>"$names"
        assert_equals 600 "$(file_mode "$mock_input")" "auth request mode" || return
        jq -e --arg operation "$1" '
            . == ({url:"http://127.0.0.1",username:"fixture@test.invalid"} +
                (if $operation == "login" then
                    {password:"fixture-password",restrict_login:true} else {} end))' \
            "$mock_input" >/dev/null || return
        if [[ $adapter_bad == 1 ]]; then
            printf 'not-json\n' >"$output"
        else
            printf '%s\n' '{"transport":"REST","result":{"authenticated":true,"cache_used":true}}' \
                >"$output"
        fi
        BZR_EXIT=0
    }
    rm() {
        local path="${*: -1}"
        if [[ $removal_fail == 1 && $path == "$mock_input" ]]; then return 44; fi
        command rm "$@"
    }
    mktemp() {
        [[ $temp_fail == 0 ]] || return 43
        command mktemp "$@"
    }
    printf() {
        if [[ $writer_fail == 1 && $1 == '{"url":'* ]]; then
            builtin printf 'partial'
            builtin printf 'hit\n' >"$fixture_root/writer-hit"
            return 42
        fi
        # shellcheck disable=SC2059 # Forward the intercepted printf argv unchanged.
        builtin printf "$@"
    }
    for attempt in 1 2 3; do
        r11_auth_control login true
        [[ ! -e $mock_input ]]
    done
    assert_equals 3 "$(sort -u "$names" | awk 'END {print NR}')" "distinct auth inputs"
    input=$(mktemp "$COMPARE_EXCHANGE_DIR/r11-login.input.XXXXXX")
    before=$(wc -l <"$names")
    if r11_cached_control; then
        printf 'cached login accepted a leftover input\n' >&2
        return 1
    fi
    assert_equals "$before" "$(wc -l <"$names")" "cached guard adapter calls"
    command rm "$input"
    r11_cached_control
    check_auth_request_removal_failures "$fixture_root"
    check_auth_request_write_failures "$fixture_root"
)

run_auth_config_tls_phase_fixture() (
    local phase="$PYBZ_DIR/../compare/06-auth-config-tls.sh" fixture_root fixture_output
    fixture_root=$(mktemp -d)
    trap 'rm -rf "$fixture_root"' EXIT
    comparison_directories "$fixture_root"
    fixture_output="$fixture_root/output"
    if [[ ! -r $phase ]]; then
        printf 'missing auth/config/TLS comparison phase\n' >&2
        return 1
    fi
    TEST_ID_PREFIX=compare CURRENT_TEST_GROUP=06-auth-config-tls BZ_VERSION=bz50
    COMPARE_ADMIN_EMAIL=admin@test.bzr
    COMPARE_ADMIN_PASSWORD=test-password
    BZ_URL=http://127.0.0.1:8080
    BZR_STDOUT="$fixture_root/bzr.stdout" BZR_STDERR="$fixture_root/bzr.stderr"
    BZR_STDOUT_RAW="$fixture_root/bzr.stdout.raw"
    mkdir -p "$BZR_HOST_CONFIG_DIR/bzr"
    r11_api_key_control() { return 0; }
    r11_login_control() { return 0; }
    r11_cached_control() { [[ ${R11_FIXTURE_CACHED_FAIL:-0} -eq 0 ]]; }
    r11_logout_control() { return 0; }
    r11_bugzillarc_control() { return 0; }
    r11_bugzillarc_import_control() { return 0; }
    r11_tls_control() { return 0; }
    r11_certificate_control() { return 0; }
    r11_bearer_control() { return 0; }
    r11_parser_gap() { return 0; }
    curl() { printf '{"token":"fixture-token"}\n'; }
    run_bzr() {
        BZR_EXIT=0
        case "${R11_FIXTURE_BZR_FAIL:-}:$*" in
        setup:*'config set-server r11-login '*) BZR_EXIT=9 ;;
        login:*'--server r11-login auth login '*) BZR_EXIT=9 ;;
        whoami:*'--server r11-login whoami'*) BZR_EXIT=9 ;;
        bug-my:*'--server r11-login bug my --limit 1'*) BZR_EXIT=9 ;;
        logout:*'--server r11-login auth logout'*) BZR_EXIT=9 ;;
        esac
    }
    reset_r11_fixture() {
        PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
        SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0
        : >"$fixture_output"
    }
    reset_r11_fixture
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    assert_equals query "$(r11_expected_bzr_auth_kind bz50)" "bz50 auth kind"
    assert_equals query "$(r11_expected_bzr_auth_kind bz52)" "bz52 auth kind"
    assert_equals header "$(r11_expected_bzr_auth_kind bz53)" "bz53 auth kind"
    assert_equals 14 "$PASS_COUNT" "auth/config/TLS pass count"
    assert_equals 0 "$FAIL_COUNT" "auth/config/TLS failure count"
    assert_equals 1 "$GAP_COUNT" "auth/config/TLS gap count"
    check_host_login_fixture
    BZR_COMPARE_API_KEY=synthetic-fixture-key
    printf 'auth-kind %s\nauth-kind query count=1\n' "$BZR_COMPARE_API_KEY" \
        >"$COMPARE_EXCHANGE_DIR/auth-evidence"
    if r11_auth_evidence_is query "$COMPARE_EXCHANGE_DIR/auth-evidence" 1 2>"$fixture_output"; then
        printf 'comparison accepted rejected warmup evidence\n' >&2
        return 1
    fi
    assert_equals 'r11 auth evidence rejected a fixture key record' \
        "$(<"$fixture_output")" "fixed auth evidence rejection diagnostic"
    (
        unset -f r11_tls_control
        tls_fixture_start() { return 0; }
        run_bzr_raw() { BZR_EXIT=0; }
        pybz_proxy_stop() { return 0; }
        _tls_cleanup() { : >"$COMPARE_EXCHANGE_DIR/tls-cleaned"; }
        BZ_PORT=8080
        reset_r11_fixture
        source "$phase" >/dev/null
        [[ -e $COMPARE_EXCHANGE_DIR/tls-cleaned ]]
    )
    (
        # Exercise the real parser-gap check against bzr's --json usage-error
        # envelope; the plain clap line it replaced must no longer match.
        unset -f r11_parser_gap
        local stderr_kind usage_message
        usage_message="error: unexpected argument '--server-tls-client-cert' found"
        usage_message+=$'\n\n  tip: a similar argument exists: \'--server-tls-ca-cert\'\n'
        run_bzr() {
            BZR_EXIT=0
            [[ " $* " == *' --server-tls-client-cert '* ]] || return 0
            BZR_EXIT=2
            case "$stderr_kind" in
            json)
                jq --null-input --compact-output --arg message "$usage_message" \
                    '{schema_version: "4.0.5", error: {transient: false,
                        retryable: false, type: "usage", message: $message,
                        exit_code: 2}}' >"$BZR_STDERR"
                ;;
            text) printf '%s' "$usage_message" >"$BZR_STDERR" ;;
            esac
        }
        reset_r11_fixture
        stderr_kind=json
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        assert_equals 0 "$FAIL_COUNT" "client certificate JSON usage failure count"
        assert_equals 1 "$GAP_COUNT" "client certificate JSON usage gap count"
        grep -Fq '[compare/06-auth-config-tls/client-certificate-surface-gap]' \
            "$fixture_output"
        reset_r11_fixture
        stderr_kind=text
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        assert_equals 1 "$FAIL_COUNT" "client certificate plain usage failure count"
        assert_equals 0 "$GAP_COUNT" "client certificate plain usage gap count"
    )
    reset_r11_fixture
    R11_FIXTURE_CACHED_FAIL=1
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    unset R11_FIXTURE_CACHED_FAIL
    if [[ $FAIL_COUNT -lt 2 ]] || grep -Fq 'GAP (#676)' "$fixture_output"; then
        printf 'cached-token positive-control failure became gap #676\n' >&2
        return 1
    fi
    for step in setup login whoami bug-my logout; do
        reset_r11_fixture
        R11_FIXTURE_BZR_FAIL="$step"
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset R11_FIXTURE_BZR_FAIL
        assert_equals 13 "$PASS_COUNT" "login-command-identity $step pass count"
        assert_equals 1 "$FAIL_COUNT" "login-command-identity $step failure count"
        if ! grep -Fq '[compare/06-auth-config-tls/login-command-identity]' "$fixture_output"; then
            printf 'login-command-identity %s fault omitted its stable ID\n' "$step" >&2
            return 1
        fi
        if test_summary >/dev/null; then
            printf 'login-command-identity %s fault produced a successful summary\n' "$step" >&2
            return 1
        fi
    done
)
run_namespace_proxy_helper_fixture() (
    local fixture_root staged log_path error_output
    fixture_root=$(mktemp -d)
    error_output=$(mktemp)
    trap 'redhat_shape_stop || :; _tls_cleanup; rm -rf "$fixture_root"; rm -f "$error_output"' EXIT
    FUNC_CONFIG_DIR="$fixture_root"
    COMPARE_EXCHANGE_DIR="$fixture_root/compare"
    mkdir -p "$COMPARE_EXCHANGE_DIR"
    BZ_VERSION=bz50
    PYBZ_RUNTIME=fake_proxy_runtime
    FAKE_PROXY_LOG="$fixture_root/runtime.args"
    FAKE_PROXY_ALIVE=0
    FAKE_PROXY_READY=1
    : >"$FAKE_PROXY_LOG"
    local signal=ready retries=0
    sleep() {
        if [[ $1 != 1 ]]; then
            /bin/sleep "$1"
            return
        fi
        retries=$((retries + 1))
        if [[ $signal == delayed ]]; then
            if [[ $retries == 1 ]]; then
                printf "BZR_PROXY_READY 18080" >"$COMPARE_EXCHANGE_DIR/redhat.proxy.log"
            else
                printf "\n" >>"$COMPARE_EXCHANGE_DIR/redhat.proxy.log"
            fi
        fi
    }
    fixture_mode() {
        file_mode "$1"
    }
    openssl() {
        local previous='' argument
        case "$1 ${2:-}" in
        'x509 -in') printf 'fixture-der' ;;
        'dgst -sha256') command cat ;;
        'base64 -A') command cat ;;
        *)
            for argument in "$@"; do
                if [[ $previous == -keyout || $previous == -out ]]; then
                    : >"$argument"
                fi
                previous="$argument"
            done
            ;;
        esac
    }
    python3() {
        case "$HOST_PROXY_READY" in
        stderr)
            printf 'BZR_PROXY_READY 41001\n' >&2
            exec /bin/sleep 0.3 ;;
        stdout)
            printf 'BZR_PROXY_READY 41001\n'
            exec /bin/sleep 60 ;;
        *) return 1 ;;
        esac
    }
    reject_proxy_call() {
        local message="$1"
        shift
        if "$@" 2>"$error_output"; then
            printf '%s\n' "$message" >&2
            return 1
        fi
    }
    fake_proxy_runtime() {
        printf '%q ' "$@" >>"$FAKE_PROXY_LOG"
        printf '\n' >>"$FAKE_PROXY_LOG"
        [[ $1 == exec ]] || return 2
        case "${3:-}:${5:-}" in
        sh:*pybz-proxy-start*)
            local evidence="$COMPARE_EXCHANGE_DIR/$7.proxy.log"
            case "$signal" in
            ready) printf 'BZR_PROXY_READY %s\n' "$9" >"$evidence" ;;
            wrong) printf 'BZR_PROXY_READY 1844\n' >"$evidence" ;;
            busy) printf 'OSError: Address already in use\n' >"$evidence" ;;
            esac
            if [[ $7 == tls ]]; then
                printf 'mapped-cert=/work/%s/server.crt mapped-key=/work/%s/server.key\n' \
                    "${10}" "${10}" >>"$FAKE_PROXY_LOG"
            fi
            printf '4242\n'
            ;;
        sh:*pybz-proxy-alive*) [[ $FAKE_PROXY_ALIVE -eq 1 ]] ;;
        sh:*pybz-proxy-stop*) FAKE_PROXY_ALIVE=0 ;;
        sh:*pybz-auth-cache-clear*) ;;
        python:*) [[ $FAKE_PROXY_READY -eq 1 ]] ;;
        0:sh) [[ $2 == --user && ${7:-} == *pybz-redhat-alias* ]] ;;
        *) return 2 ;;
        esac
    }
    HOST_PROXY_READY=dead
    reject_proxy_call 'exited host TLS proxy was accepted' tls_fixture_start 8080
    HOST_PROXY_READY=stderr
    reject_proxy_call 'diagnostic text was interpreted as readiness' tls_fixture_start 8080
    HOST_PROXY_READY=stdout
    BZR_FUNC_TLS_PORT=0_0 reject_proxy_call 'malformed TLS port accepted' tls_fixture_start 8080
    BZR_FUNC_REDHAT_PORT=0_0 reject_proxy_call 'malformed Red Hat port accepted' \
        redhat_shape_start 8080
    tls_fixture_start 8080
    if [[ $TLS_FIXTURE_DIR != "$FUNC_CONFIG_DIR"/tls.* ]]; then
        printf 'TLS fixture was not created beneath FUNC_CONFIG_DIR\n' >&2
        return 1
    fi
    assert_equals 41001 "$TLS_PORT" "announced host TLS port"
    if ! compgen -G "$PROXY_LOG_DIR/tls.*" >/dev/null || [[ -e $TLS_FIXTURE_DIR/proxy.log ]]; then
        printf 'TLS diagnostics did not stay in the host capture directory\n' >&2
        return 1
    fi
    assert_equals 700 "$(fixture_mode "$TLS_FIXTURE_DIR")" "TLS fixture directory mode"
    assert_equals 700 "$(fixture_mode "$PROXY_LOG_DIR")" "host proxy diagnostics directory mode"
    assert_equals 600 "$(fixture_mode "$TLS_FIXTURE_DIR/server.key")" \
        "TLS fixture key mode"
    _tls_cleanup
    mkdir "$FUNC_CONFIG_DIR/redhat-shape-proxy.log"
    redhat_shape_start 8080
    [[ $REDHAT_SHAPE_LOG == "$PROXY_LOG_DIR"/redhat.* && -f $REDHAT_SHAPE_LOG ]] || {
        printf 'Red Hat diagnostics did not stay in the host capture directory\n' >&2
        return 1
    }
    redhat_shape_stop
    staged=$(pybz_stage_proxy "$PYBZ_DIR/../redhat-shape-proxy.py" redhat-proxy.py)
    assert_equals /work/compare/redhat-proxy.py "$staged" "staged proxy path"
    assert_equals 600 "$(fixture_mode "$COMPARE_EXCHANGE_DIR/redhat-proxy.py")" \
        "staged proxy mode"
    reject_proxy_call 'unsafe proxy destination was accepted' \
        pybz_stage_proxy "$PYBZ_DIR/../redhat-shape-proxy.py" ../escape.py
    printf 'stale evidence\n' >"$COMPARE_EXCHANGE_DIR/redhat.proxy.log"
    FAKE_PROXY_ALIVE=1
    log_path=$(pybz_proxy_start redhat 18080)
    assert_equals "$COMPARE_EXCHANGE_DIR/redhat.proxy.log" "$log_path" \
        "Red Hat evidence path"
    assert_equals "BZR_PROXY_READY 18080" "$(<"$log_path")" "fresh Red Hat evidence"
    assert_equals 600 "$(fixture_mode "$log_path")" "Red Hat evidence mode"
    assert_equals 4242 "$(<"$COMPARE_EXCHANGE_DIR/redhat.proxy.pid")" \
        "Red Hat proxy PID"
    if ! grep -Fq '/work/compare/redhat-proxy.py' "$FAKE_PROXY_LOG" ||
        ! grep -Fq '127.0.0.1' "$FAKE_PROXY_LOG"; then
        printf 'Red Hat proxy invocation omitted its fixed mapped path or loopback backend\n' >&2
        return 1
    fi
    reject_proxy_call 'live prior proxy PID was accepted' pybz_proxy_start redhat 18080
    FAKE_PROXY_ALIVE=0
    pybz_proxy_stop redhat
    pybz_proxy_stop redhat
    pybz_auth_cache_clear
    if ! grep -Fq 'python-bugzilla-token' "$FAKE_PROXY_LOG" ||
        ! grep -Fq 'python-bugzilla-stale-token' "$FAKE_PROXY_LOG"; then
        printf 'auth cache cleanup omitted a comparison-owned token path\n' >&2
        return 1
    fi
    mkdir -p "$FUNC_CONFIG_DIR/tls-fixture"
    : >"$FUNC_CONFIG_DIR/tls-fixture/server.crt"
    : >"$FUNC_CONFIG_DIR/tls-fixture/server.key"
    chmod 600 "$FUNC_CONFIG_DIR/tls-fixture/server.crt" \
        "$FUNC_CONFIG_DIR/tls-fixture/server.key"
    pybz_stage_proxy "$PYBZ_DIR/../tls-proxy.py" tls-proxy.py >/dev/null
    FAKE_PROXY_ALIVE=1
    log_path=$(pybz_proxy_start tls 18443 tls-fixture)
    assert_equals "$COMPARE_EXCHANGE_DIR/tls.proxy.log" "$log_path" \
        "TLS evidence path"
    if ! grep -Fq '/work/tls-fixture/server.crt' "$FAKE_PROXY_LOG" ||
        ! grep -Fq '/work/tls-fixture/server.key' "$FAKE_PROXY_LOG"; then
        printf 'TLS proxy invocation omitted mapped private material\n' >&2
        return 1
    fi
    pybz_proxy_stop tls

    signal=delayed
    FAKE_PROXY_ALIVE=1
    printf 'BZR_PROXY_READY 18080\n' >"$COMPARE_EXCHANGE_DIR/redhat.proxy.log"
    pybz_proxy_start redhat 18080 >/dev/null
    assert_equals 2 "$retries" "delayed launch retries"
    pybz_proxy_stop redhat

    signal=wrong
    retries=0
    FAKE_PROXY_ALIVE=1
    reject_proxy_call 'wrong port accepted' pybz_proxy_start tls 18443 tls-fixture
    assert_equals 30 "$retries" "wrong port retries"
    assert_equals 0 "$FAKE_PROXY_ALIVE" "wrong port cleanup"
    [[ ! -e $COMPARE_EXCHANGE_DIR/tls.proxy.pid ]]

    signal=ready
    FAKE_PROXY_ALIVE=1
    FAKE_PROXY_READY=0
    reject_proxy_call "failed socket probe accepted" pybz_proxy_start redhat 18080
    assert_equals 0 "$FAKE_PROXY_ALIVE" "failed probe cleanup"
    FAKE_PROXY_READY=1

    for invalid in 'invalid 18080' 'redhat 0' 'redhat 65536' 'redhat not-a-port'; do
        # shellcheck disable=SC2086 # fixture intentionally splits kind and port
        reject_proxy_call "invalid proxy start was accepted: $invalid" pybz_proxy_start $invalid
    done
    printf 'not-a-pid\n' >"$COMPARE_EXCHANGE_DIR/redhat.proxy.pid"
    reject_proxy_call 'malformed proxy PID was accepted' pybz_proxy_stop redhat
    rm -f "$COMPARE_EXCHANGE_DIR/redhat.proxy.pid"
    FAKE_PROXY_READY=1
    reject_proxy_call 'dead launch PID was accepted via unrelated listener' \
        pybz_proxy_start redhat 18080
    grep -Fq 'redhat proxy exited before readiness confirmation' "$error_output"
    signal=busy
    FAKE_PROXY_READY=0
    reject_proxy_call 'proxy readiness exhaustion was accepted' pybz_proxy_start redhat 18080
    grep -Fq 'redhat proxy was not ready after 30 attempts (port unavailable)' "$error_output"
    FAKE_PROXY_READY=1
    pybz_redhat_alias_install
    pybz_redhat_alias_install
    if grep -Fq fixture-secret "$FAKE_PROXY_LOG"; then
        printf 'secret sentinel reached proxy runtime argv\n' >&2
        return 1
    fi
)
# Ordinary functional runners source only lib.sh; comparison consumers add compare-lib.sh.
run_comparison_library_boundary_fixture() {
    local functional_dir
    local common_defined
    local comparison_defined
    local -a moved=(
        PYBZ_RUNTIME RESOURCE_GAP_ELIGIBLE RESOURCE_GAP_FILE RESOURCE_SERVER
        RESOURCE_MEMBERSHIPS expect_gap run_bzr_in_pybz pybz_image_name pybz_image_ensure
        pybz_sidecar_name pybz_sidecar_running pybz_sidecar_start pybz_auth_cache_clear pybz_sidecar_stop
        pybz_stage_proxy _pybz_proxy_pid_alive pybz_proxy_start pybz_proxy_stop
        pybz_redhat_alias_install _run_pybz_command run_pybz run_pybz_adapter
        pybz_write_api_key_identity_request resource_init resource_membership_record
        resource_membership_clear resource_membership_cleanup resource_name_is_safe
        resource_capture_bzr resource_bzr resource_pybz resource_positive_id
        resource_require_positive_id resource_equal resource_gap_reset resource_gap_allow
        resource_expect_gap seed_comparison_attachment_flag_type
    )
    # shellcheck disable=SC2016 # The child shell expands its own positional parameters.
    local list_defined='
        for library in "${@:2:$1}"; do source "$library" >/dev/null; done
        shift "$(($1 + 1))"
        for name; do
            if declare -F "$name" >/dev/null || declare -p "$name" >/dev/null 2>&1; then
                printf "%s\n" "$name"
            fi
        done'

    functional_dir=$(cd "$PYBZ_DIR/.." && pwd)
    common_defined=$(bash -c "$list_defined" _ 1 "$functional_dir/lib.sh" "${moved[@]}")
    if [[ -n $common_defined ]]; then
        printf 'common functional library defines comparison helpers:\n%s\n' \
            "$common_defined" >&2
        return 1
    fi
    comparison_defined=$(bash -c "$list_defined" _ 2 "$functional_dir/lib.sh" \
        "$functional_dir/compare-lib.sh" "${moved[@]}")
    assert_equals "$(printf '%s\n' "${moved[@]}")" "$comparison_defined" \
        "comparison library definitions"
}

run_adapter_staging_cleanup_fixture() (
    local fixture_root
    local residue
    local status
    local executable
    fixture_root=$(mktemp -d)
    residue="$fixture_root/compare-config"
    executable=$(command -v bash)
    trap 'rm -rf "$fixture_root"' EXIT

    mktemp() {
        local path
        case "$*" in
        '-d /tmp/bzr-compare-config.XXXXXX') path="$residue" ;;
        /tmp/bzr-func-stdout.XXXXXX) path="$fixture_root/stdout" ;;
        /tmp/bzr-func-stdout-raw.XXXXXX) path="$fixture_root/stdout-raw" ;;
        /tmp/bzr-func-stderr.XXXXXX) path="$fixture_root/stderr" ;;
        *) command mktemp "$@"; return ;;
        esac
        if [[ ${1:-} == -d ]]; then
            mkdir -p "$path"
        else
            : >"$path"
        fi
        printf '%s\n' "$path"
    }
    cp() {
        if [[ ${2:-} == "$COMPARE_EXCHANGE_DIR/python-bugzilla-adapter.py" ]]; then
            : >"$fixture_root/injected"
            return 42
        fi
        command cp "$@"
    }

    set +e
    (
        # Keep this checkout's own Bugzilla container out of the runner's cleanup.
        BZR_COMPARE_BIN="$executable" BZR_FUNC_PORT=1 BZR_FUNC_KEEP=1
        # shellcheck source=tests/functional/run-compare.sh
        source "$PYBZ_DIR/../run-compare.sh"
    )
    status=$?
    set -e
    assert_equals 42 "$status" "adapter staging failure status"
    [[ -f $fixture_root/injected ]]
    if [[ -e $residue ]]; then
        printf 'adapter staging failure left exchange residue: %s\n' "$residue" >&2
        return 1
    fi
)

write_fake_bugzilla_module() {
    local fixture_dir="$1"

    mkdir -p "$fixture_dir/bugzilla"
    cat >"$fixture_dir/bugzilla/__init__.py" <<'PY'
class _BackendREST:
    def __init__(self):
        self.comment_tags = []

    def _put(self, path, payload):
        if path != "/bug/comment/350/tags" or payload != {"add": ["probe"]}:
            raise RuntimeError("unexpected comment-tag request")
        self.comment_tags = payload["add"]
        raise ValueError("array response")


class _BackendXMLRPC:
    pass


class _UnknownBackend:
    pass


class BugzillaError(Exception):
    pass


_SERVER_TOKEN_VALID = True


class _FixtureBug:
    def __init__(self, data):
        self._data = data

    def get_raw_data(self):
        return self._data


class _FixtureUser:
    def __init__(self, email):
        self.userid = 601
        self.email = email
        self.name = email
        self.real_name = "Fixture User"
        self.can_login = True
        self.groupnames = ["editbugs"]


class _FixtureGroup:
    groupid = 701
    name = "editbugs"
    description = "Can edit bugs"
    is_active = True
    member_emails = ["fixture-user@test.invalid"]


class _FixtureTokenCache:
    def __init__(self, filename):
        self.filename = filename
    def get_value(self, _url):
        if not self.filename or not __import__("os").path.exists(self.filename):
            return None
        with open(self.filename, encoding="utf-8") as source:
            value = source.read()
        return value or None
    def set_value(self, _url, value):
        if not self.filename:
            return
        __import__("os").makedirs(__import__("os").path.dirname(self.filename), exist_ok=True)
        with open(self.filename, "w", encoding="utf-8") as destination:
            destination.write(value or "")

class _FixtureSession:
    def __init__(self, token_cache, url, cert=None):
        self._token_cache = token_cache
        self._url = url
        self._session = __import__("types").SimpleNamespace(cert=cert)
    def get_auth_params(self):
        token = self._token_cache.get_value(self._url)
        return {"Bugzilla_token": token} if token else {}


class Bugzilla:
    def __init__(
        self,
        url,
        user=None,
        password=None,
        tokenfile=-1,
        configpaths=-1,
        api_key=None,
        cert=None,
        use_creds=True,
        force_rest=False,
        force_xmlrpc=False,
        **_kwargs,
    ):
        auth_fixture = api_key is None and isinstance(tokenfile, str)
        identity_fixture = (
            url == "http://identity-proxy.invalid:18080"
            and api_key == "identity-api-secret"
            and not use_creds
            and force_rest
            and not force_xmlrpc
        )
        if not auth_fixture and not identity_fixture and url is not None and (
            url != "http://127.0.0.1"
            or api_key != "fixture-secret"
            or use_creds
            or (force_rest and force_xmlrpc)
        ):
            raise RuntimeError("unexpected constructor arguments")
        self.url = url or ""
        self.user = user or ""
        self.password = password or ""
        self.cert = cert
        self._tokencache = _FixtureTokenCache(
            tokenfile if isinstance(tokenfile, str) else None
        )
        self._session = _FixtureSession(self._tokencache, self.url, cert)
        self._backend = (
            _UnknownBackend()
            if __import__("os").environ.get("FIXTURE_UNKNOWN_BACKEND") == "1"
            else _BackendXMLRPC()
            if force_xmlrpc
            else _BackendREST()
            if force_rest
            else _BackendXMLRPC()
        )

    def login(self, user=None, password=None, restrict_login=None):
        if user != "fixture-user@test.invalid" or password != "login-secret":
            raise RuntimeError("unexpected login credentials")
        if restrict_login is not True:
            raise RuntimeError("restricted login was not requested")
        self._tokencache.set_value(self.url, "fixture-token")
        return {"id": 601, "token": "fixture-token"}

    def logout(self):
        global _SERVER_TOKEN_VALID
        if __import__("os").environ.get("FIXTURE_LOGOUT_NOOP") != "1":
            _SERVER_TOKEN_VALID = False
        return None

    def connect(self, url):
        self.url = url
        backend_class, fixed_url = self._get_backend_class(url)
        self.url = fixed_url
        self._session = _FixtureSession(self._tokencache, self.url, self.cert)
        self._backend = backend_class(self.url, self._session)
        self._backend.bugzilla_version()

    def build_createbug(self, **params):
        return {"builder": "create", **params}

    def createbug(self, params):
        return _FixtureBug({"id": 101, "request": params})

    def build_query(self, **params):
        return {"builder": "query", **params}

    def query(self, query):
        return [_FixtureBug({"id": 201, "request": query})]

    def build_update(self, **params):
        if "comment" in params:
            comment = {"comment": params.pop("comment")}
            if params.pop("comment_private", False):
                comment["is_private"] = True
            params["comment"] = comment
        return {"builder": "update", **params}

    def update_bugs(self, ids, update):
        return {"ids": ids, "update": update}

    def get_comments(self, ids):
        return {
            "bugs": {
                str(ids[0]): {
                    "comments": [
                        {
                            "id": 350,
                            "text": "tagged comment",
                            "tags": getattr(self._backend, "comment_tags", []),
                        }
                    ]
                }
            }
        }

    def getbug(self, bug_id):
        data = {"id": bug_id, "source": "view"}
        if bug_id == 37:
            from xmlrpc.client import DateTime

            data["last_change_time"] = DateTime("20260101T00:00:00")
        return _FixtureBug(data)

    def bugs_history_raw(self, bug_ids):
        return {
            "bugs": [
                {
                    "id": bug_ids[0],
                    "history": [
                        {
                            "when": "fixture",
                            "changes": [
                                {
                                    "field_name": "summary",
                                    "removed": "old",
                                    "added": "new",
                                }
                            ],
                        }
                    ],
                }
            ]
        }

    def update_tags(self, ids, tags_add=None, tags_remove=None):
        return {"ids": ids, "add": tags_add, "remove": tags_remove}

    def attachfile(self, ids, source, summary, **kwargs):
        with open(source, "rb") as attachment:
            data = attachment.read().decode("utf-8")
        return 451 if ids == [41] and data == "fixture attachment\n" else 0

    def get_attachments(
        self, ids, attachment_ids, include_fields=None, exclude_fields=None
    ):
        if include_fields is not None:
            raise RuntimeError("unexpected attachment include_fields")
        if exclude_fields is None and ids:
            current_name = "../outside.txt" if ids == [42] else "current.txt"
            return {
                "bugs": {
                    str(ids[0]): [
                        {"id": 451, "file_name": "obsolete.txt", "is_obsolete": 1},
                        {"id": 452, "file_name": current_name, "is_obsolete": 0},
                    ]
                }
            }
        if exclude_fields != ["data"]:
            raise RuntimeError("attachment metadata must exclude data")
        return {
            "bugs": ids,
            "attachment_ids": attachment_ids,
            "attachments": {"451": {"id": 451}},
        }

    def openattachment(self, attachment_id):
        from io import BytesIO

        if attachment_id != 451:
            raise RuntimeError("fixture upstream attachment detail")
        return BytesIO(b"fixture attachment\n")

    def openattachment_data(self, attachment):
        from io import BytesIO

        stream = BytesIO(b"fixture attachment\n")
        stream.name = attachment["file_name"]
        return stream

    def updateattachmentflags(self, bug_id, attachment_id, flag_name, **kwargs):
        return {
            "bug_id": bug_id,
            "attachment_id": attachment_id,
            "flag_name": flag_name,
            **kwargs,
        }

    def createuser(self, email, name="", password=""):
        if not password:
            raise RuntimeError("fixture upstream password detail")
        return _FixtureUser(email)

    def getuser(self, email):
        if "Bugzilla_token" in self._session.get_auth_params() and not _SERVER_TOKEN_VALID:
            raise BugzillaError("invalid token")
        if email == "identity-mismatch@test.invalid":
            return _FixtureUser("different-identity@test.invalid")
        return _FixtureUser(email)

    def searchusers(self, pattern):
        return [_FixtureUser(pattern)]

    def updateperms(self, user, action, groups):
        return {"user": user, "action": action, "groups": groups}

    def getgroup(self, name, membership=False):
        return _FixtureGroup()

    def getgroups(self, names, membership=False):
        return [_FixtureGroup()]

    def product_get(self, ptype=None, names=None):
        return [{"id": 801, "name": ptype or names[0]}]

    def addcomponent(self, data):
        return {"id": 901, "request": data}

    def add_external_tracker(self, bug_ids, ext_bz_bug_id, **kwargs):
        return {"action": "add", "bug_ids": [bug_ids], "external_bug_id": ext_bz_bug_id, **kwargs}

    def update_external_tracker(self, **kwargs):
        return {"action": "update", **kwargs}

    def remove_external_tracker(self, **kwargs):
        return {"action": "remove", **kwargs}

    def editcomponent(self, data):
        return {"action": "component-update", "request": data}
PY
    cat >"$fixture_dir/bugzilla/_cli.py" <<'PY'
import os


def open_without_clobber(name, mode):
    stem, extension = os.path.splitext(name)
    candidate = name
    suffix = 0
    while True:
        try:
            descriptor = os.open(candidate, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o666)
            return os.fdopen(descriptor, mode)
        except FileExistsError:
            suffix += 1
            candidate = f"{stem}-{suffix}{extension}"


def _do_get_attach(client, options):
    attachments = client.get_attachments(options.getall, None)["bugs"]
    for values in attachments.values():
        for attachment in values:
            if options.ignore_obsolete and attachment.get("is_obsolete") == 1:
                continue
            source = client.openattachment_data(attachment)
            with open_without_clobber(source.name, "wb") as destination:
                destination.write(source.read())
PY
}

assert_adapter_case() {
    local runtime="$1"
    local sidecar="$2"
    local config_dir="$3"
    local name="$4"
    local operation="$5"
    local request="$6"
    local expected="$7"
    local input="$config_dir/compare/${name}.input.json"
    local output="$config_dir/compare/${name}.output.json"
    local actual

    printf '%s\n' "$request" >"$input"
    chmod 600 "$input"
    "$runtime" exec -e PYTHONPATH=/work/adapter-fixture "$sidecar" \
        python /work/compare/python-bugzilla-adapter.py "$operation" \
        "/work/compare/${name}.input.json" "/work/compare/${name}.output.json"
    actual=$(jq -cS . "$output")
    assert_equals "$expected" "$actual" "adapter $name result"
}

assert_adapter_rejection() {
    local runtime="$1"
    local sidecar="$2"
    local config_dir="$3"
    local name="$4"
    local operation="$5"
    local request="$6"
    local diagnostic="$7"
    local fixture_environment="${8:-}"
    local input="$config_dir/compare/${name}.input.json"
    local output="$config_dir/compare/${name}.output.json"
    local error_output="$config_dir/compare/${name}.stderr" status

    printf '%s\n' "$request" >"$input"
    chmod 600 "$input"
    set +e
    local -a environment=(-e PYTHONPATH=/work/adapter-fixture)
    [[ -z $fixture_environment ]] || environment+=(-e "$fixture_environment")
    "$runtime" exec "${environment[@]}" "$sidecar" \
        python /work/compare/python-bugzilla-adapter.py "$operation" \
        "/work/compare/${name}.input.json" "/work/compare/${name}.output.json" \
        2>"$error_output"
    status=$?
    set -e
    assert_equals 1 "$status" "adapter $name rejection status"
    if ! grep -Fq "$diagnostic" "$error_output"; then
        printf 'adapter rejection %s omitted diagnostic: %s\n' "$name" "$diagnostic" >&2
        return 1
    fi
    if grep -Eq 'fixture-secret|identity-api-secret|rejected-api-secret|identity-user|/work/compare|fixture upstream' \
        "$error_output"; then
        printf 'adapter rejection %s leaked private failure detail\n' "$name" >&2
        return 1
    fi
    if [[ -e $output ]]; then
        printf 'adapter rejection %s created an output file\n' "$name" >&2
        return 1
    fi
}

run_auth_request_mount_fixture() (
    local runtime="$1" sidecar="$2" fixture_root="$3" operation input
    sed '/^test_begin /,$d' "$PYBZ_DIR/../compare/06-auth-config-tls.sh" \
        >"$fixture_root/auth-helpers.sh"
    # shellcheck disable=SC1091 # Actual host writer; helper file is outside all mounts.
    source "$fixture_root/auth-helpers.sh"
    COMPARE_ADMIN_EMAIL=fixture@test.invalid COMPARE_ADMIN_PASSWORD=fixture-password
    for operation in login cached_auth logout login cached_auth logout login cached_auth logout; do
        input=$(r11_write_auth_request "$operation")
        "$runtime" exec "$sidecar" python -c '
import pathlib, runpy, sys
module = runpy.run_path("/work/compare/python-bugzilla-adapter.py")
request = module["_load_request"](pathlib.Path(sys.argv[1]))
expected = {"url":"http://127.0.0.1", "username":"fixture@test.invalid"}
if sys.argv[2] == "login":
    expected.update(password="fixture-password", restrict_login=True)
assert request == expected
' "/work/compare/${input##*/}" "$operation"
        rm -f -- "$input"
        [[ ! -e $input ]]
    done
)

run_adapter_fixture() {
    local runtime="$1"
    local sidecar="$2"
    local config_dir="$3"
    local adapter="$PYBZ_DIR/../compare/python-bugzilla-adapter.py"
    local error_output="$config_dir/adapter-error.stderr"
    local invalid_input="$config_dir/compare/invalid-id.input.json"
    local local_input="$config_dir/compare/component-update-local.input.json"
    local local_output="$config_dir/compare/component-update-local.output.json"
    local invalid_status

    if [[ ! -r $adapter ]]; then
        printf 'python-bugzilla comparison adapter is missing: %s\n' "$adapter" >&2
        return 1
    fi
    mkdir -p "$config_dir/compare"
    cp "$adapter" "$config_dir/compare/python-bugzilla-adapter.py"
    chmod 600 "$config_dir/compare/python-bugzilla-adapter.py"
    printf 'fixture attachment\n' >"$config_dir/compare/attachment.txt"
    chmod 600 "$config_dir/compare/attachment.txt"
    write_fake_bugzilla_module "$config_dir/adapter-fixture"

    "$runtime" exec "$sidecar" python -m py_compile \
        /work/compare/python-bugzilla-adapter.py
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" auth-login login \
        '{"url":"http://127.0.0.1","username":"fixture-user@test.invalid","password":"login-secret","restrict_login":true}' \
        '{"result":{"authenticated":true,"cache_written":true,"restricted":true},"transport":"REST"}'
    rm -f "$config_dir/compare/auth-login.input.json"
    # shellcheck disable=SC2016 # HOME expands in the sidecar shell.
    assert_equals 600 \
        "$("$runtime" exec "$sidecar" sh -c \
            'stat -c "%a" "$HOME/.cache/bzr-comparison/python-bugzilla-token"')" \
        "adapter token cache mode"
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" auth-cached cached_auth \
        '{"url":"http://127.0.0.1","username":"fixture-user@test.invalid"}' \
        '{"result":{"authenticated":true,"cache_used":true},"transport":"REST"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" auth-logout logout \
        '{"url":"http://127.0.0.1","username":"fixture-user@test.invalid"}' \
        '{"result":{"cache_cleared":true,"logged_out":true},"transport":"REST"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" auth-login-noop login \
        '{"url":"http://127.0.0.1","username":"fixture-user@test.invalid","password":"login-secret","restrict_login":true}' \
        '{"result":{"authenticated":true,"cache_written":true,"restricted":true},"transport":"REST"}'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" auth-logout-noop logout \
        '{"url":"http://127.0.0.1","username":"fixture-user@test.invalid"}' \
        'python-bugzilla logout left the token valid' FIXTURE_LOGOUT_NOOP=1
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" api-key-identity \
        api_key_identity \
        '{"url":"http://identity-proxy.invalid:18080","api_key":"identity-api-secret","username":"identity-user@test.invalid"}' \
        '{"result":{"authenticated":true,"identity_matched":true},"transport":"REST"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" api-key-identity-mismatch \
        api_key_identity \
        '{"url":"http://identity-proxy.invalid:18080","api_key":"identity-api-secret","username":"identity-mismatch@test.invalid"}' \
        '{"result":{"authenticated":true,"identity_matched":false},"transport":"REST"}'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        api-key-identity-extra api_key_identity \
        '{"url":"http://identity-proxy.invalid:18080","api_key":"identity-api-secret","username":"identity-user@test.invalid","extra":true}' \
        'unexpected request fields: extra'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        api-key-identity-transport api_key_identity \
        '{"url":"http://identity-proxy.invalid:18080","api_key":"identity-api-secret","username":"identity-user@test.invalid","transport":"XMLRPC"}' \
        'auth operation does not accept transport'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        api-key-identity-auth-failure api_key_identity \
        '{"url":"http://identity-proxy.invalid:18080","api_key":"rejected-api-secret","username":"identity-user@test.invalid"}' \
        'operation failed (RuntimeError)'
    printf 'dummy certificate\n' >"$config_dir/compare/client-cert.pem"
    chmod 600 "$config_dir/compare/client-cert.pem"
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" client-cert \
        client_certificate_surface \
        '{"certificate":"/work/compare/client-cert.pem"}' \
        '{"result":{"configured":true},"transport":null}'
    printf '%s\n' \
        '{"url":"http://127.0.0.1","username":"fixture-user@test.invalid","password":"login-secret","restrict_login":true}' \
        >"$config_dir/compare/public-auth.input.json"
    chmod 644 "$config_dir/compare/public-auth.input.json"
    if "$runtime" exec -e PYTHONPATH=/work/adapter-fixture "$sidecar" \
        python /work/compare/python-bugzilla-adapter.py login \
        /work/compare/public-auth.input.json /work/compare/public-auth.output.json \
        2>"$error_output"; then
        printf 'adapter accepted a public auth request file\n' >&2
        return 1
    fi
    if ! grep -Fq 'input file must not be accessible by group or others' "$error_output"; then
        printf 'public auth request rejection omitted its diagnostic\n' >&2
        return 1
    fi
    if grep -R -E 'login-secret|dummy certificate|/work/compare/client-cert.pem' \
        "$config_dir/compare"/*.output.json "$error_output"; then
        printf 'auth adapter output exposed a secret or certificate path\n' >&2
        return 1
    fi
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" create create \
        '{"api_key":"fixture-secret","params":{"product":"Widget","summary":"create"}}' \
        '{"result":{"id":101,"request":{"builder":"create","product":"Widget","summary":"create"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" query query \
        '{"api_key":"fixture-secret","params":{"short_desc":"needle"}}' \
        '{"result":[{"id":201,"request":{"builder":"query","short_desc":"needle"}}],"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" update update \
        '{"api_key":"fixture-secret","bug_id":31,"params":{"summary":"updated"}}' \
        '{"result":{"ids":[31],"update":{"builder":"update","summary":"updated"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" view view \
        '{"api_key":"fixture-secret","bug_id":32}' \
        '{"result":{"id":32,"source":"view"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" view-xmlrpc-date view \
        '{"api_key":"fixture-secret","bug_id":37}' \
        '{"result":{"id":37,"last_change_time":"20260101T00:00:00","source":"view"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" history history \
        '{"api_key":"fixture-secret","bug_id":33}' \
        '{"result":{"bugs":[{"history":[{"changes":[{"added":"new","field_name":"summary","removed":"old"}],"when":"fixture"}],"id":33}]},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" saved-search saved_search \
        '{"api_key":"fixture-secret","name":"owned-search"}' \
        '{"result":[{"id":201,"request":{"builder":"query","savedsearch":"owned-search"}}],"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" generic-create generic_fields \
        '{"api_key":"fixture-secret","action":"create","params":{"product":"Widget","summary":"generic"},"fields":{"cf_probe":"initial"}}' \
        '{"result":{"id":101,"request":{"builder":"create","cf_probe":"initial","product":"Widget","summary":"generic"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" generic-update generic_fields \
        '{"api_key":"fixture-secret","action":"update","bug_id":34,"params":{"summary":"generic-updated"},"fields":{"cf_probe":"changed"}}' \
        '{"result":{"ids":[34],"update":{"builder":"update","cf_probe":"changed","summary":"generic-updated"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" update-options update_options \
        '{"api_key":"fixture-secret","bug_id":35,"comment":"tagged comment","comment_tags":["probe"],"minor_update":true}' \
        '{"result":{"ids":[35],"update":{"builder":"update","comment":{"comment":"tagged comment"},"minor_update":true}},"transport":"REST"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" match-type match_type \
        '{"api_key":"fixture-secret","value":"needle","match_type":"equals"}' \
        '{"result":[{"id":201,"request":{"builder":"query","status_whiteboard":"needle","status_whiteboard_type":"equals"}}],"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" bug-tags bug_tags \
        '{"api_key":"fixture-secret","bug_id":36,"tag":"probe"}' \
        '{"result":{"bugs":[{"id":201,"request":{"builder":"query","tags":["probe"]}}],"update":{"add":["probe"],"ids":[36],"remove":null}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" rhbz-sub-component \
        rhbz_sub_component \
        '{"api_key":"fixture-secret","bug_id":38,"component":"Fixture Component","sub_component":"Fixture Subcomponent"}' \
        '{"result":{"ids":[38],"update":{"builder":"update","component":"Fixture Component","sub_component":"Fixture Subcomponent"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" rhbz-target-release \
        rhbz_target_release \
        '{"api_key":"fixture-secret","bug_id":38,"target_release":"Fixture Release"}' \
        '{"result":{"ids":[38],"update":{"builder":"update","target_release":"Fixture Release"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" rhbz-fixed-in \
        rhbz_fixed_in \
        '{"api_key":"fixture-secret","bug_id":38,"fixed_in":"fixture-1.0"}' \
        '{"result":{"ids":[38],"update":{"builder":"update","fixed_in":"fixture-1.0"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" rhbz-whiteboards \
        rhbz_whiteboards \
        '{"api_key":"fixture-secret","bug_id":38,"devel_whiteboard":"devel","internal_whiteboard":"internal","qa_whiteboard":"qa"}' \
        '{"result":{"ids":[38],"update":{"builder":"update","devel_whiteboard":"devel","internal_whiteboard":"internal","qa_whiteboard":"qa"}},"transport":"XMLRPC"}'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-sub-component-extra rhbz_sub_component \
        '{"api_key":"fixture-secret","bug_id":38,"component":"Fixture Component","sub_component":"Fixture Subcomponent","extra":true}' \
        'unexpected request fields: extra'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-sub-component-missing rhbz_sub_component \
        '{"api_key":"fixture-secret","bug_id":38,"component":"Fixture Component"}' \
        'missing request fields: sub_component'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-sub-component-invalid rhbz_sub_component \
        '{"api_key":"fixture-secret","bug_id":38,"component":"Fixture Component","sub_component":false}' \
        'sub_component must be a non-empty string'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-sub-component-component-missing rhbz_sub_component \
        '{"api_key":"fixture-secret","bug_id":38,"sub_component":"Fixture Subcomponent"}' \
        'missing request fields: component'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-target-release-extra rhbz_target_release \
        '{"api_key":"fixture-secret","bug_id":38,"target_release":"Fixture Release","extra":true}' \
        'unexpected request fields: extra'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-target-release-missing rhbz_target_release \
        '{"api_key":"fixture-secret","bug_id":38}' \
        'missing request fields: target_release'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-target-release-invalid rhbz_target_release \
        '{"api_key":"fixture-secret","bug_id":38,"target_release":false}' \
        'target_release must be a non-empty string'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-fixed-in-extra rhbz_fixed_in \
        '{"api_key":"fixture-secret","bug_id":38,"fixed_in":"fixture-1.0","extra":true}' \
        'unexpected request fields: extra'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-fixed-in-missing rhbz_fixed_in \
        '{"api_key":"fixture-secret","bug_id":38}' \
        'missing request fields: fixed_in'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-fixed-in-invalid rhbz_fixed_in \
        '{"api_key":"fixture-secret","bug_id":38,"fixed_in":false}' \
        'fixed_in must be a non-empty string'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-whiteboards-extra rhbz_whiteboards \
        '{"api_key":"fixture-secret","bug_id":38,"devel_whiteboard":"devel","internal_whiteboard":"internal","qa_whiteboard":"qa","extra":true}' \
        'unexpected request fields: extra'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-whiteboards-missing rhbz_whiteboards \
        '{"api_key":"fixture-secret","bug_id":38,"devel_whiteboard":"devel","internal_whiteboard":"internal"}' \
        'missing request fields: qa_whiteboard'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" \
        rhbz-whiteboards-invalid rhbz_whiteboards \
        '{"api_key":"fixture-secret","bug_id":38,"devel_whiteboard":"devel","internal_whiteboard":"internal","qa_whiteboard":false}' \
        'qa_whiteboard must be a non-empty string'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" comment-add comment_add \
        '{"api_key":"fixture-secret","transport":"REST","bug_id":41,"text":"hello","is_private":true}' \
        '{"result":{"ids":[41],"update":{"builder":"update","comment":{"comment":"hello","is_private":true}}},"transport":"REST"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" comment-list comment_list \
        '{"api_key":"fixture-secret","transport":"XMLRPC","bug_id":41}' \
        '{"result":{"bugs":{"41":{"comments":[{"id":350,"tags":[],"text":"tagged comment"}]}}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" attachment-upload attachment_upload \
        '{"api_key":"fixture-secret","transport":"REST","bug_ids":[41],"source":"/work/compare/attachment.txt","summary":"Fixture","file_name":"attachment.txt","content_type":"text/plain","comment":"uploaded","is_private":false}' \
        '{"result":{"attachment_ids":[451]},"transport":"REST"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" attachment-list attachment_list \
        '{"api_key":"fixture-secret","transport":"REST","bug_ids":[41]}' \
        '{"result":{"attachment_ids":null,"attachments":{"451":{"id":451}},"bugs":[41]},"transport":"REST"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" attachment-get attachment_get \
        '{"api_key":"fixture-secret","transport":"XMLRPC","attachment_ids":[451]}' \
        '{"result":{"attachment_ids":[451],"attachments":{"451":{"id":451}},"bugs":null},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" attachment-download attachment_download \
        '{"api_key":"fixture-secret","transport":"REST","attachment_id":451,"destination":"/work/compare/download.txt"}' \
        '{"result":{"attachment_id":451,"bytes":19},"transport":"REST"}'
    assert_equals 'fixture attachment' "$(<"$config_dir/compare/download.txt")" \
        "adapter attachment download bytes"
    assert_equals 600 \
        "$("$runtime" exec "$sidecar" stat -c '%a' /work/compare/download.txt)" \
        "adapter attachment download mode"
    mkdir -p "$config_dir/compare/cli-download"
    printf 'sentinel\n' >"$config_dir/compare/cli-download/current.txt"
    chmod 600 "$config_dir/compare/cli-download/current.txt"
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" attachment-cli-download \
        attachment_cli_download_bug \
        '{"api_key":"fixture-secret","transport":"REST","bug_id":41,"destination":"/work/compare/cli-download","ignore_obsolete":true}' \
        '{"result":{"bug_id":41,"files":["current-1.txt"]},"transport":"REST"}'
    assert_equals 'sentinel' \
        "$(<"$config_dir/compare/cli-download/current.txt")" \
        "adapter CLI attachment collision sentinel"
    assert_equals 'fixture attachment' \
        "$(<"$config_dir/compare/cli-download/current-1.txt")" \
        "adapter CLI attachment download bytes"
    assert_equals 700 \
        "$("$runtime" exec "$sidecar" stat -c '%a' /work/compare/cli-download)" \
        "adapter CLI attachment directory mode"
    assert_equals 600 \
        "$("$runtime" exec "$sidecar" stat -c '%a' /work/compare/cli-download/current-1.txt)" \
        "adapter CLI attachment file mode"
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" attachment-cli-unsafe \
        attachment_cli_download_bug \
        '{"api_key":"fixture-secret","transport":"REST","bug_id":42,"destination":"/work/compare/cli-unsafe","ignore_obsolete":true}' \
        'python-bugzilla returned an unsafe attachment name'
    if [[ -e $config_dir/compare/outside.txt ]]; then
        printf 'unsafe CLI attachment escaped its destination\n' >&2
        return 1
    fi
    ln -s cli-download "$config_dir/compare/cli-link"
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" attachment-cli-symlink \
        attachment_cli_download_bug \
        '{"api_key":"fixture-secret","transport":"REST","bug_id":41,"destination":"/work/compare/cli-link","ignore_obsolete":true}' \
        'destination path must not be a symlink'
    printf 'not a directory\n' >"$config_dir/compare/cli-file"
    chmod 600 "$config_dir/compare/cli-file"
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" attachment-cli-file \
        attachment_cli_download_bug \
        '{"api_key":"fixture-secret","transport":"REST","bug_id":41,"destination":"/work/compare/cli-file","ignore_obsolete":true}' \
        'destination must be a non-symlink directory'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" attachment-flag attachment_flag \
        '{"api_key":"fixture-secret","transport":"XMLRPC","bug_id":41,"attachment_id":451,"flag_name":"review","status":"?","requestee":"reviewer@test.invalid"}' \
        '{"result":{"attachment_id":451,"bug_id":41,"flag_name":"review","requestee":"reviewer@test.invalid","status":"?"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" user-create user_create \
        '{"api_key":"fixture-secret","email":"fixture-user@test.invalid","name":"Fixture User","password":"secret"}' \
        '{"result":{"can_login":true,"email":"fixture-user@test.invalid","groups":["editbugs"],"id":601,"name":"fixture-user@test.invalid","real_name":"Fixture User"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" user-get user_get \
        '{"api_key":"fixture-secret","email":"fixture-user@test.invalid"}' \
        '{"result":{"can_login":true,"email":"fixture-user@test.invalid","groups":["editbugs"],"id":601,"name":"fixture-user@test.invalid","real_name":"Fixture User"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" user-search user_search \
        '{"api_key":"fixture-secret","pattern":"fixture-user@test.invalid"}' \
        '{"result":[{"can_login":true,"email":"fixture-user@test.invalid","groups":["editbugs"],"id":601,"name":"fixture-user@test.invalid","real_name":"Fixture User"}],"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" user-groups user_groups \
        '{"api_key":"fixture-secret","email":"fixture-user@test.invalid","action":"add","groups":["editbugs"]}' \
        '{"result":{"action":"add","groups":["editbugs"],"user":"fixture-user@test.invalid"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" group-get group_get \
        '{"api_key":"fixture-secret","name":"editbugs","membership":true}' \
        '{"result":{"description":"Can edit bugs","id":701,"is_active":true,"members":["fixture-user@test.invalid"],"name":"editbugs"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" group-list group_list \
        '{"api_key":"fixture-secret","names":["editbugs"],"membership":true}' \
        '{"result":[{"description":"Can edit bugs","id":701,"is_active":true,"members":["fixture-user@test.invalid"],"name":"editbugs"}],"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" product-catalogue product_catalogue \
        '{"api_key":"fixture-secret","catalogue":"enterable"}' \
        '{"result":[{"id":801,"name":"enterable"}],"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" component-add component_add \
        '{"api_key":"fixture-secret","params":{"product":"Widget","name":"Core","description":"Core component","default_assignee":"admin@test.invalid"}}' \
        '{"result":{"id":901,"request":{"default_assignee":"admin@test.invalid","description":"Core component","name":"Core","product":"Widget"}},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" externalbugs-add externalbugs_add \
        '{"api_key":"fixture-secret","bug_id":41,"tracker_id":7,"external_bug_id":"EXT-1","status":"NEW","description":"created"}' \
        '{"result":{"action":"add","bug_ids":[41],"ext_description":"created","ext_status":"NEW","ext_type_id":7,"external_bug_id":"EXT-1"},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" externalbugs-update externalbugs_update \
        '{"api_key":"fixture-secret","bug_id":41,"tracker_id":7,"external_bug_id":"EXT-1","status":"ASSIGNED","description":"updated"}' \
        '{"result":{"action":"update","bug_ids":41,"ext_bz_bug_id":"EXT-1","ext_description":"updated","ext_status":"ASSIGNED","ext_type_id":7},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" externalbugs-remove externalbugs_remove \
        '{"api_key":"fixture-secret","bug_id":41,"tracker_id":7,"external_bug_id":"EXT-1"}' \
        '{"result":{"action":"remove","bug_ids":41,"ext_bz_bug_id":"EXT-1","ext_type_id":7},"transport":"XMLRPC"}'
    assert_adapter_case "$runtime" "$sidecar" "$config_dir" component-update component_update \
        '{"api_key":"fixture-secret","params":{"product":"Widget","component":"Core","description":"Updated"}}' \
        '{"result":{"action":"component-update","request":{"component":"Core","description":"Updated","product":"Widget"}},"transport":"XMLRPC"}'

    printf '%s\n' \
        '{"api_key":"fixture-secret","params":{"product":"Widget","component":"Core","initialowner":"admin@test.invalid","description":"Updated"}}' \
        >"$local_input"
    chmod 600 "$local_input"
    "$runtime" exec "$sidecar" python /work/compare/python-bugzilla-adapter.py \
        component_update_shape /work/compare/component-update-local.input.json \
        /work/compare/component-update-local.output.json
    assert_equals \
        '{"result":{"request":{"names":[{"component":"Core","product":"Widget"}],"updates":{"default_assignee":"admin@test.invalid","description":"Updated"}}},"transport":null}' \
        "$(jq -cS . "$local_output")" "adapter local component-update shape"

    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" invalid-transport \
        comment_list \
        '{"api_key":"fixture-secret","transport":"hybrid","bug_id":41}' \
        'transport must be REST or XMLRPC'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" unknown-key \
        user_get \
        '{"api_key":"fixture-secret","email":"fixture-user@test.invalid","extra":true}' \
        'unexpected request fields: extra'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" outside-attachment \
        attachment_upload \
        '{"api_key":"fixture-secret","bug_ids":[41],"source":"/work/outside.txt","summary":"Fixture","file_name":"attachment.txt","content_type":"text/plain","comment":"uploaded","is_private":false}' \
        'source path is outside the exchange directory'
    ln -s attachment.txt "$config_dir/compare/attachment-link.txt"
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" symlink-attachment \
        attachment_upload \
        '{"api_key":"fixture-secret","bug_ids":[41],"source":"/work/compare/attachment-link.txt","summary":"Fixture","file_name":"attachment.txt","content_type":"text/plain","comment":"uploaded","is_private":false}' \
        'source path must not be a symlink'
    cp "$config_dir/compare/attachment.txt" "$config_dir/compare/public-attachment.txt"
    chmod 644 "$config_dir/compare/public-attachment.txt"
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" public-attachment \
        attachment_upload \
        '{"api_key":"fixture-secret","bug_ids":[41],"source":"/work/compare/public-attachment.txt","summary":"Fixture","file_name":"attachment.txt","content_type":"text/plain","comment":"uploaded","is_private":false}' \
        'source file mode must be 0600'
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" upstream-error \
        attachment_download \
        '{"api_key":"fixture-secret","attachment_id":999,"destination":"/work/compare/upstream.txt"}' \
        'operation failed (RuntimeError)'
    printf 'sentinel\n' >"$config_dir/compare/sentinel.txt"
    ln -s sentinel.txt "$config_dir/compare/output-link.txt"
    assert_adapter_rejection "$runtime" "$sidecar" "$config_dir" output-symlink \
        attachment_download \
        '{"api_key":"fixture-secret","attachment_id":451,"destination":"/work/compare/output-link.txt"}' \
        'destination path must not be a symlink'
    assert_equals sentinel "$(<"$config_dir/compare/sentinel.txt")" \
        "adapter output symlink sentinel"

    if "$runtime" exec -e PYTHONPATH=/work/adapter-fixture -e FIXTURE_UNKNOWN_BACKEND=1 \
        "$sidecar" python /work/compare/python-bugzilla-adapter.py create \
        /work/compare/create.input.json /work/compare/unknown-backend.output.json \
        2>"$error_output"; then
        printf 'adapter accepted an unknown backend class\n' >&2
        return 1
    fi
    if ! grep -Fq 'unsupported python-bugzilla backend: _UnknownBackend' "$error_output"; then
        printf 'adapter unknown-backend rejection omitted its diagnostic\n' >&2
        return 1
    fi

    printf '%s\n' '{"api_key":"fixture-secret","bug_id":0}' >"$invalid_input"
    chmod 600 "$invalid_input"
    set +e
    "$runtime" exec -e PYTHONPATH=/work/adapter-fixture "$sidecar" \
        python /work/compare/python-bugzilla-adapter.py view \
        /work/compare/invalid-id.input.json /work/compare/invalid-id.output.json \
        2>"$error_output"
    invalid_status=$?
    set -e
    assert_equals 1 "$invalid_status" "invalid adapter ID status"
    if grep -Fq fixture-secret "$error_output"; then
        printf 'adapter error leaked the API key\n' >&2
        return 1
    fi
    if grep -Fq '/work/compare/invalid-id.input.json' "$error_output"; then
        printf 'adapter error leaked the input path\n' >&2
        return 1
    fi
    if "$runtime" exec -e PYTHONPATH=/work/adapter-fixture "$sidecar" \
        python /work/compare/python-bugzilla-adapter.py unsupported \
        /work/compare/invalid-id.input.json /work/compare/unsupported.output.json \
        2>"$error_output"; then
        printf 'adapter accepted an unsupported operation\n' >&2
        return 1
    fi
    if "$runtime" exec -e PYTHONPATH=/work/adapter-fixture "$sidecar" \
        python /work/compare/python-bugzilla-adapter.py view \
        /work/compare/invalid-id.input.json \
        2>"$error_output"; then
        printf 'adapter accepted an incomplete argument list\n' >&2
        return 1
    fi
}

run_comment_phase_fixture() (
    local phase="$PYBZ_DIR/../compare/02-comments.sh"
    local fixture_output
    local counter_file

    if [[ ! -r $phase ]] || ! declare -F resource_init >/dev/null; then
        printf 'missing resource helper or comment comparison phase\n' >&2
        return 1
    fi

    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    fixture_output=$(mktemp)
    counter_file="$COMPARE_EXCHANGE_DIR/fixture-next-id"
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"; rm -f "$fixture_output"' EXIT
    printf '100\n' >"$counter_file"
    TEST_ID_PREFIX=compare CURRENT_TEST_GROUP=02-comments BZ_VERSION=bz50
    BZ_URL=http://127.0.0.1 BZR_COMPARE_API_KEY=fixture-secret
    COMPARE_ADMIN_EMAIL=admin@test.bzr

    reset_comment_fixture() {
        PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
        SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0 RESOURCE_GAP_ELIGIBLE=0
        rm -f "$COMPARE_EXCHANGE_DIR"/fixture-comment-*.json
        printf '100\n' >"$counter_file"
        : >"$fixture_output"
    }
    comment_fixture_transport() {
        local api="$1"
        if [[ $api == xmlrpc ]]; then
            printf 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call\n'
        else
            printf 'DEBUG bzr::client::transport: API response\n'
        fi
    }
    run_bzr() {
        local args=("$@") api=rest command='' id='' text='' private=false index next
        local state
        BZR_EXIT=0
        for ((index = 0; index < ${#args[@]}; index++)); do
            next=$((index + 1))
            case ${args[index]} in
            --api) api=${args[next]} ;;
            --body) text=${args[next]} ;;
            --private) private=true ;;
            bug)
                [[ ${args[next]:-} == create ]] && command=bug-create
                ;;
            comment)
                if [[ ${args[next]:-} == add ]]; then
                    command='comment-add'
                    id=${args[index + 2]}
                elif [[ ${args[next]:-} == list ]]; then
                    command='comment-list'
                    id=${args[index + 2]}
                fi
                ;;
            config)
                [[ ${args[next]:-} == set-server ]] && command=config-set-server
                ;;
            esac
        done
        case $command in
        config-set-server)
            if [[ ${COMMENT_CONFIG_FAILURE:-0} -eq 1 ]]; then
                BZR_EXIT=1
            else
                RESOURCE_QUERY_AUTH_CONFIGURED=1
                printf '{}\n' >"$BZR_STDOUT"
            fi
            ;;
        bug-create)
            if [[ ${COMMENT_CREATE_FAILURE:-0} -eq 1 ]]; then
                printf 'controlled bug create failure\n' >"$BZR_STDERR"
                BZR_EXIT=1
            elif [[ ${COMMENT_CREATE_NONPOSITIVE_ID:-0} -eq 1 ]]; then
                printf '{"id":0}\n' >"$BZR_STDOUT"
            else
                id=$(<"$counter_file")
                printf '%s\n' "$((id + 1))" >"$counter_file"
                jq -cn --argjson id "$id" '{id:$id}' >"$BZR_STDOUT"
            fi
            ;;
        comment-add)
            state="$COMPARE_EXCHANGE_DIR/fixture-comment-${id}.json"
            jq -cn --arg text "$text" --argjson private "$private" \
                '{id:350,text:$text,is_private:$private}' >"$state"
            printf '{"id":350}\n' >"$BZR_STDOUT"
            ;;
        comment-list)
            state="$COMPARE_EXCHANGE_DIR/fixture-comment-${id}.json"
            if [[ ${RESOURCE_QUERY_AUTH_CONFIGURED:-0} -ne 1 && $api == rest && -r $state ]] &&
                jq -e '.is_private == true' "$state" >/dev/null; then
                printf '[]\n' >"$BZR_STDOUT"
            elif [[ -r $state ]]; then
                jq -s '.' "$state" >"$BZR_STDOUT"
            else
                printf '[]\n' >"$BZR_STDOUT"
            fi
            ;;
        *) return 2 ;;
        esac
        cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
        if [[ ${COMMENT_TRANSPORT_MISSING:-0} -eq 1 && $command == comment-list ]]; then
            : >"$BZR_STDERR"
        else
            comment_fixture_transport "$api" >"$BZR_STDERR"
        fi
    }
    run_pybz_adapter() {
        local operation="$1" input_name="${2##*/}" output_name="${3##*/}"
        local input="$COMPARE_EXCHANGE_DIR/$input_name"
        local output="$COMPARE_EXCHANGE_DIR/$output_name"
        local transport id state comment
        transport=$(jq -r '.transport' "$input")
        id=$(jq -r '.bug_id' "$input")
        state="$COMPARE_EXCHANGE_DIR/fixture-comment-${id}.json"
        case $operation in
        comment_add)
            jq '{id:351,text:.text,is_private:.is_private}' "$input" >"$state"
            jq -cn --arg transport "$transport" \
                '{transport:$transport,result:{ids:[351]}}' >"$output"
            ;;
        comment_list)
            if [[ ${COMMENT_MISSING_RECORD:-0} -eq 1 ]]; then
                comment='null'
            else
                comment=$(<"$state")
                if [[ ${COMMENT_PRIVACY_FLIPPED:-0} -eq 1 ]] &&
                    jq -e '.is_private == true' "$state" >/dev/null; then
                    comment=$(jq '.is_private = false' "$state")
                fi
            fi
            jq -cn --arg transport "$transport" --argjson id "$id" \
                --argjson comment "$comment" \
                '{transport:$transport,result:{bugs:{($id|tostring):
                  {comments:(if $comment == null then [] else [$comment] end)}}}}' >"$output"
            ;;
        *) return 2 ;;
        esac
        : >"$BZR_STDOUT"
        : >"$BZR_STDOUT_RAW"
        : >"$BZR_STDERR"
        BZR_EXIT=0
    }
    run_comment_control() {
        local flag="$1" slug="$2"
        reset_comment_fixture
        printf -v "$flag" 1
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset "$flag"
        if [[ $FAIL_COUNT -eq 0 ]] ||
            ! grep -Fq "[compare/02-comments/${slug}]" "$fixture_output"; then
            printf 'comment control %s unexpectedly passed\n' "$flag" >&2
            return 1
        fi
        printf 'controlled red: comments %s=1\n' "$flag"
    }

    COMMENT_CONFIG_FAILURE=1
    if resource_init; then
        printf 'resource_init accepted a failed comparison-server setup\n' >&2
        return 1
    fi
    unset COMMENT_CONFIG_FAILURE
    resource_init
    reset_comment_fixture
    # shellcheck source=tests/functional/compare/02-comments.sh
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    assert_equals 3 "$PASS_COUNT" "comment comparison pass count"
    assert_equals 0 "$FAIL_COUNT" "comment comparison fail count"
    for slug in public-comments private-comments-rest private-comments-xmlrpc; do
        if ! grep -Fq "[compare/02-comments/${slug}]" "$fixture_output"; then
            printf 'comment phase omitted stable ID: %s\n' "$slug" >&2
            return 1
        fi
    done
    run_comment_control COMMENT_MISSING_RECORD public-comments
    run_comment_control COMMENT_PRIVACY_FLIPPED private-comments-rest
    run_comment_control COMMENT_TRANSPORT_MISSING public-comments
    run_comment_control COMMENT_CREATE_FAILURE public-comments
    run_comment_control COMMENT_CREATE_NONPOSITIVE_ID public-comments
    reset_comment_fixture
    RESOURCE_QUERY_AUTH_CONFIGURED=0
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    if [[ $FAIL_COUNT -eq 0 ]] ||
        ! grep -Fq '[compare/02-comments/private-comments-rest]' "$fixture_output"; then
        printf 'comment query-auth omission unexpectedly passed\n' >&2
        return 1
    fi
    printf 'controlled red: comments query-parameter auth omitted\n'
)

run_attachment_phase_fixture() (
    local phase="$PYBZ_DIR/../compare/03-attachments.sh"
    local fixture_output
    local next_bug next_bzr_attachment next_pybz_attachment

    if [[ ! -r $phase ]]; then
        printf 'missing attachment comparison phase\n' >&2
        return 1
    fi
    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    fixture_output=$(mktemp)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"; rm -f "$fixture_output"' EXIT
    TEST_ID_PREFIX=compare CURRENT_TEST_GROUP=03-attachments BZ_VERSION=bz50
    RESOURCE_SERVER=compare-resource

    reset_attachment_fixture() {
        PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
        SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0 GAP_APPLIED=0
        RESOURCE_GAP_ELIGIBLE=0
        RESOURCE_GAP_FILE="$COMPARE_EXCHANGE_DIR/.resource-gap-eligible"
        next_bug=100 next_bzr_attachment=200 next_pybz_attachment=300
        ATTACHMENT_FIXTURE_MULTI_BZR_FIRST_ATT_ID=""
        : >"$fixture_output"
    }
    attachment_fixture_write_bzr() {
        local name="$1" payload="$2"
        printf '%s\n' "$payload" >"$COMPARE_EXCHANGE_DIR/${name}.bzr.stdout.json"
        printf '%s\n' "$payload" >"$BZR_STDOUT"
        cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
        printf 'DEBUG bzr::client::transport: API response\n' >"$BZR_STDERR"
        BZR_EXIT=0
    }
    resource_bzr() {
        local name="$1" api="$2" transport="$3" command id out summary private=false path
        local up_args upload_bug_count=0 up_idx upload_bug1 upload_bug2 upload_att1 upload_att2
        local dl_ignore_obsolete=0
        shift 3
        command="$*"
        if [[ ${ATTACHMENT_TRANSPORT_FAULT:-0} -eq 1 &&
            $name == private-xmlrpc-bzr-list ]]; then
            test_fail "controlled attachment transport failure"
            return 1
        fi
        if [[ ${ATTACHMENT_DOWNLOAD_COMMAND_FAILURE:-0} -eq 1 &&
            $name == public-bzr-download ]]; then
            test_fail "controlled attachment download command failure"
            return 1
        fi
        case $command in
        "bug create "*)
            attachment_fixture_write_bzr "$name" "{\"id\":$next_bug}"
            next_bug=$((next_bug + 1))
            ;;
        "attachment upload "*)
            up_args=("$@")
            upload_bug_count=0
            for ((up_idx = 2; up_idx < ${#up_args[@]}; up_idx++)); do
                if [[ ${up_args[up_idx]} =~ ^[0-9]+$ ]]; then
                    upload_bug_count=$((upload_bug_count + 1))
                else
                    break
                fi
            done
            if [[ $upload_bug_count -ge 2 ]]; then
                upload_bug1="${up_args[2]}"
                upload_bug2="${up_args[3]}"
                upload_att1=$next_bzr_attachment
                upload_att2=$((next_bzr_attachment + 1))
                next_bzr_attachment=$((next_bzr_attachment + 2))
                ATTACHMENT_FIXTURE_MULTI_BZR_FIRST_ATT_ID="$upload_att1"
                if [[ ${ATTACHMENT_MULTI_PARITY_FAULT:-0} -eq 1 ]]; then
                    attachment_fixture_write_bzr "$name" \
                        "$(jq -cn --argjson bug_id "$upload_bug1" \
                            --argjson attachment_id "$upload_att1" \
                            '{uploaded:[{bug_id:$bug_id,attachment_id:$attachment_id}],
                              failed:[],size:19}')"
                else
                    attachment_fixture_write_bzr "$name" \
                        "$(jq -cn --argjson b1 "$upload_bug1" --argjson a1 "$upload_att1" \
                            --argjson b2 "$upload_bug2" --argjson a2 "$upload_att2" \
                            '{uploaded:[{bug_id:$b1,attachment_id:$a1},
                              {bug_id:$b2,attachment_id:$a2}],failed:[],size:19}')"
                fi
            else
                attachment_fixture_write_bzr "$name" "{\"id\":$next_bzr_attachment}"
                next_bzr_attachment=$((next_bzr_attachment + 1))
            fi
            ;;
        "attachment list "*)
            case $name in
            public-*) summary="$ATTACHMENT_STEM public" ;;
            private-rest-*) summary="$ATTACHMENT_STEM private-rest"; private=true ;;
            private-xmlrpc-*) summary="$ATTACHMENT_STEM private-xmlrpc"; private=true ;;
            multi-bzr-list-*) summary="multi upload bzr" ;;
            esac
            id="$ATTACHMENT_BZR_ID"
            jq -cn --argjson id "$id" --arg summary "$summary" \
                --argjson private "$private" \
                '[{id:$id,file_name:"attachment-source.txt",summary:$summary,
                   content_type:"text/plain",is_private:$private,is_obsolete:false,flags:[]}]' \
                >"$COMPARE_EXCHANGE_DIR/fixture-payload.json"
            attachment_fixture_write_bzr "$name" \
                "$(<"$COMPARE_EXCHANGE_DIR/fixture-payload.json")"
            ;;
        "comment list "*)
            attachment_fixture_write_bzr "$name" \
                "[{\"text\":\"Created attachment\\n\\n$_ATTACH_PUBLIC_COMMENT\"}]"
            ;;
        "attachment view "*)
            if [[ $name == flag-* ]]; then
                jq -cn --argjson id "$ATTACHMENT_BZR_ID" \
                    '{id:$id,flags:[{name:"bzr_compare_attachment_review",status:"?"}]}' \
                    >"$COMPARE_EXCHANGE_DIR/fixture-payload.json"
                attachment_fixture_write_bzr "$name" \
                    "$(<"$COMPARE_EXCHANGE_DIR/fixture-payload.json")"
            else
                attachment_fixture_write_bzr "$name" \
                    "{\"id\":$ATTACHMENT_BZR_ID,\"is_private\":true,\"flags\":[]}"
            fi
            ;;
        "attachment download "*)
            path=''
            dl_ignore_obsolete=0
            while [[ $# -gt 0 ]]; do
                case $1 in
                --out) path="$2"; shift 2 ;;
                --ignore-obsolete) dl_ignore_obsolete=1; shift ;;
                --out-dir)
                    if [[ $dl_ignore_obsolete -eq 1 ]]; then
                        # Falls back to a synthetic ID (never $ATTACHMENT_BZR_ID,
                        # which the naming assertion below requires to be
                        # absent) when a fault prevented the multi-bug-upload
                        # arm from ever assigning the real second attachment ID
                        # — e.g. ATTACHMENT_MULTI_COMMAND_FAILURE — so that
                        # fault stays isolated to the multi-bug-upload test
                        # instead of also failing ignore-obsolete.
                        path="$2/$ATTACHMENT_BZR_BUG_ID/"
                        path+="${ATTACHMENT_FIXTURE_MULTI_BZR_FIRST_ATT_ID:-$((ATTACHMENT_BZR_ID + 1))}"
                        path+=".attachment-source.txt"
                    else
                        path="$2/$ATTACHMENT_BZR_BUG_ID/${ATTACHMENT_BZR_ID}.attachment-source.txt"
                    fi
                    shift 2
                    ;;
                *) shift ;;
                esac
            done
            mkdir -p "${path%/*}"
            cp "$ATTACHMENT_SOURCE" "$path"
            if [[ $dl_ignore_obsolete -eq 1 && ${ATTACHMENT_OBSOLETE_PARITY_FAULT:-0} -eq 1 ]]; then
                cp "$ATTACHMENT_SOURCE" "${path%/*}/${ATTACHMENT_BZR_ID}.attachment-source.txt"
            fi
            if [[ $name == public-bzr-bulk ]]; then
                jq -cn --argjson id "$ATTACHMENT_BZR_ID" --arg path "$path" \
                    '{bug_results:[{files:[{attachment_id:$id,path:$path}]}]}' \
                    >"$COMPARE_EXCHANGE_DIR/fixture-payload.json"
                attachment_fixture_write_bzr "$name" \
                    "$(<"$COMPARE_EXCHANGE_DIR/fixture-payload.json")"
            else
                attachment_fixture_write_bzr "$name" '{}'
            fi
            ;;
        "attachment update "*) attachment_fixture_write_bzr "$name" '{}' ;;
        *)
            test_fail "unhandled bzr attachment fixture command"
            return 1
            ;;
        esac
        if [[ $transport == XMLRPC ]]; then
            printf 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call\n' >"$BZR_STDERR"
        fi
    }
    resource_pybz() {
        local name="$1" operation="$2" payload="$3" transport="$4"
        local result id bug_id summary private=false destination count
        if [[ ${ATTACHMENT_MULTI_COMMAND_FAILURE:-0} -eq 1 &&
            $name == multi-pybz-upload ]] ||
            [[ ${ATTACHMENT_OBSOLETE_COMMAND_FAILURE:-0} -eq 1 &&
                $name == obsolete-pybz-download ]]; then
            test_fail "controlled attachment command failure"
            return 1
        fi
        case $operation in
        attachment_upload)
            count=$(jq '.bug_ids | length' <<<"$payload")
            if [[ $count -eq 2 ]]; then
                result='{"attachment_ids":[901,902]}'
            else
                id=$next_pybz_attachment
                next_pybz_attachment=$((next_pybz_attachment + 1))
                result="{\"attachment_ids\":[$id]}"
            fi
            ;;
        attachment_list)
            bug_id=$(jq -r '.bug_ids[0]' <<<"$payload")
            case $name in
            public-*) summary="$ATTACHMENT_STEM public" ;;
            private-rest-*) summary="$ATTACHMENT_STEM private-rest"; private=true ;;
            private-xmlrpc-*) summary="$ATTACHMENT_STEM private-xmlrpc"; private=true ;;
            obsolete-*) summary="$ATTACHMENT_STEM public" ;;
            esac
            id="$ATTACHMENT_PYBZ_ID"
            [[ ${ATTACHMENT_METADATA_FAULT:-0} -eq 1 && $name == public-* ]] && summary=wrong
            [[ ${ATTACHMENT_PRIVACY_FAULT:-0} -eq 1 && $name == private-rest-* ]] && private=false
            if [[ $name == obsolete-* ]]; then
                result="{\"bugs\":{\"$bug_id\":[{\"id\":$id,\"is_obsolete\":true}]}}"
            else
                result=$(jq -cn --arg bug_id "$bug_id" --argjson id "$id" \
                    --arg summary "$summary" --argjson private "$private" \
                    '{bugs:{($bug_id):[{id:$id,file_name:"attachment-source.txt",
                      summary:$summary,content_type:"text/plain",is_private:$private,
                      is_obsolete:false}]}}')
            fi
            ;;
        comment_list)
            bug_id=$(jq -r '.bug_id' <<<"$payload")
            summary="$_ATTACH_PUBLIC_COMMENT"
            [[ ${ATTACHMENT_COMMENT_FAULT:-0} -eq 1 ]] && summary=wrong
            result=$(jq -cn --arg bug_id "$bug_id" \
                --arg text "Created attachment"$'\n\n'"$summary" \
                '{bugs:{($bug_id):{comments:[{text:$text}]}}}')
            ;;
        attachment_download)
            id=$(jq -r '.attachment_id' <<<"$payload")
            destination="$COMPARE_EXCHANGE_DIR/$(jq -r '.destination | split("/")[-1]' \
                <<<"$payload")"
            if [[ ${ATTACHMENT_DIGEST_FAULT:-0} -eq 1 ]]; then
                printf 'wrong bytes\n' >"$destination"
            else
                cp "$ATTACHMENT_SOURCE" "$destination"
            fi
            result="{\"attachment_id\":$id,\"bytes\":1}"
            ;;
        attachment_cli_download_bug)
            result='{"bug_id":100,"files":["attachment-source.txt"]}'
            ;;
        attachment_flag) result='{}' ;;
        attachment_get)
            id=$(jq -r '.attachment_ids[0]' <<<"$payload")
            if [[ $name == flag-* ]]; then
                if [[ ${ATTACHMENT_FLAG_FAULT:-0} -eq 1 ]]; then
                    result="{\"attachments\":{\"$id\":{\"id\":$id,\"flags\":[]}}}"
                else
                    local requestee=null
                    [[ ${ATTACHMENT_FLAG_EQUALITY_FAULT:-0} -eq 1 ]] &&
                        requestee='"other@test.bzr"'
                    result=$(jq -cn --arg id "$id" \
                        --argjson requestee "$requestee" \
                        '{attachments:{($id):{id:($id|tonumber),
                          flags:[{name:"bzr_compare_attachment_review",status:"?",
                            requestee:$requestee}]}}}')
                fi
            else
                result="{\"attachments\":{\"$id\":{\"id\":$id,\"is_private\":true}}}"
            fi
            ;;
        *)
            test_fail "unhandled python-bugzilla attachment fixture operation"
            return 1
            ;;
        esac
        printf '%s\n' "$result" >"$COMPARE_EXCHANGE_DIR/${name}.pybz.result.json"
        if [[ $transport == XMLRPC ]]; then
            printf 'XMLRPC\n' >"$COMPARE_EXCHANGE_DIR/${name}.pybz.transport"
        else
            printf 'REST\n' >"$COMPARE_EXCHANGE_DIR/${name}.pybz.transport"
        fi
    }
    run_attachment_control() {
        local flag="$1" slug="$2" expected_failures="${3:-minimum}"
        reset_attachment_fixture
        printf -v "$flag" 1
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset "$flag"
        if [[ $FAIL_COUNT -eq 0 ]] ||
            [[ $expected_failures != minimum && $FAIL_COUNT -ne $expected_failures ]] ||
            ! grep -Fq "[compare/03-attachments/${slug}]" "$fixture_output"; then
            printf 'attachment control %s unexpectedly passed\n' "$flag" >&2
            return 1
        fi
        printf 'controlled red: attachments %s=1\n' "$flag"
    }

    reset_attachment_fixture
    # shellcheck source=tests/functional/compare/03-attachments.sh
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    assert_equals 7 "$PASS_COUNT" "attachment comparison pass count"
    assert_equals 0 "$FAIL_COUNT" "attachment comparison fail count"
    assert_equals 0 "$GAP_COUNT" "attachment comparison gap count"
    for slug in upload-metadata-comment download-content attachment-flags \
        private-attachments-rest private-attachments-xmlrpc multi-bug-upload ignore-obsolete; do
        if ! grep -Fq "[compare/03-attachments/${slug}]" "$fixture_output"; then
            printf 'attachment phase omitted stable ID: %s\n' "$slug" >&2
            return 1
        fi
    done
    assert_attachment_content_failures() {
        local slug
        assert_equals 3 "$FAIL_COUNT" "attachment content failure count"
        for slug in download-content private-attachments-rest private-attachments-xmlrpc; do
            if ! grep -Eq "\[compare/03-attachments/${slug}\].* \.\.\. FAIL" "$fixture_output"; then
                printf 'content fault accepted by attachment case %s\n' "$slug" >&2
                return 1
            fi
        done
    }

    run_attachment_control ATTACHMENT_METADATA_FAULT upload-metadata-comment
    run_attachment_control ATTACHMENT_COMMENT_FAULT upload-metadata-comment
    run_attachment_control ATTACHMENT_DIGEST_FAULT download-content 3
    assert_attachment_content_failures
    run_attachment_control ATTACHMENT_FLAG_FAULT attachment-flags
    run_attachment_control ATTACHMENT_FLAG_EQUALITY_FAULT attachment-flags 1
    run_attachment_control ATTACHMENT_PRIVACY_FAULT private-attachments-rest
    run_attachment_control ATTACHMENT_TRANSPORT_FAULT private-attachments-xmlrpc
    run_attachment_control ATTACHMENT_MULTI_COMMAND_FAILURE multi-bug-upload 1
    run_attachment_control ATTACHMENT_OBSOLETE_COMMAND_FAILURE ignore-obsolete 1
    run_attachment_control ATTACHMENT_MULTI_PARITY_FAULT multi-bug-upload
    run_attachment_control ATTACHMENT_OBSOLETE_PARITY_FAULT ignore-obsolete
    reset_attachment_fixture
    ATTACHMENT_DOWNLOAD_COMMAND_FAILURE=1
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    unset ATTACHMENT_DOWNLOAD_COMMAND_FAILURE
    assert_equals 1 "$FAIL_COUNT" "attachment download command failure count"
    if ! grep -Fq '[compare/03-attachments/download-content]' "$fixture_output"; then
        printf 'attachment download command failure omitted its stable ID\n' >&2
        return 1
    fi
    printf 'controlled red: attachment download command failure counted once\n'

    local checksum_bin="$COMPARE_EXCHANGE_DIR/checksum-bin"
    mkdir -p "$checksum_bin"
    printf '#!/bin/bash\nprintf "%%064d  -\\n" 0\nexit 42\n' >"$checksum_bin/sha256sum"
    cp "$checksum_bin/sha256sum" "$checksum_bin/shasum"
    chmod +x "$checksum_bin/sha256sum" "$checksum_bin/shasum"
    PATH="$checksum_bin:$PATH"
    reset_attachment_fixture
    source "$phase" >"$fixture_output" 2>"$COMPARE_EXCHANGE_DIR/checksum.err"
    _render_test_result >>"$fixture_output"
    assert_attachment_content_failures
    printf 'controlled red: checksum command failure rejects all attachment content cases\n'
)

run_attachment_seed_fixture() (
    local seed_dir

    seed_dir=$(mktemp -d)
    trap 'rm -rf "$seed_dir"' EXIT
    COMPARE_EXCHANGE_DIR="$seed_dir"
    run_bugzilla_sql_file() {
        local sql_file="$1"
        if [[ ! -r $sql_file ]] ||
            ! grep -Fq "WHERE NOT EXISTS" "$sql_file" ||
            ! grep -Fq "flaginclusions.product_id IS NULL" "$sql_file" ||
            ! grep -Fq "flaginclusions.component_id IS NULL" "$sql_file" ||
            ! grep -Fq "AS unrestricted_inclusion_count" "$sql_file"; then
            return 1
        fi
        : >"$seed_dir/sql-seen"
        case ${ATTACHMENT_SEED_MODE:-green} in
        green) printf 'flag_type_count\tunrestricted_inclusion_count\n1\t1\n' ;;
        command-failure) return 1 ;;
        bad-readback) printf 'flag_type_count\tunrestricted_inclusion_count\n0\t0\n' ;;
        restricted-only) printf 'flag_type_count\tunrestricted_inclusion_count\n1\t0\n' ;;
        esac
    }

    seed_comparison_attachment_flag_type
    if [[ ! -f $seed_dir/sql-seen ]]; then
        printf 'attachment flag seed did not invoke SQL\n' >&2
        return 1
    fi
    if [[ -e $seed_dir/attachment-flag.sql ]]; then
        printf 'attachment seed retained its SQL file\n' >&2
        return 1
    fi
    ATTACHMENT_SEED_MODE='command-failure'
    if seed_comparison_attachment_flag_type; then
        printf 'attachment seed accepted command failure\n' >&2
        return 1
    fi
    if [[ -e $seed_dir/attachment-flag.sql ]]; then
        printf 'attachment seed retained SQL after command failure\n' >&2
        return 1
    fi
    ATTACHMENT_SEED_MODE='bad-readback'
    if seed_comparison_attachment_flag_type; then
        printf 'attachment seed accepted bad readback\n' >&2
        return 1
    fi
    if [[ -e $seed_dir/attachment-flag.sql ]]; then
        printf 'attachment seed retained SQL after bad readback\n' >&2
        return 1
    fi
    ATTACHMENT_SEED_MODE='restricted-only'
    if seed_comparison_attachment_flag_type; then
        printf 'attachment seed accepted a restricted-only inclusion\n' >&2
        return 1
    fi
    if [[ -e $seed_dir/attachment-flag.sql ]]; then
        printf 'attachment seed retained SQL after restricted readback\n' >&2
        return 1
    fi
)

run_user_group_phase_fixture() (
    local phase="$PYBZ_DIR/../compare/04-users-groups.sh"
    local fixture_output

    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    fixture_output=$(mktemp)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"; rm -f "$fixture_output"' EXIT
    TEST_ID_PREFIX=compare CURRENT_TEST_GROUP=04-users-groups BZ_VERSION=bz50
    RESOURCE_SERVER=compare-resource

    reset_user_group_fixture() {
        PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
        SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0 GAP_APPLIED=0
        RESOURCE_MEMBERSHIPS="" USER_GROUP_BZR_MEMBER=0 USER_GROUP_PYBZ_MEMBER=0
        USER_GROUP_BZR_TRANSPORTS=""
        USER_GROUP_PYBZ_TRANSPORTS=""
        : >"$fixture_output"
    }
    user_group_fixture_bzr_output() {
        printf '%s\n' "$2" >"$COMPARE_EXCHANGE_DIR/${1}.bzr.stdout.json"
    }
    resource_bzr() {
        local name="$1" api="$2" expected_transport="$3" command
        USER_GROUP_BZR_TRANSPORTS+="${name}:${api}:${expected_transport}"$'\n'
        shift 3
        command="$*"
        case $name in
        user-bzr-create)
            if [[ ${USER_GROUP_BZR_USER_ID_FAULT:-0} -eq 1 ]]; then
                user_group_fixture_bzr_output "$name" '{"id":0}'
            else
                user_group_fixture_bzr_output "$name" '{"id":101}'
            fi
            ;;
        user-bzr-search)
            if [[ ${USER_GROUP_SEARCH_FAULT:-0} -eq 1 ]]; then
                user_group_fixture_bzr_output "$name" '[]'
            else
                user_group_fixture_bzr_output "$name" \
                    "[{\"name\":\"$USER_GROUP_BZR_EMAIL\",\"real_name\":\"\",\"can_login\":true,\"groups\":[]}]"
            fi
            ;;
        group-bzr-create)
            if [[ ${USER_GROUP_GROUP_ID_FAULT:-0} -eq 1 ]]; then
                user_group_fixture_bzr_output "$name" '{"id":0}'
            else
                user_group_fixture_bzr_output "$name" '{"id":301}'
            fi
            ;;
        group-bzr-view)
            user_group_fixture_bzr_output "$name" \
                "{\"name\":\"$USER_GROUP_FIXTURE\",\"description\":\"$USER_GROUP_DESCRIPTION\",\"is_active\":true}"
            ;;
        membership-bzr-add)
            USER_GROUP_BZR_MEMBER=1
            user_group_fixture_bzr_output "$name" '{}'
            ;;
        membership-bzr-remove)
            USER_GROUP_BZR_MEMBER=0
            user_group_fixture_bzr_output "$name" '{}'
            ;;
        membership-bzr-read)
            local email="$USER_GROUP_BZR_EMAIL" groups='[]'
            [[ ${USER_GROUP_NONMEMBER_FAULT:-0} -eq 1 ]] && email='substitute@test.bzr'
            [[ $USER_GROUP_BZR_MEMBER -eq 1 ]] && groups="[\"$USER_GROUP_FIXTURE\"]"
            user_group_fixture_bzr_output "$name" \
                "[{\"name\":\"$email\",\"real_name\":\"\",\"can_login\":true,\"groups\":$groups}]"
            ;;
        *)
            printf 'unhandled user/group bzr fixture command: %s\n' "$command" >&2
            return 1
            ;;
        esac
    }
    resource_pybz() {
        local name="$1" operation="$2" payload="$3" expected_transport="$4"
        local result groups='[]'
        USER_GROUP_PYBZ_TRANSPORTS+="${name}:${expected_transport}"$'\n'
        if [[ ${USER_GROUP_MEMBERSHIP_COMMAND_FAILURE:-0} -eq 1 &&
            $name == membership-pybz-remove ]]; then
            test_fail "controlled membership command failure"
            return 1
        fi
        case $name in
        user-pybz-create)
            if [[ ${USER_GROUP_PYBZ_USER_ID_FAULT:-0} -eq 1 ]]; then
                result="{\"id\":0,\"email\":\"$USER_GROUP_PYBZ_EMAIL\",\"real_name\":\"\",\"can_login\":true,\"groups\":[]}"
            else
                result="{\"id\":201,\"email\":\"$USER_GROUP_PYBZ_EMAIL\",\"real_name\":\"\",\"can_login\":true,\"groups\":[]}"
            fi
            ;;
        user-pybz-get)
            result="{\"id\":201,\"email\":\"$USER_GROUP_PYBZ_EMAIL\",\"real_name\":\"\",\"can_login\":true,\"groups\":[]}"
            ;;
        user-pybz-search)
            result="[{\"id\":201,\"email\":\"$USER_GROUP_PYBZ_EMAIL\",\"real_name\":\"\",\"can_login\":true,\"groups\":[]}]"
            ;;
        group-pybz-get)
            result="{\"name\":\"$USER_GROUP_FIXTURE\",\"description\":\"$USER_GROUP_DESCRIPTION\",\"is_active\":true}"
            ;;
        group-pybz-list)
            result="[{\"name\":\"$USER_GROUP_FIXTURE\",\"description\":\"$USER_GROUP_DESCRIPTION\",\"is_active\":true}]"
            ;;
        membership-pybz-add)
            USER_GROUP_PYBZ_MEMBER=1
            result='{}'
            ;;
        membership-pybz-remove)
            [[ ${USER_GROUP_RETAIN_FAULT:-0} -eq 1 ]] || USER_GROUP_PYBZ_MEMBER=0
            result='{}'
            ;;
        membership-pybz-read)
            [[ $USER_GROUP_PYBZ_MEMBER -eq 1 ]] && groups="[\"$USER_GROUP_FIXTURE\"]"
            result="{\"id\":201,\"email\":\"$USER_GROUP_PYBZ_EMAIL\",\"real_name\":\"\",\"can_login\":true,\"groups\":$groups}"
            ;;
        *)
            printf 'unhandled user/group python fixture operation: %s %s\n' \
                "$operation" "$payload" >&2
            return 1
            ;;
        esac
        printf '%s\n' "$result" >"$COMPARE_EXCHANGE_DIR/${name}.pybz.result.json"
    }
    run_user_group_control() {
        local flag="$1" slug="$2"
        reset_user_group_fixture
        printf -v "$flag" 1
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset "$flag"
        if [[ $FAIL_COUNT -ne 1 ]] ||
            ! grep -Fq "[compare/04-users-groups/${slug}]" "$fixture_output"; then
            printf 'user/group control %s unexpectedly passed\n' "$flag" >&2
            return 1
        fi
        printf 'controlled red: users/groups %s=1\n' "$flag"
    }

    reset_user_group_fixture
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    assert_equals 3 "$PASS_COUNT" "user/group comparison pass count"
    assert_equals 0 "$FAIL_COUNT" "user/group comparison fail count"
    assert_equals '' "$RESOURCE_MEMBERSHIPS" "user/group cleanup registry"
    if [[ $USER_GROUP_BZR_TRANSPORTS != *$'group-bzr-view:xmlrpc:XMLRPC\n'* ]]; then
        printf 'group view did not force XML-RPC transport\n' >&2
        return 1
    fi
    if [[ $USER_GROUP_PYBZ_TRANSPORTS != *$'group-pybz-get:XMLRPC\n'* ||
        $USER_GROUP_PYBZ_TRANSPORTS != *$'group-pybz-list:XMLRPC\n'* ]]; then
        printf 'python-bugzilla group reads did not force XML-RPC transport\n' >&2
        return 1
    fi
    run_user_group_control USER_GROUP_SEARCH_FAULT user-create-get-search
    run_user_group_control USER_GROUP_BZR_USER_ID_FAULT user-create-get-search
    run_user_group_control USER_GROUP_PYBZ_USER_ID_FAULT user-create-get-search
    run_user_group_control USER_GROUP_GROUP_ID_FAULT group-get-and-list
    run_user_group_control USER_GROUP_RETAIN_FAULT membership-add-remove
    run_user_group_control USER_GROUP_NONMEMBER_FAULT membership-add-remove
    run_user_group_control USER_GROUP_MEMBERSHIP_COMMAND_FAILURE membership-add-remove
)

run_membership_cleanup_fixture() (
    local calls

    calls=$(mktemp)
    trap 'rm -f "$calls"' EXIT
    RESOURCE_MEMBERSHIPS=""
    resource_membership_record first@test.bzr editbugs
    resource_membership_record second@test.bzr editbugs
    run_bzr() {
        printf '%s\n' "$*" >>"$calls"
        BZR_EXIT=${MEMBERSHIP_CLEANUP_EXIT:-0}
    }
    resource_membership_cleanup
    assert_equals 2 "$(wc -l <"$calls" | tr -d ' ')" "membership cleanup call count"
    if ! grep -Fxq -- \
        '--server compare-resource group remove-user --group editbugs --user first@test.bzr' \
        "$calls"; then
        printf 'membership cleanup omitted the first exact removal\n' >&2
        return 1
    fi
    resource_membership_record failed@test.bzr editbugs
    MEMBERSHIP_CLEANUP_EXIT=1
    if resource_membership_cleanup; then
        printf 'membership cleanup accepted a removal failure\n' >&2
        return 1
    fi
    printf 'controlled red: membership cleanup failure\n'
)

run_product_component_phase_fixture() (
    local phase="$PYBZ_DIR/../compare/05-products-components.sh"
    local fixture_output

    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    fixture_output=$(mktemp)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"; rm -f "$fixture_output"' EXIT
    TEST_ID_PREFIX=compare CURRENT_TEST_GROUP=05-products-components BZ_VERSION=bz50
    RESOURCE_SERVER=compare-resource
    COMPARE_ADMIN_EMAIL=admin@test.bzr
    RESOURCE_GAP_FILE="$COMPARE_EXCHANGE_DIR/.resource-gap-eligible"
    reset_product_fixture() {
        PASS_COUNT=0 FAIL_COUNT=0 SKIP_COUNT=0 GAP_COUNT=0
        SEEN_TEST_IDS=$'\n' TEST_RESULT_PENDING=0 GAP_APPLIED=0
        RESOURCE_GAP_ELIGIBLE=0
        rm -f "$RESOURCE_GAP_FILE"
        : >"$fixture_output"
    }
    product_fixture_bzr_output() {
        printf '%s\n' "$2" >"$COMPARE_EXCHANGE_DIR/${1}.bzr.stdout.json"
    }
    resource_bzr() {
        local name="$1"
        case $name in
        catalogue-*-bzr)
            if [[ ${PRODUCT_CATALOGUE_FAULT:-0} -eq 1 && $name == catalogue-enterable-bzr ]]; then
                product_fixture_bzr_output "$name" '[{"name":"Other"}]'
            else
                product_fixture_bzr_output "$name" '[{"name":"TestProduct"}]'
            fi
            ;;
        component-*-product) product_fixture_bzr_output "$name" '{"id":301}' ;;
        component-bzr-create)
            if [[ ${PRODUCT_BZR_COMPONENT_ID_FAULT:-0} -eq 1 ]]; then
                product_fixture_bzr_output "$name" '{"id":0}'
            else
                product_fixture_bzr_output "$name" '{"id":401}'
            fi
            ;;
        component-*-view)
            local description="$COMPONENT_DESCRIPTION"
            [[ ${PRODUCT_COMPONENT_FAULT:-0} -eq 1 && $name == component-pybz-view ]] &&
                description=wrong
            product_fixture_bzr_output "$name" \
                "{\"name\":\"$COMPONENT_NAME\",\"description\":\"$description\",\"default_assignee\":\"admin@test.bzr\",\"is_active\":true}"
            ;;
        *) return 1 ;;
        esac
    }
    resource_pybz() {
        local name="$1" operation="$2" result
        if [[ ${PRODUCT_SHAPE_COMMAND_FAILURE:-0} -eq 1 &&
            $operation == component_update_shape ]]; then
            test_fail "controlled component update shape command failure"
            return 1
        fi
        case $operation in
        product_catalogue) result='[{"name":"TestProduct"}]' ;;
        component_add)
            if [[ ${PRODUCT_PYBZ_COMPONENT_ID_FAULT:-0} -eq 1 ]]; then
                result='{"id":0}'
            else
                result='{"id":501}'
            fi
            ;;
        component_update_shape)
            if [[ ${PRODUCT_SHAPE_FAULT:-0} -eq 1 ]]; then
                result='{"request":{"names":[],"updates":{}}}'
            else
                result=$(jq -cn --arg product "$PRODUCT_PYBZ_NAME" \
                    --arg component "$COMPONENT_NAME" \
                    '{request:{names:[{product:$product,component:$component}],
                      updates:{default_assignee:"admin@test.bzr",
                        description:"updated comparison component",is_active:false}}}')
            fi
            ;;
        *) return 1 ;;
        esac
        printf '%s\n' "$result" >"$COMPARE_EXCHANGE_DIR/${name}.pybz.result.json"
    }
    run_bzr() {
        if [[ ${PRODUCT_BZR_DRY_RUN_FAULT:-0} -eq 1 ]]; then
            printf '%s\n' '{"product":"wrong","component":"wrong","changes":{}}' >"$BZR_STDOUT"
        else
            jq -cn --arg product "$PRODUCT_PYBZ_NAME" --arg component "$COMPONENT_NAME" \
                --arg owner "$COMPARE_ADMIN_EMAIL" \
                '{product:$product,component:$component,
                  changes:{description:"updated comparison component",default_assignee:$owner,
                    is_active:false}}' >"$BZR_STDOUT"
        fi
        cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
        : >"$BZR_STDERR"
        BZR_EXIT=0
    }
    run_product_control() {
        local flag="$1" slug="$2"
        reset_product_fixture
        printf -v "$flag" 1
        source "$phase" >"$fixture_output"
        _render_test_result >>"$fixture_output"
        unset "$flag"
        if [[ $FAIL_COUNT -ne 1 ]] ||
            ! grep -Fq "[compare/05-products-components/${slug}]" "$fixture_output"; then
            printf 'product/component control %s unexpectedly passed\n' "$flag" >&2
            return 1
        fi
        printf 'controlled red: products/components %s=1\n' "$flag"
    }

    reset_product_fixture
    source "$phase" >"$fixture_output"
    _render_test_result >>"$fixture_output"
    assert_equals 3 "$PASS_COUNT" "product/component comparison pass count"
    assert_equals 0 "$FAIL_COUNT" "product/component comparison fail count"
    assert_equals 0 "$GAP_COUNT" "product/component comparison gap count"
    run_product_control PRODUCT_CATALOGUE_FAULT product-catalogues
    run_product_control PRODUCT_COMPONENT_FAULT component-create
    run_product_control PRODUCT_BZR_COMPONENT_ID_FAULT component-create
    run_product_control PRODUCT_PYBZ_COMPONENT_ID_FAULT component-create
    run_product_control PRODUCT_SHAPE_FAULT component-update-redhat
    run_product_control PRODUCT_SHAPE_COMMAND_FAILURE component-update-redhat
    run_product_control PRODUCT_BZR_DRY_RUN_FAULT component-update-redhat
)

rhbz_logging_runtime() {
    case "$1 $2 $3 $4 $5 $6" in
        'exec --user root -w /var/www/html/bugzilla rhbz-fixture' | \
        'exec --user apache -w /var/www/html/bugzilla rhbz-fixture') ;;
        *) return 1 ;;
    esac
    local identity=$3
    case "$RHBZ_LOGGING_FAULT:$identity" in
        exit:root | apache-exit:apache) printf 'fixture-logging-ok\n'; return 1 ;;
        warning:root | apache-warning:apache) printf 'fixture warning\n' >&2 ;;
        output:root | apache-output:apache) return 0 ;;
    esac
    printf 'fixture-logging-ok\n'
}

assert_rhbz_logging_hint() {
    local errors="$1" fault="$2"
    if ! grep -Fq 'BZR_BZ_VERSION=rhbz make functional-build' "$errors" ||
        ! grep -Fq 'same BZR_FUNC_IMAGE' "$errors"; then
        printf 'RHBZ logging failure omitted cached-image rebuild instructions\n' >&2
        return 1
    fi
    case "$fault" in
        warning | apache-warning) grep -Fq 'fixture warning' "$errors" || return 1 ;;
    esac
    return 0
}

run_rhbz_extensions_fixture() (
    local phase="$PYBZ_DIR/../compare/rhbz/07-rhbz-smoke.sh"

    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"' EXIT
    BZ_URL=http://127.0.0.1
    TEST_ID_PREFIX=compare
    CURRENT_TEST_GROUP=07-rhbz-smoke
    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    runtime=rhbz_logging_runtime
    container=rhbz-fixture
    RHBZ_LOGGING_FAULT=none

    curl() {
        printf '%s\n' "${RHBZ_EXTENSIONS_RESPONSE}"
    }
    run_bugzilla_sql_file() {
        printf '101\n'
    }
    resource_bzr() {
        local name="$1" api="$2" expected_transport="$3"
        shift 3

        case "$name:$api:$expected_transport" in
            rhbz-component-array-rest:rest:REST | rhbz-component-array-xmlrpc:xmlrpc:XMLRPC) ;;
            rhbz-version-rest:rest:REST | rhbz-version-xmlrpc:xmlrpc:XMLRPC) ;;
            *) return 1 ;;
        esac
        case "$name" in
            rhbz-component-array-*)
                [[ $* == 'bug view 101 --fields id,component' ]] || return 1
                printf '%s\n' '{"component":["TestComponent"]}' \
                    >"$COMPARE_EXCHANGE_DIR/${name}.bzr.stdout.json"
                ;;
            rhbz-version-*)
                [[ $* == 'bug view 101 --fields id,version' ]] || return 1
                printf '%s\n' "$RHBZ_VERSION_RESPONSE" \
                    >"$COMPARE_EXCHANGE_DIR/${name}.bzr.stdout.json"
                ;;
        esac
    }

    RHBZ_EXTENSIONS_RESPONSE='{"extensions":{"ExternalBugs":{},"SubComponents":{},"RedHat":{}}}'
    RHBZ_VERSION_RESPONSE='{"version":["unspecified"]}'
    source "$phase" >/dev/null
    assert_equals 4 "$PASS_COUNT" "RHBZ extension smoke pass count"
    assert_equals 0 "$FAIL_COUNT" "RHBZ extension smoke fail count"

    if resource_bzr rhbz-version-rest rest REST bug view 101 --fields id,component; then
        printf 'RHBZ version fixture accepted the wrong field projection\n' >&2
        return 1
    fi
    printf 'controlled red: RHBZ version wrong field projection\n'

    PASS_COUNT=0
    FAIL_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_VERSION_RESPONSE='{"version":"unspecified"}'
    source "$phase" >/dev/null
    assert_equals 3 "$PASS_COUNT" "scalar RHBZ version smoke pass count"
    assert_equals 1 "$FAIL_COUNT" "scalar RHBZ version smoke fail count"
    printf 'controlled red: RHBZ version scalar response\n'
    RHBZ_VERSION_RESPONSE='{"version":["unspecified"]}'

    for missing_extension in ExternalBugs SubComponents RedHat; do
        PASS_COUNT=0
        FAIL_COUNT=0
        SEEN_TEST_IDS=$'\n'
        case "$missing_extension" in
            ExternalBugs) RHBZ_EXTENSIONS_RESPONSE='{"extensions":{"SubComponents":{},"RedHat":{}}}' ;;
            SubComponents) RHBZ_EXTENSIONS_RESPONSE='{"extensions":{"ExternalBugs":{},"RedHat":{}}}' ;;
            RedHat) RHBZ_EXTENSIONS_RESPONSE='{"extensions":{"ExternalBugs":{},"SubComponents":{}}}' ;;
        esac
        source "$phase" >/dev/null
        assert_equals 3 "$PASS_COUNT" "incomplete RHBZ extension smoke pass count"
        assert_equals 1 "$FAIL_COUNT" "incomplete RHBZ extension smoke fail count"
        printf 'controlled red: RHBZ extension smoke missing %s\n' "$missing_extension"
    done

    RHBZ_EXTENSIONS_RESPONSE='{"extensions":{"ExternalBugs":{},"SubComponents":{},"RedHat":{}}}'
    for RHBZ_LOGGING_FAULT in exit apache-exit warning apache-warning output apache-output; do
        PASS_COUNT=0 FAIL_COUNT=0
        SEEN_TEST_IDS=$'\n'
        source "$phase" >"$COMPARE_EXCHANGE_DIR/logging-control.stdout" \
            2>"$COMPARE_EXCHANGE_DIR/logging-control.stderr"
        assert_equals 3 "$PASS_COUNT" "RHBZ logging control pass count"
        assert_equals 1 "$FAIL_COUNT" "RHBZ logging control fail count"
        assert_rhbz_logging_hint "$COMPARE_EXCHANGE_DIR/logging-control.stderr" "$RHBZ_LOGGING_FAULT"
        printf 'controlled red: RHBZ logging %s\n' "$RHBZ_LOGGING_FAULT"
    done
)

run_rhbz_comparison_target_fixture() {
    local runner="$PYBZ_DIR/../run-rhbz-compare.sh"
    # shellcheck disable=SC2016 # This is the literal runner fallback contract.
    if ! grep -Fq 'export BZR_BIN="${BZR_COMPARE_BIN:-$REPO_ROOT/target/release/bzr}"' \
        "$runner" ||
        ! grep -Fq 'RHBZ comparison binary: %s' "$runner" ||
        ! grep -Fq 'RHBZ server source revision: %s' "$runner" ||
        ! grep -Fq 'RHBZ binary source revision: %s' "$runner" ||
        ! grep -Fq 'RHBZ binary SHA-256: %s' "$runner" ||
        ! grep -Fq 'CURRENT_TEST_GROUP=10-rhbz-core' "$runner" ||
        ! grep -Fq 'compare/rhbz/10-rhbz-core.sh' "$runner"; then
        printf 'RHBZ runner did not retain and identify the selected binary\n' >&2
        return 1
    fi

    local workflow="$PYBZ_DIR/../../../.github/workflows/functional-tests.yml"
    local workflow_job
    workflow_job=$(awk '
        /^  rhbz-core-comparison:/ { in_job = 1 }
        in_job && /^  [a-z].*:/ && $0 !~ /^  rhbz-core-comparison:/ { exit }
        in_job { print }
    ' "$workflow")
    if ! grep -Fq 'name: RHBZ core comparison' <<<"$workflow_job" ||
        ! grep -Fq 'run: make functional-compare-rhbz' <<<"$workflow_job" ||
        ! grep -Fq 'if: always()' <<<"$workflow_job" ||
        ! grep -Fq 'BZR_BZ_VERSION=rhbz tests/functional/setup-bugzilla.sh stop' \
            <<<"$workflow_job"; then
        printf 'dedicated RHBZ workflow job or cleanup contract is absent\n' >&2
        return 1
    fi
}

run_rhbz_core_fixture() (
    local phase="$PYBZ_DIR/../compare/rhbz/10-rhbz-core.sh"
    local entrypoint="$PYBZ_DIR/../versions/rhbz/entrypoint.sh"

    local containerfile="$PYBZ_DIR/../versions/rhbz/Containerfile"
    if ! grep -Fq 'long_query_timeout} = "60"' "$entrypoint" ||
        ! grep -Fq 'exec /usr/bin/tar "$@" --no-same-owner' "$containerfile" ||
        ! grep -Fq 'Cpanel-JSON-XS-4.42.tar.gz' "$containerfile" ||
        ! grep -Fq 'e1ac2fab1e3a6d2d998d3440c600067365bdc7dbf0c8f2b2059cbce4b4c83173' "$containerfile" ||
        ! grep -Fq 'sha256sum --check --strict' "$containerfile" ||
        ! grep -Fq 's/SET STATEMENT_TIMEOUT TO /SET max_statement_time = /' "$containerfile" ||
        ! grep -Fq 's/SET STATEMENT_TIMEOUT TO 0/SET max_statement_time = 0/' "$containerfile"; then
        printf 'RHBZ fixture must use a MariaDB-compatible core search timeout\n' >&2
        return 1
    fi

    local stock_containerfile
    for stock_containerfile in "$PYBZ_DIR"/../versions/{bz50,bz52,bz53}/Containerfile; do
        if ! grep -Fq 'Cpanel-JSON-XS-4.42.tar.gz' "$stock_containerfile" ||
            ! grep -Fq 'e1ac2fab1e3a6d2d998d3440c600067365bdc7dbf0c8f2b2059cbce4b4c83173' \
                "$stock_containerfile" ||
            ! grep -Fq 'sha256sum --check --strict' "$stock_containerfile"; then
            printf 'stock functional Containerfile lacks the verified JSON dependency\n' >&2
            return 1
        fi
    done

    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"' EXIT
    BZR_COMPARE_API_KEY=fixture-secret
    COMPARE_ADMIN_EMAIL=admin@test.bzr
    RHBZ_FIELDS_BZR_SUB_COMPONENT=fixture-sub-component
    TEST_ID_PREFIX=compare
    CURRENT_TEST_GROUP=10-rhbz-core
    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'

    resource_bzr() {
        local name="$1" api="$2" transport="$3" summary
        shift 3

        case "$name:$api:$transport" in
            rhbz-core-create:rest:REST | rhbz-core-view-rest:rest:REST | \
            rhbz-core-view-xmlrpc:xmlrpc:XMLRPC | rhbz-core-search-rest:rest:REST | \
            rhbz-core-search-xmlrpc:xmlrpc:XMLRPC | rhbz-core-update-rest:rest:REST | \
            rhbz-core-readback-rest:rest:REST | rhbz-core-readback-xmlrpc:xmlrpc:XMLRPC | \
            rhbz-core-whoami:rest:REST) ;;
            *) return 1 ;;
        esac
        if [[ ${RHBZ_CORE_FIXTURE_FAIL:-} == "$name" ]]; then
            return 1
        fi
        case "$name" in
            rhbz-core-create)
                [[ $* == *'bug create'* && $* == *'--field-json -'* ]] || return 1
                ;;
            rhbz-core-view-* | rhbz-core-readback-*)
                [[ $* == 'bug view 101 --fields id,summary' ]] || return 1
                ;;
            rhbz-core-search-*)
                [[ $* == 'bug list --id 101 --fields id,summary' ]] || return 1
                ;;
            rhbz-core-update-rest)
                [[ $* == *'bug update 101 --summary '* ]] || return 1
                ;;
            rhbz-core-whoami) [[ $* == whoami ]] || return 1 ;;
        esac
        case "$name" in
            rhbz-core-create) printf '%s\n' '{"id":101}' ;;
            rhbz-core-update-rest) printf '%s\n' '{"updated":true}' ;;
            rhbz-core-whoami) printf '%s\n' '{"login":"admin@test.bzr"}' ;;
            *)
                summary=$RHBZ_CORE_SUMMARY
                [[ $name == rhbz-core-readback-* ]] && summary=$RHBZ_CORE_UPDATED_SUMMARY
                if [[ $name == rhbz-core-search-* ]]; then
                    jq -cn --arg summary "$summary" '[{id:101,summary:$summary}]'
                else
                    jq -cn --arg summary "$summary" '{id:101,summary:$summary}'
                fi
                ;;
        esac >"$COMPARE_EXCHANGE_DIR/${name}.bzr.stdout.json"
    }

    source "$phase" >/dev/null
    assert_equals 4 "$PASS_COUNT" "RHBZ core pass count"
    assert_equals 0 "$FAIL_COUNT" "RHBZ core fail count"
    for test_id in create view-search update-readback named-identity; do
        if [[ $SEEN_TEST_IDS != *$'\ncompare/10-rhbz-core/'"$test_id"$'\n'* ]]; then
            printf 'RHBZ core fixture did not run %s\n' "$test_id" >&2
            return 1
        fi
    done

    PASS_COUNT=0
    FAIL_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_CORE_FIXTURE_FAIL=rhbz-core-search-xmlrpc
    source "$phase" >/dev/null
    unset RHBZ_CORE_FIXTURE_FAIL
    assert_equals 3 "$PASS_COUNT" "RHBZ core transport fault pass count"
    assert_equals 1 "$FAIL_COUNT" "RHBZ core transport fault fail count"
    printf 'controlled red: RHBZ core XML-RPC search failure\n'
)

run_rhbz_fields_fixture() (
    local phase="$PYBZ_DIR/../compare/rhbz/09-rhbz-fields.sh"
    local runner="$PYBZ_DIR/../run-rhbz-compare.sh"
    local entrypoint="$PYBZ_DIR/../versions/rhbz/entrypoint.sh"

    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"' EXIT
    RESOURCE_GAP_FILE="$COMPARE_EXCHANGE_DIR/resource-gap"
    BZ_URL=http://127.0.0.1
    BZR_COMPARE_API_KEY=fixture-secret
    COMPARE_ADMIN_EMAIL=admin@test.bzr
    RESOURCE_SERVER=fixture
    TEST_ID_PREFIX=compare
    CURRENT_TEST_GROUP=09-rhbz-fields
    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_FIELDS_FIXTURE_CONTROLS=$'1\n1\n4\n10\n11\n12\n13\n14'
    RHBZ_FIELDS_FIXTURE_BZR_FAIL=''
    RHBZ_FIELDS_FIXTURE_BZR_NOOP=0

    run_bugzilla_sql_file() {
        case "$1" in
            *rhbz-fields-controls.sql) printf '%s\n' "$RHBZ_FIELDS_FIXTURE_CONTROLS" ;;
            *rhbz-fields-*.sql)
                local label=${1##*rhbz-fields-}

                printf '%s\n' "${label%.sql}" >"$COMPARE_EXCHANGE_DIR/rhbz-fields-label"
                printf '101\n'
                ;;
        esac
    }
    resource_pybz() {
        local payload="$3"

        if ! jq -e '.transport == "REST"' <<<"$payload" >/dev/null; then
            printf 'RHBZ fields fixture did not request REST\n' >&2
            return 1
        fi

        RHBZ_FIELDS_FIXTURE_SUB=$(jq -r '.sub_component // empty' <<<"$payload")
        RHBZ_FIELDS_FIXTURE_RELEASE=$(jq -r '.target_release // empty' <<<"$payload")
        RHBZ_FIELDS_FIXTURE_FIXED=$(jq -r '.fixed_in // empty' <<<"$payload")
        RHBZ_FIELDS_FIXTURE_DEVEL=$(jq -r '.devel_whiteboard // empty' <<<"$payload")
        RHBZ_FIELDS_FIXTURE_INTERNAL=$(jq -r '.internal_whiteboard // empty' <<<"$payload")
        RHBZ_FIELDS_FIXTURE_QA=$(jq -r '.qa_whiteboard // empty' <<<"$payload")
    }
    curl() {
        local argument

        for argument in "$@"; do
            if [[ $argument == */rest/field/bug ]]; then
                jq -cn '{fields:[
                    {name:"rh_sub_components"},{name:"target_release"},{name:"cf_fixed_in"},
                    {name:"cf_devel_whiteboard"},{name:"cf_internal_whiteboard"},{name:"cf_qa_whiteboard"}
                ]}'
                return 0
            fi
        done
        jq -cn \
            --arg sub "${RHBZ_FIELDS_FIXTURE_SUB:-}" \
            --arg release "${RHBZ_FIELDS_FIXTURE_RELEASE:-}" \
            --arg fixed "${RHBZ_FIELDS_FIXTURE_FIXED:-}" \
            --arg devel "${RHBZ_FIELDS_FIXTURE_DEVEL:-}" \
            --arg internal "${RHBZ_FIELDS_FIXTURE_INTERNAL:-}" \
            --arg qa "${RHBZ_FIELDS_FIXTURE_QA:-}" \
            '{bugs:[{sub_components:{TestComponent:[$sub]},target_release:[$release],cf_fixed_in:$fixed,cf_devel_whiteboard:$devel,cf_internal_whiteboard:$internal,cf_qa_whiteboard:$qa}]}'
    }
    run_bzr() {
        local argument field value label json

        BZR_STDOUT="$COMPARE_EXCHANGE_DIR/bzr.stdout"
        BZR_STDOUT_RAW="$COMPARE_EXCHANGE_DIR/bzr.raw"
        BZR_STDERR="$COMPARE_EXCHANGE_DIR/bzr.stderr"
        if [[ $RHBZ_FIELDS_FIXTURE_BZR_FAIL == all ]] ||
            [[ $RHBZ_FIELDS_FIXTURE_BZR_FAIL == sub-components &&
                " $* " == *' --field-json - '* ]]; then
            BZR_EXIT=4
            : >"$BZR_STDOUT"
            : >"$BZR_STDOUT_RAW"
            printf '%s\n' "error: Bugzilla API error: The API for sub component excepts a hash (or dictionary)" >"$BZR_STDERR"
            return 0
        fi
        BZR_EXIT=0
        label=$(<"$COMPARE_EXCHANGE_DIR/rhbz-fields-label")
        if [[ " $* " == *' bug view '* ]]; then
            if [[ $label == sub-components ]]; then
                jq -cn \
                    --arg sub "${RHBZ_FIELDS_FIXTURE_SUB:-}" \
                    --arg release "$RHBZ_FIELDS_RELEASE" \
                    --arg fixed "${RHBZ_FIELDS_FIXTURE_FIXED:-}" \
                    --arg devel "${RHBZ_FIELDS_FIXTURE_DEVEL:-}" \
                    --arg internal "${RHBZ_FIELDS_FIXTURE_INTERNAL:-}" \
                    --arg qa "${RHBZ_FIELDS_FIXTURE_QA:-}" \
                    '{sub_components:{TestComponent:[$sub]},target_release:(if $release == "" then [] else [$release] end),cf_fixed_in:$fixed,cf_devel_whiteboard:$devel,cf_internal_whiteboard:$internal,cf_qa_whiteboard:$qa}' \
                    >"$BZR_STDOUT"
            else
                jq -cn \
                    --arg sub "${RHBZ_FIELDS_FIXTURE_SUB:-}" \
                    --arg release "${RHBZ_FIELDS_FIXTURE_RELEASE:-}" \
                    --arg fixed "${RHBZ_FIELDS_FIXTURE_FIXED:-}" \
                    --arg devel "${RHBZ_FIELDS_FIXTURE_DEVEL:-}" \
                    --arg internal "${RHBZ_FIELDS_FIXTURE_INTERNAL:-}" \
                    --arg qa "${RHBZ_FIELDS_FIXTURE_QA:-}" \
                    '{sub_components:{TestComponent:[$sub]},target_release:(if $release == "" then [] else [$release] end),cf_fixed_in:$fixed,cf_devel_whiteboard:$devel,cf_internal_whiteboard:$internal,cf_qa_whiteboard:$qa}' \
                    >"$BZR_STDOUT"
            fi
        else
            printf '{}\n' >"$BZR_STDOUT"
        fi
        cp "$BZR_STDOUT" "$BZR_STDOUT_RAW"
        printf 'DEBUG bzr::client::transport: API response\n' >"$BZR_STDERR"
        [[ $RHBZ_FIELDS_FIXTURE_BZR_NOOP -eq 1 ]] && return 0
        if [[ " $* " == *' --field-json - '* ]]; then
            json=$(cat)
            if ! jq -e --arg component TestComponent \
                '.rh_sub_components[$component] | type == "array" and length == 1 and all(.[]; type == "string")' \
                <<<"$json" >/dev/null || jq -e 'has("component")' <<<"$json" >/dev/null; then
                BZR_EXIT=4
                printf 'field-json input did not use rh_sub_components object\n' >"$BZR_STDERR"
                return 0
            fi
            RHBZ_FIELDS_FIXTURE_SUB=$(jq -r '.rh_sub_components.TestComponent[0]' <<<"$json")
        else
            for argument in "$@"; do
                [[ $argument == *=* ]] || continue
                field=${argument%%=*}
                value=${argument#*=}
                case "$field" in
                    target_release) RHBZ_FIELDS_FIXTURE_RELEASE="$value" ;;
                    cf_fixed_in) RHBZ_FIELDS_FIXTURE_FIXED="$value" ;;
                    cf_devel_whiteboard) RHBZ_FIELDS_FIXTURE_DEVEL="$value" ;;
                    cf_internal_whiteboard) RHBZ_FIELDS_FIXTURE_INTERNAL="$value" ;;
                    cf_qa_whiteboard) RHBZ_FIELDS_FIXTURE_QA="$value" ;;
                esac
            done
        fi
    }
    run_bzr_raw() {
        run_bzr "$@"
    }

    source "$phase" >"$COMPARE_EXCHANGE_DIR/positive-controls.out"
    if ! assert_equals 4 "$PASS_COUNT" "RHBZ fields pass count"; then
        cat "$COMPARE_EXCHANGE_DIR/positive-controls.out" >&2
        return 1
    fi
    assert_equals 0 "$FAIL_COUNT" "RHBZ fields fail count"
    assert_equals 0 "$GAP_COUNT" "RHBZ fields gap count"
    assert_equals 12 "$RHBZ_FIELDS_SUB_COMPONENT_ID" \
        "RHBZ fields primary sub-component ID"
    for test_id in sub-components target-release fixed-in whiteboards; do
        if [[ $SEEN_TEST_IDS != *$'\ncompare/09-rhbz-fields/'"$test_id"$'\n'* ]]; then
            printf 'RHBZ fields fixture did not run %s\n' "$test_id" >&2
            return 1
        fi
    done
    if ! grep -Fq "g.name IN ('admin', 'devel', 'editbugs', 'editcomponents', 'qa', 'redhat')" "$entrypoint"; then
        printf 'RHBZ entrypoint does not grant field-control groups\n' >&2
        return 1
    fi
    if ! awk '/07-rhbz-smoke/,/08-rhbz-externalbugs/' "$runner" |
        grep -F '09-rhbz-fields.sh' >/dev/null; then
        printf 'RHBZ runner does not source phase 09 between phases 07 and 08\n' >&2
        return 1
    fi

    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_FIELDS_READY=0
    RHBZ_FIELDS_FIXTURE_CONTROLS=$'1\n1\n3\n10\n11\n12\n13\n14'
    source "$phase" >"$COMPARE_EXCHANGE_DIR/missing-controls.out"
    assert_equals 4 "$FAIL_COUNT" "RHBZ fields missing-controls fail count"
    assert_equals 0 "$GAP_COUNT" "RHBZ fields missing-controls gap count"
    if ! grep -Fq 'RHBZ sub-components positive control failed' \
        "$COMPARE_EXCHANGE_DIR/missing-controls.out"; then
        printf 'RHBZ fields missing-controls diagnostic was absent\n' >&2
        return 1
    fi

    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_FIELDS_READY=0
    RHBZ_FIELDS_FIXTURE_CONTROLS=$'1\n1\n4\n10\n11\n12\n13\n14'
    RHBZ_FIELDS_FIXTURE_BZR_FAIL=sub-components
    source "$phase" >/dev/null
    assert_equals 3 "$PASS_COUNT" "RHBZ fields supported gap pass count"
    assert_equals 0 "$FAIL_COUNT" "RHBZ fields supported gap fail count"
    assert_equals 1 "$GAP_COUNT" "RHBZ fields supported gap count"

    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_FIELDS_READY=0
    RHBZ_FIELDS_FIXTURE_BZR_FAIL=all
    source "$phase" >/dev/null
    assert_equals 0 "$PASS_COUNT" "RHBZ fields unexpected-error pass count"
    assert_equals 4 "$FAIL_COUNT" "RHBZ fields unexpected-error fail count"
    assert_equals 0 "$GAP_COUNT" "RHBZ fields unexpected-error gap count"

    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_FIELDS_READY=0
    RHBZ_FIELDS_FIXTURE_BZR_FAIL=''
    RHBZ_FIELDS_FIXTURE_BZR_NOOP=1
    source "$phase" >/dev/null
    assert_equals 0 "$PASS_COUNT" "RHBZ fields no-op pass count"
    assert_equals 4 "$FAIL_COUNT" "RHBZ fields no-op fail count"
    assert_equals 0 "$GAP_COUNT" "RHBZ fields no-op gap count"
)

run_rhbz_externalbugs_fixture() (
    local phase="$PYBZ_DIR/../compare/rhbz/08-rhbz-externalbugs.sh"

    COMPARE_EXCHANGE_DIR=$(mktemp -d)
    trap 'rm -rf "$COMPARE_EXCHANGE_DIR"' EXIT
    RESOURCE_GAP_FILE="$COMPARE_EXCHANGE_DIR/resource-gap"
    BZ_URL=http://127.0.0.1
    BZR_COMPARE_API_KEY=fixture-secret
    COMPARE_ADMIN_EMAIL=admin@test.bzr
    RESOURCE_SERVER=fixture
    TEST_ID_PREFIX=compare
    CURRENT_TEST_GROUP=08-rhbz-externalbugs
    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_FIXTURE_STATE=add
    RHBZ_FIXTURE_CONTROLS=$'1\n1\n2'

    run_bugzilla_sql_file() {
        case "$1" in
            *rhbz-controls.sql) printf '%s\n' "$RHBZ_FIXTURE_CONTROLS" ;;
            *rhbz-bug.sql) printf '101\n' ;;
            *rhbz-tracker.sql) printf '7\n' ;;
        esac
    }
    resource_pybz() {
        case "$2" in
            externalbugs_add)
                RHBZ_FIXTURE_STATE=add
                RHBZ_FIXTURE_EXTERNAL=$(jq -r '.external_bug_id' <<<"$3")
                ;;
            externalbugs_update)
                RHBZ_FIXTURE_STATE=update
                RHBZ_FIXTURE_EXTERNAL=$(jq -r '.external_bug_id' <<<"$3")
                ;;
            externalbugs_remove) RHBZ_FIXTURE_STATE=remove ;;
            component_update) RHBZ_FIXTURE_STATE=component-update ;;
        esac
    }
    curl() {
        case "$RHBZ_FIXTURE_STATE" in
            add)
                jq -cn --arg external "$RHBZ_FIXTURE_EXTERNAL" \
                    '{bugs:[{external_bugs:[{ext_bz_bug_id:$external,type:{id:7},ext_status:"NEW",ext_description:"created"}]}]}'
                ;;
            update)
                jq -cn --arg external "$RHBZ_FIXTURE_EXTERNAL" \
                    '{bugs:[{external_bugs:[{ext_bz_bug_id:$external,type:{id:7},ext_status:"ASSIGNED",ext_description:"updated"}]}]}'
                ;;
            remove) printf '%s\n' '{"bugs":[{"external_bugs":[]}]}' ;;
            bzr-add) jq -cn --arg external "$RHBZ_FIXTURE_BZR_EXTERNAL" \
                '{bugs:[{external_bugs:[{ext_bz_bug_id:$external,type:{id:7},ext_status:"NEW",ext_description:"created"}]}]}' ;;
            bzr-update) jq -cn --arg external "$RHBZ_FIXTURE_BZR_EXTERNAL" \
                '{bugs:[{external_bugs:[{ext_bz_bug_id:$external,type:{id:7},ext_status:"ASSIGNED",ext_description:"updated"}]}]}' ;;
            bzr-remove) printf '%s\n' '{"bugs":[{"external_bugs":[]}]}' ;;
            component-update)
                printf '%s\n' '{"products":[{"components":[{"name":"TestComponent","description":"updated RHBZ component","is_active":false}]}]}'
                ;;
            component-update-bzr)
                printf '%s\n' '{"products":[{"components":[{"name":"TestComponent","description":"updated by bzr","is_active":true}]}]}'
                ;;
        esac
    }
    run_bzr() {
        BZR_EXIT=2
        BZR_STDOUT="$COMPARE_EXCHANGE_DIR/bzr.stdout"
        BZR_STDERR="$COMPARE_EXCHANGE_DIR/bzr.stderr"
        : >"$BZR_STDOUT"
        if [[ " $* " == *' external-bug add '* ]]; then
            BZR_EXIT=0
            RHBZ_FIXTURE_STATE=bzr-add
            RHBZ_FIXTURE_BZR_EXTERNAL=$(awk '/--external-id/{getline; print; exit}' < <(printf '%s\n' "$@"))
            printf '{}\n' >"$BZR_STDOUT"
            printf '%s\n' 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >"$BZR_STDERR"
        elif [[ " $* " == *' external-bug update '* ]]; then
            BZR_EXIT=0
            RHBZ_FIXTURE_STATE=bzr-update
            RHBZ_FIXTURE_BZR_EXTERNAL=$(awk '/--external-id/{getline; print; exit}' < <(printf '%s\n' "$@"))
            printf '{}\n' >"$BZR_STDOUT"
            printf '%s\n' 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >"$BZR_STDERR"
        elif [[ " $* " == *' external-bug remove '* ]]; then
            BZR_EXIT=0
            RHBZ_FIXTURE_STATE=bzr-remove
            RHBZ_FIXTURE_BZR_EXTERNAL=$(awk '/--external-id/{getline; print; exit}' < <(printf '%s\n' "$@"))
            printf '{}\n' >"$BZR_STDOUT"
            printf '%s\n' 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >"$BZR_STDERR"
        elif [[ " $* " == *' component update '* ]]; then
            BZR_EXIT=0
            RHBZ_FIXTURE_STATE=component-update-bzr
            printf '{}\n' >"$BZR_STDOUT"
            printf '%s\n' 'DEBUG bzr::xmlrpc::protocol::client: XML-RPC call' >"$BZR_STDERR"
        else
            printf '%s\n%s\n' "error: unrecognized subcommand 'external-bug'" \
                'Usage: bzr bug [OPTIONS] <COMMAND>' >"$BZR_STDERR"
        fi
    }

    source "$phase" >/dev/null
    assert_equals 4 "$PASS_COUNT" "RHBZ ExternalBugs pass count"
    assert_equals 0 "$FAIL_COUNT" "RHBZ ExternalBugs fail count"
    assert_equals 0 "$GAP_COUNT" "RHBZ ExternalBugs gap count"
    for test_id in add update remove component-update; do
        if [[ $SEEN_TEST_IDS != *$'\ncompare/08-rhbz-externalbugs/'"$test_id"$'\n'* ]]; then
            printf 'RHBZ ExternalBugs fixture did not run %s\n' "$test_id" >&2
            return 1
        fi
    done

    PASS_COUNT=0
    FAIL_COUNT=0
    SKIP_COUNT=0
    GAP_COUNT=0
    SEEN_TEST_IDS=$'\n'
    RHBZ_FIXTURE_CONTROLS=$'0\n0\n1'
    unset RHBZ_BUG_ID RHBZ_TRACKER_ID RHBZ_PRODUCT_ID RHBZ_COMPONENT_ID
    rm -f "$RESOURCE_GAP_FILE"
    source "$phase" >"$COMPARE_EXCHANGE_DIR/missing-controls.out"
    assert_equals 4 "$FAIL_COUNT" "RHBZ catalogue missing-controls fail count"
    assert_equals 0 "$GAP_COUNT" "RHBZ catalogue missing-controls gap count"
    if ! grep -Fq 'ExternalBugs add positive control failed' \
        "$COMPARE_EXCHANGE_DIR/missing-controls.out" ||
        grep -Fq '[compare/08-rhbz-externalbugs/add] ExternalBugs add persists a configured tracker link ... GAP' \
            "$COMPARE_EXCHANGE_DIR/missing-controls.out"; then
        printf 'RHBZ ExternalBugs missing-controls path accepted an add gap\n' >&2
        return 1
    fi
)

run_fixture_cleanup_checks() (
    local parent case_root runtime_log row label donor_owned sidecar_owned initial
    local remove_fail root_fail expected expected_calls status
    parent=$(mktemp -d)
    trap 'command rm -r -- "$parent"' EXIT
    runtime_log="$parent/runtime"
    fixture_runtime() {
        printf '%s\n' "$1" >>"$runtime_log"
        [[ $1 == rm && $2 == -f ]] || return 2
        [[ $remove_fail == 0 ]]
    }
    pybz_sidecar_stop() {
        printf 'sidecar\n' >>"$runtime_log"
        [[ $remove_fail == 0 ]]
    }
    rm() {
        if [[ ${1:-} == -rf && ${3:-} == "$case_root" && $root_fail == 1 ]]; then
            command rm "$@"
            return 7
        fi
        command rm "$@"
    }
    for row in \
        'unowned 0 0 0 0 0 0 0' \
        'primary 0 0 42 0 0 42 0' \
        'owned 1 1 0 0 0 0 2' \
        'owned-primary 1 1 42 0 0 42 2' \
        'cleanup-error 1 1 0 1 0 1 2' \
        'primary-cleanup 1 1 42 1 0 42 2' \
        'root-error 0 0 0 0 1 1 0' \
        'primary-root 0 0 42 0 1 42 0'; do
        read -r label donor_owned sidecar_owned initial remove_fail root_fail \
            expected expected_calls <<<"$row"
        case_root="$parent/$label"
        mkdir "$case_root"
        : >"$runtime_log"
        set +e
        cleanup_container_fixture fixture_runtime fixture-donor "$case_root" \
            "$donor_owned" "$sidecar_owned" "$initial"
        status=$?
        set -e
        assert_equals "$expected" "$status" "$label cleanup status"
        assert_equals "$expected_calls" "$(awk 'END { print NR }' "$runtime_log")" \
            "$label runtime calls"
        if [[ $expected_calls -ne 0 ]]; then
            assert_equals $'sidecar\nrm' "$(<"$runtime_log")" "$label owned removals"
        fi
        [[ ! -e $case_root ]]
    done
)

check_fixture_donor_receipt() {
    local parent="$1" fixture_path="$2" runtime_log="$3" row label receipt
    local create_status start_status expected expected_removals status
    local expected_id
    expected_id=$(printf '%064d' 1)
    fixture_runtime() {
        case "$1:${2:-}" in
        image:inspect) printf 'fixture-image\n' ;;
        image:rm) return 0 ;;
        run:--rm) printf '3.3.0\n' ;;
        create:--name) printf '%s\n' "$receipt"; return "$create_status" ;;
        start:*) [[ $2 == "$expected_id" ]] || return 75; return "$start_status" ;;
        rm:-f) printf '%s\n' "${*: -1}" >>"$runtime_log" ;;
        *) return 73 ;;
        esac
    }
    for row in "collision $expected_id 73 0 73 0" \
        "failed-start $expected_id 0 74 74 1" 'invalid-id invalid 0 0 1 0'; do
        read -r label receipt create_status start_status expected expected_removals <<<"$row"
        : >"$runtime_log"
        set +e
        (set -e; run_container_fixture) >"$parent/$label" 2>&1
        status=$?
        set -e
        assert_equals "$expected" "$status" "$label donor status"
        assert_equals "$expected_removals" "$(awk 'END {print NR}' "$runtime_log")" \
            "$label donor removals"
        [[ ! -e $fixture_path ]]
        if [[ $expected_removals == 1 ]]; then
            assert_equals "$expected_id" "$(<"$runtime_log")" "owned donor removal ID"
        fi
        if [[ $label == invalid-id ]]; then
            grep -Fq 'fixture donor creation returned invalid ID' "$parent/$label"
        fi
    done
}

run_fixture_staging_failure_check() (
    local parent fixture_path runtime_log marker status row operation expected
    parent=$(command mktemp -d)
    trap 'command rm -r -- "$parent"' EXIT
    fixture_path="$parent/fixture root"
    runtime_log="$parent/runtime"
    marker="$parent/injected"
    container_runtime() { printf 'fixture_runtime\n'; }
    fixture_runtime() {
        printf '%s\n' "$*" >>"$runtime_log"
        return 125
    }
    mktemp() {
        if [[ $* == '-d /tmp/bzr-pybz-fixture.XXXXXX' ]]; then
            command mkdir "$fixture_path"
            printf '%s\n' "$fixture_path"
        else
            command mktemp "$@"
        fi
    }
    cd() {
        if [[ $operation == resolve && $1 == "$fixture_path" ]]; then
            : >"$marker"; return 45
        fi
        builtin cd "$@"
    }
    mkdir() {
        if [[ $operation == mkdir && $1 == "$fixture_source_dir" ]]; then
            : >"$marker"; return 44
        fi
        command mkdir "$@"
    }
    cp() {
        if [[ $operation == copy && ${2:-} == */'fixture sources/container-env.sh' ]]; then
            assert_equals 600 "$(file_mode "$fixture_source_dir/lib.sh")" "partial copy mode"
            : >"$marker"; return 42
        fi
        command cp "$@"
    }
    chmod() {
        if [[ $operation == mode && ${2:-} == */'fixture sources/container-env.sh' ]]; then
            assert_equals 600 "$(file_mode "$fixture_source_dir/lib.sh")" "partial mode"
            : >"$marker"; return 43
        fi
        command chmod "$@"
    }
    for row in 'resolve 45' 'mkdir 44' 'copy 42' 'mode 43'; do
        read -r operation expected <<<"$row"
        : >"$runtime_log"
        command rm -f -- "$marker"
        set +e
        (set -e; run_container_fixture) >"$parent/output" 2>&1
        status=$?
        set -e
        assert_equals "$expected" "$status" "$operation source staging status"
        [[ -f $marker && ! -e $fixture_path && ! -s $runtime_log ]]
    done
    unset -f cd mkdir cp chmod
    check_fixture_donor_receipt "$parent" "$fixture_path" "$runtime_log"
)

cleanup_container_fixture() {
    local runtime="$1" donor="$2" config_dir="$3"
    local donor_owned="$4" sidecar_owned="$5" original_status="$6" cleanup_status=0

    if [[ $sidecar_owned == 1 ]] && ! pybz_sidecar_stop "$runtime"; then
        cleanup_status=1
    fi
    if [[ $donor_owned == 1 ]]; then
        "$runtime" rm -f "$donor" >/dev/null || cleanup_status=1
    fi
    if ! rm -rf -- "$config_dir" || [[ -e $config_dir ]]; then
        printf 'fixture cleanup failed for owned root %s; remove its residue before rerunning\n' \
            "$config_dir" >&2
        cleanup_status=1
    fi
    if [[ $original_status -ne 0 ]]; then
        return "$original_status"
    fi
    return "$cleanup_status"
}

pybz_fixture_source_volume() {
    local runtime="$1"
    local volume="$2:/work:ro"

    if [[ $runtime == podman ]]; then
        volume+=',z'
    fi
    printf '%s\n' "$volume"
}

run_pybz_fixture_source_volume_fixture() {
    local source_dir="$PYBZ_DIR/../fixture sources"
    local volume="$source_dir:/work:ro"

    assert_equals "$volume,z" "$(pybz_fixture_source_volume podman "$source_dir")" \
        "Podman fixture source volume"
    assert_equals "$volume" "$(pybz_fixture_source_volume docker "$source_dir")" \
        "Docker fixture source volume"
    return 0
}

run_controlled_proxy_reuse() (
    local tls_port redhat_port previous_log
    FUNC_CONFIG_DIR=$(mktemp -d)
    trap 'redhat_shape_stop || :; _tls_cleanup; rm -r "$FUNC_CONFIG_DIR"' EXIT
    unset BZR_FUNC_TLS_PORT BZR_FUNC_REDHAT_PORT
    if [[ -e $PROXY_LOG_DIR ]]; then
        printf 'Sourcing fixture helpers allocated host proxy diagnostics\n' >&2
        return 1
    fi

    tls_fixture_start 1
    redhat_shape_start 1
    python3 - "$SCRIPT_DIR" "$TLS_FIXTURE_DIR" <<'PYBUSY'
import socket
import subprocess
import sys
from pathlib import Path

scripts, tls = map(Path, sys.argv[1:])
commands = [
    ("tls-proxy.py", "127.0.0.1", "1", tls / "server.crt", tls / "server.key"),
    ("redhat-shape-proxy.py", "1"),
    ("redhat-shape-proxy.py", "1", "--drain-auth"),
]

# Linux can admit a second reuse-enabled bind before the first listen().
for listening in (False, True):
    with socket.socket() as owner:
        owner.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        if listening:
            owner.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
        owner.bind(("127.0.0.1", 0))
        if listening:
            owner.listen()
        port = str(owner.getsockname()[1])
        for script, *args in commands:
            result = subprocess.run(
                [sys.executable, scripts / script, port, *args],
                capture_output=True, text=True, timeout=5,
            )
            expected = f"port {port}: Address already in use"
            if not result.returncode or result.stdout or expected not in result.stderr:
                raise SystemExit(f"{script} {args[-1]}: expected {expected} ({listening=})")
PYBUSY
    tls_port=$TLS_PORT redhat_port=$REDHAT_SHAPE_PORT previous_log=$REDHAT_SHAPE_LOG
    redhat_shape_stop
    _tls_cleanup
    [[ -z $TLS_FIXTURE_PID && -z $REDHAT_SHAPE_PID ]] || return 1

    python3 - "$tls_port" "$redhat_port" <<'PYPROBE'
import errno
import socket
import sys

for port in sys.argv[1:]:
    with socket.socket() as probe:
        probe.settimeout(1)
        if probe.connect_ex(("127.0.0.1", int(port))) != errno.ECONNREFUSED:
            raise SystemExit(f"fixture listener {port} was not released")
PYPROBE

    local attempt
    for attempt in restart slow; do
        BZR_FUNC_TLS_PORT=$tls_port tls_fixture_start 1
        BZR_FUNC_REDHAT_PORT=$redhat_port redhat_shape_start 1 --drain-auth
        [[ $TLS_PORT == "$tls_port" && $REDHAT_SHAPE_PORT == "$redhat_port" &&
            $REDHAT_SHAPE_LOG != "$previous_log" && -f $previous_log ]] || return 1
        python3 - "$tls_port" "$redhat_port" "$TLS_CA_CERT" "$attempt" <<'PYCLOSE'
import socket
import ssl
import sys

tls, redhat, ca, attempt = sys.argv[1:]
context = ssl.create_default_context(cafile=ca)
for port, path, status in (
    (tls, "/redirect-same/rest/version", b"302"),
    (redhat, "/_bzr_drain", b"204"),
):
    with socket.create_connection(("127.0.0.1", int(port)), timeout=5) as client:
        if port == tls:
            client = context.wrap_socket(client, server_hostname="localhost")
        with client, client.makefile("rb") as response:
            client.sendall(f"GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n".encode())
            if response.readline().split()[1:2] != [status]:
                raise SystemExit(f"unexpected response for {path}")
            while (line := response.readline()) != b"\r\n":
                if not line:
                    raise SystemExit(f"truncated headers for {path}")
            if attempt == "slow" and response.read(1):
                raise SystemExit(f"unexpected body for {path}")
PYCLOSE
        redhat_shape_stop
        _tls_cleanup
    done
)

# Expire readiness only after the child has bound and reported its port.
run_controlled_proxy_rollback() (
    local name pid_variable port_variable start stop requested_port bound_pid bound_port
    FUNC_CONFIG_DIR=$(mktemp -d)
    trap 'redhat_shape_stop || :; _tls_cleanup; rm -r "$FUNC_CONFIG_DIR"' EXIT
    unset BZR_FUNC_TLS_PORT BZR_FUNC_REDHAT_PORT
    eval "$(declare -f wait_for_proxy_port | sed '1s/^wait_for_proxy_port /reported_proxy_port /')"
    expire_after_report() {
        bound_pid=$1
        reported_proxy_port "$@" && bound_port=${!3}
        return 1
    }

    for name in tls redhat; do
        if [[ $name == tls ]]; then
            pid_variable=TLS_FIXTURE_PID port_variable=TLS_PORT
            start=tls_fixture_start stop=_tls_cleanup requested_port=BZR_FUNC_TLS_PORT
        else
            pid_variable=REDHAT_SHAPE_PID port_variable=REDHAT_SHAPE_PORT
            start=redhat_shape_start stop=redhat_shape_stop requested_port=BZR_FUNC_REDHAT_PORT
        fi
        bound_pid='' bound_port=''
        eval "$(declare -f expire_after_report | sed '1s/^expire_after_report /wait_for_proxy_port /')"
        if "$start" 1 2>/dev/null; then
            printf '%s startup succeeded despite an expired readiness wait\n' "$name" >&2
            return 1
        fi
        if [[ -z $bound_port || -z $bound_pid || -n ${!pid_variable} || -n ${!port_variable} ]]; then
            printf '%s rollback kept ownership or never bound a port\n' "$name" >&2
            return 1
        fi
        if kill -0 "$bound_pid" 2>/dev/null; then
            printf '%s rollback left its child running\n' "$name" >&2
            return 1
        fi
        python3 - "$bound_port" <<'PYPROBE'
import errno
import socket
import sys

with socket.socket() as probe:
    probe.settimeout(1)
    if probe.connect_ex(("127.0.0.1", int(sys.argv[1]))) != errno.ECONNREFUSED:
        raise SystemExit(f"rolled-back listener {sys.argv[1]} was not released")
PYPROBE

        eval "$(declare -f reported_proxy_port | sed '1s/^reported_proxy_port /wait_for_proxy_port /')"
        export "$requested_port=$bound_port"
        "$start" 1
        unset "$requested_port"
        if [[ ${!port_variable} != "$bound_port" ]]; then
            printf '%s retry did not bind the released port %s\n' "$name" "$bound_port" >&2
            return 1
        fi
        # A peer owner requesting the port the retry now holds must fail unpublished.
        if (
            TLS_FIXTURE_DIR='' TLS_FIXTURE_PID='' REDHAT_SHAPE_PID=''
            trap 'redhat_shape_stop || :; _tls_cleanup' EXIT
            export "$requested_port=$bound_port"
            "$start" 1 2>/dev/null || [[ -n ${!port_variable} ]]
        ); then
            printf '%s accepted the occupied explicit port %s\n' "$name" "$bound_port" >&2
            return 1
        fi
        "$stop"
    done
)

prepare_container_directories() {
    comparison_directories "$1"
    fixture_host_dir="$BZR_HOST_CONFIG_DIR"
}

run_mount_fixture() {
    local runtime="$1" sidecar="$2" host_dir="$3"

    mkdir -p "$host_dir/bzr"
    printf 'host-only\n' >"$host_dir/bzr/config.toml"
    printf 'from-host\n' >"$FUNC_CONFIG_DIR/input"
    # shellcheck disable=SC2016 # The sidecar shell reads the exchange input.
    "$runtime" exec "$sidecar" sh -ec '
        if test -e /work/bzr/config.toml || test -e /work/host; then
            echo "host configuration visible inside /work" >&2
            exit 1
        fi
        test "$(cat /work/input)" = from-host
        printf %s exchange-proof > /work/proof'
    assert_equals host-only "$(<"$host_dir/bzr/config.toml")" "host config"
    assert_equals exchange-proof "$(<"$FUNC_CONFIG_DIR/proof")" "bind-mount bytes"
}

# Identical inputs share an image; different inputs leave it alone.
run_shared_image_fixture() (
    local runtime="$1" root image image_id other
    image=$(pybz_image_name)
    image_id=$("$runtime" image inspect --format '{{.Id}}' "$image")
    root=$(mktemp -d)
    trap 'rm -r "$root"' EXIT
    mkdir "$root/pybz"
    cp "$PYBZ_DIR/Containerfile" "$root/pybz/"
    SCRIPT_DIR="$root"
    assert_equals "$image" "$(pybz_image_name)" "image shared by identical inputs"
    printf '# different input %s\n' "${root##*/}" >>"$root/pybz/Containerfile"
    other=$(pybz_image_name)
    if [[ $other == "$image" ]]; then
        printf 'different image inputs share a tag\n' >&2
        return 1
    fi
    pybz_image_ensure "$runtime"
    "$runtime" image rm "$other" >/dev/null
    assert_equals "$image_id" "$("$runtime" image inspect --format '{{.Id}}' "$image")" \
        "image after another input was built"
)

# A container whose command cannot start stays behind in the created state, so
# the run has to own the sidecar before it creates it.
run_failed_sidecar_start_fixture() (
    local real_runtime="$1" donor="$2" sidecar status
    PYBZ_RUNTIME=''
    trap 'status=$?
        if [[ -n $PYBZ_RUNTIME ]] && ! pybz_sidecar_stop "$real_runtime"; then
            [[ $status -ne 0 ]] || status=1
        fi
        exit "$status"' EXIT
    sidecar=$(pybz_sidecar_name)
    unstartable_runtime() {
        if [[ $1 == run && $2 == -d ]]; then
            "$real_runtime" "$@" /nonexistent-command
        else
            "$real_runtime" "$@"
        fi
    }
    if pybz_sidecar_start unstartable_runtime "$donor" 2>/dev/null; then
        printf 'sidecar started with a missing command\n' >&2
        return 1
    fi
    "$real_runtime" container inspect "$sidecar" >/dev/null
    assert_equals unstartable_runtime "$PYBZ_RUNTIME" "failed sidecar ownership"
    pybz_sidecar_stop "$PYBZ_RUNTIME"
    if "$real_runtime" container inspect "$sidecar" >/dev/null 2>&1; then
        printf 'failed sidecar start left a container\n' >&2
        return 1
    fi
)

# Rebuild a throwaway server image with the real setup script and runtime.
run_replaced_image_fixture() (
    local runtime checkout image other holder root base replaced layer shared state
    runtime=$(container_runtime)
    checkout=$(bugzilla_checkout_id)
    image="localhost/bzr-func-fixture-${checkout}:latest"
    other="localhost/bzr-func-fixture-${checkout}:other"
    holder="bzr-func-fixture-${checkout}"
    pybz_image_ensure "$runtime"
    base=$(pybz_image_name)
    root=$(mktemp -d)
    replaced=""
    cleanup_replaced_image_fixture() {
        "$runtime" rm -f "$holder" >/dev/null 2>&1 || :
        "$runtime" image rm "$image" "$other" >/dev/null 2>&1 || :
        [[ -z $replaced ]] || "$runtime" image rm "$replaced" >/dev/null 2>&1 || :
        rm -r "$root"
    }
    trap cleanup_replaced_image_fixture EXIT
    mkdir -p "$root/tests/functional/versions/bz50"
    cp "$PYBZ_DIR/../setup-bugzilla.sh" "$PYBZ_DIR/../container-env.sh" "$root/tests/functional/"
    rebuild() {
        printf 'FROM %s\nRUN echo %s >/shared\nRUN echo %s >/first\nRUN echo %s >/second\n' \
            "$base" "$checkout" "$1" "$1" \
            >"$root/tests/functional/versions/bz50/Containerfile"
        BZR_BZ_VERSION=bz50 BZR_FUNC_IMAGE="$image" \
            "$root/tests/functional/setup-bugzilla.sh" build >/dev/null 2>"$root/build-log"
    }
    image_id() { "$runtime" image inspect --format '{{.Id}}' "$1" 2>/dev/null; }

    rebuild one
    replaced=$(image_id "$image")
    # Docker with the containerd image store reports no parent and lists no build layers.
    layer=$("$runtime" image inspect --format '{{.Parent}}' "$replaced" 2>/dev/null) || layer=""
    [[ -z $layer ]] || shared=$("$runtime" image inspect --format '{{.Parent}}' "$layer")
    rebuild two
    if image_id "$replaced"; then
        printf 'a rebuild left the image it replaced\n' >&2
        return 1
    fi
    if [[ -n $layer ]] && image_id "$layer"; then
        printf 'a rebuild left a build layer of the image it replaced\n' >&2
        return 1
    fi
    if [[ -n $layer ]] && ! image_id "$shared" >/dev/null; then
        printf 'a rebuild deleted a build layer that the new image uses\n' >&2
        return 1
    fi
    image_id "$base" >/dev/null

    replaced=$(image_id "$image")
    "$runtime" tag "$image" "$other"
    rebuild three
    assert_equals "$replaced" "$(image_id "$other")" "replaced image with another tag"

    replaced=$(image_id "$image")
    "$runtime" run -d --name "$holder" "$image" >/dev/null
    rebuild four
    state=$("$runtime" container inspect --format '{{.State.Running}} {{.Image}}' "$holder")
    assert_equals "true $replaced" "$state" "container on a replaced image"
)

stage_container_fixture_sources() {
    local destination="$1" file
    mkdir "$destination" || return
    for file in lib.sh container-env.sh test-ids.sh tls-proxy.py redhat-shape-proxy.py; do
        cp "$PYBZ_DIR/../$file" "$destination/$file" || return
        chmod 600 "$destination/$file" || return
    done
}

run_container_image_checks() {
    local runtime="$1" fixture_image="$2" source_dir="$3" package_version cli_version
    # shellcheck disable=SC2016 # Expansions belong to the container shell.
    local readonly_checks='
        source /work/lib.sh
        shopt -s dotglob nullglob
        assets=(/work/*)
        [[ ${#assets[@]} == 5 ]]
        for asset in lib.sh container-env.sh test-ids.sh tls-proxy.py redhat-shape-proxy.py; do
            [[ -f /work/$asset && ! -L /work/$asset ]]
        done
        if touch /work/readonly-proof 2>/dev/null; then
            printf "fixture source mount accepted a write\n" >&2
            exit 1
        fi'
    # Exercise the same records with the sidecar's Linux awk as with the host's awk.
    "$runtime" run --rm \
        --volume "$(pybz_fixture_source_volume "$runtime" "$source_dir")" \
        "$fixture_image" bash -euc "
        $readonly_checks
        $(declare -f assert_equals run_transport_observation_fixture)
        run_transport_observation_fixture
    "
    # No unrelated listeners can claim a released port in this network namespace.
    "$runtime" run --rm --network none \
        --volume "$(pybz_fixture_source_volume "$runtime" "$source_dir")" \
        "$fixture_image" bash -euc "
        source /work/lib.sh
        $(declare -f run_controlled_proxy_reuse run_controlled_proxy_rollback)
        run_controlled_proxy_reuse
        run_controlled_proxy_rollback
    "
    package_version=$("$runtime" run --rm "$fixture_image" python -c \
        'from importlib.metadata import version; print(version("python-bugzilla"))')
    assert_equals 3.3.0 "$package_version" "python-bugzilla version"
    cli_version=$("$runtime" run --rm "$fixture_image" bugzilla --version)
    if [[ $cli_version != *3.3.0* ]]; then
        printf 'bugzilla CLI did not report version 3.3.0\n' >&2
        return 1
    fi

}

create_fixture_donor() {
    local runtime="$1" name="$2" image="$3" id
    id=$("$runtime" create --name "$name" "$image") || return
    if [[ ! $id =~ ^[0-9a-f]{64}$ ]]; then
        printf 'fixture donor creation returned invalid ID; inspect %s before rerunning\n' \
            "$name" >&2
        return 1
    fi
    printf '%s\n' "$id"
}

run_container_fixture() (
    local runtime checkout_id fixture_image donor_name donor=''
    local fixture_root fixture_host_dir fixture_source_dir physical_root
    local donor_owned=0 sidecar_owned=0 fixture_status
    local sidecar
    local sidecar_id
    local collision_error
    local collision_status
    local replacement_id
    local foreign

    runtime=$(container_runtime) || {
        printf 'no container runtime available\n' >&2
        return 1
    }
    checkout_id=$(bugzilla_checkout_id)
    fixture_image=$(pybz_image_name)
    donor_name="bzr-pybz-fixture-${checkout_id}"
    fixture_root=$(mktemp -d /tmp/bzr-pybz-fixture.XXXXXX)
    trap 'fixture_status=$?
        if [[ -n $PYBZ_RUNTIME ]]; then sidecar_owned=1; fi
        cleanup_container_fixture "$runtime" "$donor" "$fixture_root" \
            "$donor_owned" "$sidecar_owned" "$fixture_status" || fixture_status=$?
        exit "$fixture_status"' EXIT
    physical_root=$(cd "$fixture_root" && pwd -P) || return
    fixture_root="$physical_root"
    fixture_source_dir="$fixture_root/fixture sources"
    stage_container_fixture_sources "$fixture_source_dir" || return
    BZ_VERSION="bz50"
    mkdir "$fixture_root/physical space"
    ln -s "$fixture_root/physical space" "$fixture_root/logical space"
    prepare_container_directories "$fixture_root/logical space"

    pybz_image_ensure "$runtime"
    run_shared_image_fixture "$runtime"
    run_container_image_checks "$runtime" "$fixture_image" "$fixture_source_dir"

    donor=$(create_fixture_donor "$runtime" "$donor_name" "$fixture_image") || return
    donor_owned=1
    "$runtime" start "$donor" >/dev/null || return
    run_failed_sidecar_start_fixture "$runtime" "$donor"
    pybz_sidecar_start "$runtime" "$donor"
    sidecar_owned=1

    sidecar=$(pybz_sidecar_name)
    sidecar_id=$("$runtime" container inspect --format '{{.Id}}' "$sidecar")
    collision_error="$fixture_root/running-sidecar.stderr"
    PYBZ_RUNTIME=''
    set +e
    pybz_sidecar_start "$runtime" "$donor" 2>"$collision_error"
    collision_status=$?
    set -e
    assert_equals 1 "$collision_status" "running sidecar collision status"
    assert_equals "$sidecar_id" \
        "$("$runtime" container inspect --format '{{.Id}}' "$sidecar")" \
        "running sidecar identity"
    assert_equals '' "$PYBZ_RUNTIME" "running sidecar ownership"
    assert_equals 1 "$sidecar_owned" "fixture ownership through collision"
    if ! grep -Fq "sidecar is already running: $sidecar" "$collision_error"; then
        printf 'running sidecar collision omitted its actionable diagnostic\n' >&2
        return 1
    fi
    "$runtime" stop "$sidecar" >/dev/null
    pybz_sidecar_start "$runtime" "$donor"
    replacement_id=$("$runtime" container inspect --format '{{.Id}}' "$sidecar")
    if [[ $replacement_id == "$sidecar_id" ]]; then
        printf 'stopped sidecar was not replaced\n' >&2
        return 1
    fi
    assert_equals true \
        "$("$runtime" container inspect --format '{{.State.Running}}' "$sidecar")" \
        "replacement sidecar running state"

    run_pybz --version
    assert_success
    run_pybz --definitely-invalid-option
    assert_failure

    run_mount_fixture "$runtime" "$sidecar" "$fixture_host_dir"
    run_adapter_fixture "$runtime" "$sidecar" "$FUNC_CONFIG_DIR"
    run_auth_request_mount_fixture "$runtime" "$sidecar" "$fixture_root"
    pybz_auth_cache_clear
    # shellcheck disable=SC2016 # HOME expands in the sidecar shell.
    "$runtime" exec "$sidecar" sh -c \
        'test ! -e "$HOME/.cache/bzr-comparison/python-bugzilla-token" &&
test ! -e "$HOME/.cache/bzr-comparison/python-bugzilla-stale-token"'
    pybz_redhat_alias_install
    "$runtime" exec "$sidecar" grep -Fq bugzilla.redhat.com /etc/hosts
    foreign=$(find "$fixture_root" ! -user "$(id -u)")
    assert_equals '' "$foreign" "host files that the caller does not own"
)

run_container_environment_fixture() (
    local root fixture_host_dir
    root=$(mktemp -d)
    trap 'rm -r "$root"' EXIT
    mkdir "$root/physical space"
    ln -s "$root/physical space" "$root/logical space"
    check_build_environment() {
        prepare_container_directories "$root/logical space"
        assert_equals "$(cd "$root/physical space" && pwd -P)/work" \
            "$FUNC_CONFIG_DIR" "physical exchange parent"
        local observed
        observed=$(
            bash -eu <<'ENV'
printf '%s|%s\n' "${XDG_CONFIG_HOME-unset}" "${BZR_CONFIG-unset}"
ENV
        )
        assert_equals "$1" "$observed" "container runtime configuration"
    }

    unset XDG_CONFIG_HOME BZR_CONFIG
    check_build_environment 'unset|unset'
    export XDG_CONFIG_HOME='' BZR_CONFIG=''
    check_build_environment '|'
    export XDG_CONFIG_HOME='/caller home' BZR_CONFIG='/caller config'
    check_build_environment '/caller home|/caller config'
)

run_container_environment_fixture
run_expected_gap_fixture
run_summary_fixture
run_product_normalization_fixture
run_sidecar_wrapper_fixture
run_transport_observation_fixture
run_lifecycle_assert_helpers_fixture
run_saved_search_seed_fixture
run_lifecycle_phase_fixture
run_api_key_identity_request_fixture
run_auth_request_files_fixture
(unset XDG_CONFIG_HOME; run_auth_config_tls_phase_fixture)
(
    caller_root=$(mktemp -d)
    trap 'rm -r "$caller_root"' EXIT
    mkdir "$caller_root/bzr"
    printf 'caller-only\n' >"$caller_root/bzr/config.toml"
    cp "$caller_root/bzr/config.toml" "$caller_root/expected"
    export XDG_CONFIG_HOME="$caller_root"
    run_auth_config_tls_phase_fixture
    cmp "$caller_root/expected" "$caller_root/bzr/config.toml"
)
run_parity_report_fixture
run_sidecar_stop_failure_fixture
run_namespace_proxy_helper_fixture
run_comparison_library_boundary_fixture
run_adapter_staging_cleanup_fixture
run_comment_phase_fixture
run_attachment_seed_fixture
run_attachment_phase_fixture
run_user_group_phase_fixture
run_membership_cleanup_fixture
run_product_component_phase_fixture
run_rhbz_extensions_fixture
run_rhbz_comparison_target_fixture
run_rhbz_core_fixture
run_rhbz_fields_fixture
run_rhbz_externalbugs_fixture
run_pybz_fixture_source_volume_fixture
run_fixture_cleanup_checks
run_fixture_staging_failure_check
run_replaced_image_fixture
run_container_fixture

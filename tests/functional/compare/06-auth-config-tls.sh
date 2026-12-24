#!/bin/bash
r11_auth_evidence_is() {
    local expected="$1" log="$2" skip="${3:-0}" line="" count=0
    while IFS= read -r line; do
        if [[ $line == *"$BZR_COMPARE_API_KEY"* ]]; then
            printf 'r11 auth evidence rejected a fixture key record\n' >&2
            return 1
        fi
        if [[ $skip -gt 0 ]]; then
            skip=$((skip - 1))
            continue
        fi
        [[ $line != auth-kind\ * ]] || {
            if [[ $line != "auth-kind $expected count=1" ]]; then
                printf 'r11 auth evidence rejected an unexpected auth marker\n' >&2
                return 1
            fi
            count=$((count + 1))
        }
    done <"$log"
    # The last read can fail at EOF after assigning an unterminated record.
    if [[ -n $line ]]; then
        printf 'r11 auth evidence rejected an incomplete final record\n' >&2
        return 1
    fi
    if [[ $count -eq 0 ]]; then
        printf 'r11 auth evidence did not include a matching auth marker\n' >&2
        return 1
    fi
}
r11_adapter_result_is() {
    local operation="$1" input="$2" output="$3" filter="$4"
    run_pybz_adapter "$operation" "/work/compare/${input##*/}" \
        "/work/compare/${output##*/}"
    [[ $BZR_EXIT -eq 0 && -r $output ]] && jq -e "$filter" "$output" >/dev/null
}
r11_expected_bzr_auth_kind() {
    case "$1" in
    bz50 | bz52) printf 'query\n' ;;
    bz53) printf 'header\n' ;;
    *) return 2 ;;
    esac
}
r11_proxy_drained() {
    local status
    status=$(curl --disable --noproxy '*' --silent --show-error --max-time 35 \
        --output /dev/null --write-out '%{http_code}' "$1/_bzr_drain") || return 1
    if [[ $status != 204 ]]; then
        printf 'r11 host proxy drain expected HTTP 204, received %s\n' "$status" >&2
        return 1
    fi
}
r11_host_api_key_evidence() {
    local url=$1 expected=$2 stage warmup_lines=""
    run_bzr config set-server r11-auth --url "$url" \
        --api-key-env BZR_COMPARE_API_KEY --email "$COMPARE_ADMIN_EMAIL"
    if [[ $BZR_EXIT -ne 0 ]]; then
        printf 'r11 host configuration failed (exit %s)\n' "$BZR_EXIT" >&2
        return 1
    fi
    for stage in warmup measured; do
        run_bzr --server r11-auth whoami
        if [[ $BZR_EXIT -ne 0 ]]; then
            printf 'r11 host %s whoami failed (exit %s)\n' "$stage" "$BZR_EXIT" >&2
            return 1
        fi
        if ! r11_proxy_drained "$url"; then
            printf 'r11 host %s drain failed\n' "$stage" >&2
            return 1
        fi
        if [[ $stage == warmup ]] && ! warmup_lines=$(wc -l <"$REDHAT_SHAPE_LOG"); then
            printf 'r11 host could not record the warmup evidence boundary\n' >&2
            return 1
        fi
    done
    r11_auth_evidence_is "$expected" "$REDHAT_SHAPE_LOG" "$warmup_lines"
}
declare -F r11_api_key_control >/dev/null || r11_api_key_control() {
    local expected request output host_ok=0 pybz_ok=0
    expected=$(r11_expected_bzr_auth_kind "$BZ_VERSION") || return 1
    BZR_FUNC_REDHAT_MODE=bearer-auth redhat_shape_start "$BZ_PORT" --drain-auth || return 1
    if r11_host_api_key_evidence "http://127.0.0.1:$REDHAT_SHAPE_PORT" "$expected"; then
        host_ok=1
    fi
    redhat_shape_stop || return 1
    pybz_proxy_start redhat 18080 >/dev/null || return 1
    request=$(pybz_write_api_key_identity_request r11-api-key \
        'http://127.0.0.1:18080' "$BZR_COMPARE_API_KEY" "$COMPARE_ADMIN_EMAIL") || return 1
    output="$COMPARE_EXCHANGE_DIR/r11-api-key.pybz.output.json"
    if r11_adapter_result_is api_key_identity "$request" "$output" \
        '.transport == "REST" and .result.authenticated and .result.identity_matched' &&
        r11_auth_evidence_is query "$COMPARE_EXCHANGE_DIR/redhat.proxy.log"; then
        pybz_ok=1
    else
        printf 'r11 API-key python-bugzilla evidence expected query; exit=%s\n' "$BZR_EXIT" >&2
    fi
    pybz_proxy_stop redhat || return 1
    [[ $host_ok -eq 1 && $pybz_ok -eq 1 ]]
}
r11_write_auth_request() (
    local operation="$1" output status
    [[ $operation =~ ^(login|cached_auth|logout)$ &&
        $COMPARE_ADMIN_EMAIL =~ ^[A-Za-z0-9@._+-]+$ &&
        $COMPARE_ADMIN_PASSWORD =~ ^[A-Za-z0-9._!+-]+$ ]] || return 2
    output=$(mktemp "$COMPARE_EXCHANGE_DIR/r11-${operation}.input.XXXXXX") || return
    trap 'status=$?
        [[ $status == 0 ]] || rm -f -- "$output"
        exit "$status"' EXIT
    case "$operation" in
    login)
        printf '{"url":"http://127.0.0.1","username":"%s","password":"%s","restrict_login":true}\n' \
            "$COMPARE_ADMIN_EMAIL" "$COMPARE_ADMIN_PASSWORD"
        ;;
    cached_auth | logout)
        printf '{"url":"http://127.0.0.1","username":"%s"}\n' "$COMPARE_ADMIN_EMAIL"
        ;;
    esac >"$output" || return
    printf '%s\n' "$output"
)

r11_auth_control() {
    local operation="$1" filter="$2" input status=0
    input=$(r11_write_auth_request "$operation") || return 1
    r11_adapter_result_is "$operation" "$input" \
        "$COMPARE_EXCHANGE_DIR/r11-${operation}.output.json" "$filter" || status=$?
    if ! rm -f -- "$input"; then
        [[ $status -ne 0 ]] || status=1
    fi
    return "$status"
}
declare -F r11_login_control >/dev/null || r11_login_control() {
    local filter

    pybz_auth_cache_clear || return 1
    filter='.transport == "REST" and '
    filter+='.result == {authenticated:true,cache_written:true,restricted:true}'
    r11_auth_control login "$filter"
}
declare -F r11_cached_control >/dev/null || r11_cached_control() {
    local input
    for input in "$COMPARE_EXCHANGE_DIR"/r11-login.input.*; do
        [[ ! -e $input ]] || return 1
    done
    r11_auth_control cached_auth \
        '.transport == "REST" and .result == {authenticated:true,cache_used:true}'
}
declare -F r11_logout_control >/dev/null || r11_logout_control() {
    r11_auth_control logout \
        '.transport == "REST" and .result == {cache_cleared:true,logged_out:true}'
}
declare -F r11_bugzillarc_control >/dev/null || r11_bugzillarc_control() {
    local aspect="$1" sidecar output="$COMPARE_EXCHANGE_DIR/r11-rc.json"
    sidecar=$(pybz_sidecar_name) || return 1
    printf '[DEFAULT]\nurl=http://system.invalid\n[127.0.0.1]\nuser=system\n' \
        >"$COMPARE_EXCHANGE_DIR/r11-system.rc"
    printf '[DEFAULT]\nurl=http://home.invalid\n[127.0.0.1]\nuser=home\n' \
        >"$COMPARE_EXCHANGE_DIR/r11-home.rc"
    printf '[DEFAULT]\nurl=http://127.0.0.1\napi_key=%s\n[127.0.0.1]\nuser=config\n' \
        "$BZR_COMPARE_API_KEY" >"$COMPARE_EXCHANGE_DIR/r11-config.rc"
    printf '%b' \
        '[fixture.invalid/rest]\nuser=substring\n' \
        >>"$COMPARE_EXCHANGE_DIR/r11-config.rc"
    chmod 600 "$COMPARE_EXCHANGE_DIR"/r11-*.rc
    # Only container root can write /etc/bugzillarc.
    "$PYBZ_RUNTIME" exec --user 0 \
        -e R11_FIXTURE_OMIT_SYSTEM_RC="${R11_FIXTURE_OMIT_SYSTEM_RC:-0}" "$sidecar" python -c '
import json
import os
import pathlib
import shutil
from bugzilla import Bugzilla
home = pathlib.Path.home()
root = pathlib.Path("/work/compare")
destinations = [
    pathlib.Path("/etc/bugzillarc"),
    home / ".bugzillarc",
    home / ".config/python-bugzilla/bugzillarc",
]
sources = [root / "r11-system.rc", root / "r11-home.rc", root / "r11-config.rc"]
for destination in destinations:
    destination.unlink(missing_ok=True)
destinations[2].parent.mkdir(parents=True, exist_ok=True)
for index, (source, destination) in enumerate(zip(sources, destinations)):
    if index or os.environ.get("R11_FIXTURE_OMIT_SYSTEM_RC") != "1":
        shutil.copyfile(source, destination)
    client = Bugzilla(None)
    print(json.dumps({"url": client.get_rcfile_default_url(),
        "precedence": client._rcfile.parse("http://127.0.0.1").get("user"),
        "substring": client._rcfile.parse("http://fixture.invalid/rest/bug").get("user")}))
' >"$output"
    case "$aspect" in
    precedence) jq -s -e 'map(.precedence) == ["system","home","config"]' "$output" >/dev/null ;;
    default) jq -s -e '.[2].url == "http://127.0.0.1"' "$output" >/dev/null ;;
    substring) jq -s -e '.[2].substring == "substring"' "$output" >/dev/null ;;
    *) return 2 ;;
    esac
}
declare -F r11_bugzillarc_import_control >/dev/null || r11_bugzillarc_import_control() {
    r11_bugzillarc_control precedence || return 1
    run_bzr_in_pybz config import-bugzillarc || return 1
    [[ $BZR_EXIT -eq 0 ]] &&
        jq -e '.imported == 1 and .unsupported_password_credentials == 1' "$BZR_STDOUT" >/dev/null
}
declare -F r11_tls_control >/dev/null || r11_tls_control() (
    local cert_dir tls_url host_ok=0 pybz_ok=0
    trap 'pybz_proxy_stop tls || :; _tls_cleanup' EXIT
    tls_fixture_start "$BZ_PORT" || return 1
    tls_url="https://127.0.0.1:${TLS_PORT}"
    run_bzr_raw --json --server-url "$tls_url" server info </dev/null
    [[ $BZR_EXIT -ne 0 ]] || return 1
    run_bzr_raw --json --server-url "$tls_url" --server-tls-insecure server info </dev/null
    [[ $BZR_EXIT -eq 0 ]] && host_ok=1
    cert_dir=${TLS_FIXTURE_DIR#"$FUNC_CONFIG_DIR"/}
    pybz_proxy_start tls 18443 "$cert_dir" >/dev/null || return 1
    run_pybz --bugzilla https://127.0.0.1:18443 info --products
    [[ $BZR_EXIT -ne 0 ]] || return 1
    run_pybz --nosslverify --bugzilla https://127.0.0.1:18443 info --products
    [[ $BZR_EXIT -eq 0 ]] && pybz_ok=1
    [[ $host_ok -eq 1 && $pybz_ok -eq 1 ]]
)
declare -F r11_certificate_control >/dev/null || r11_certificate_control() {
    local input="$COMPARE_EXCHANGE_DIR/r11-cert.input.json"
    local output="$COMPARE_EXCHANGE_DIR/r11-cert.output.json"
    printf 'comparison certificate surface\n' >"$COMPARE_EXCHANGE_DIR/r11-client-cert.pem"
    printf '{"certificate":"/work/compare/r11-client-cert.pem"}\n' >"$input"
    chmod 600 "$COMPARE_EXCHANGE_DIR/r11-client-cert.pem" "$input"
    r11_adapter_result_is client_certificate_surface "$input" "$output" \
        '.transport == null and .result.configured == true'
}
declare -F r11_bearer_control >/dev/null || r11_bearer_control() {
    local request output="$COMPARE_EXCHANGE_DIR/r11-bearer.pybz.output.json" ok=0
    pybz_redhat_alias_install || return 1
    pybz_proxy_start redhat 18082 >/dev/null || return 1
    request=$(pybz_write_api_key_identity_request r11-bearer \
        'http://bugzilla.redhat.com:18082' "$BZR_COMPARE_API_KEY" \
        "$COMPARE_ADMIN_EMAIL") || return 1
    if r11_adapter_result_is api_key_identity "$request" "$output" \
        '.transport == "REST" and .result.authenticated and .result.identity_matched' &&
        r11_auth_evidence_is bearer "$COMPARE_EXCHANGE_DIR/redhat.proxy.log"; then
        ok=1
    fi
    pybz_proxy_stop redhat || return 1
    [[ $ok -eq 1 ]] || return 1
    pybz_proxy_start redhat 18082 >/dev/null || return 1
    run_bzr_in_pybz config set-server r11-bearer \
        --url 'http://bugzilla.redhat.com:18082' \
        --api-key-env BZR_COMPARE_API_KEY --email "$COMPARE_ADMIN_EMAIL" \
        --auth-method header --api rest
    [[ $BZR_EXIT -eq 0 ]] || { pybz_proxy_stop redhat; return 1; }
    run_bzr_in_pybz --server r11-bearer whoami
    if [[ $BZR_EXIT -eq 0 ]] && r11_auth_evidence_is bearer "$COMPARE_EXCHANGE_DIR/redhat.proxy.log"; then
        ok=1
    else
        ok=0
    fi
    pybz_proxy_stop redhat || return 1
    [[ $ok -eq 1 ]]
}
# run_bzr passes --json, so clap usage errors arrive as a structured error
# envelope on stderr; match one exact line of its message, as grep -Fx would.
r11_usage_error_is() {
    [[ $BZR_EXIT -eq 2 ]] && jq --exit-status --arg expected "$1" \
        '.error.type == "usage" and .error.exit_code == 2
            and any(.error.message | split("\n")[]; . == $expected)' \
        "$BZR_STDERR" >/dev/null 2>&1
}
declare -F r11_parser_gap >/dev/null || r11_parser_gap() {
    local kind="$1" expected
    case "$kind" in
    token | bearer)
        run_bzr config set-server "r11-${kind}-gap" --url "$BZ_URL" \
            --api-key-env BZR_COMPARE_API_KEY --auth-method "$kind"
        expected="error: invalid value '$kind' for '--auth-method <AUTH_METHOD>': "
        expected+="invalid auth method '$kind': expected 'header', 'query_param', or 'query-param'"
        r11_usage_error_is "$expected"
        ;;
    login)
        run_bzr auth login
        r11_usage_error_is "error: unrecognized subcommand 'auth'"
        ;;
    certificate)
        run_bzr --server-url "$BZ_URL" --server-tls-client-cert fixture.pem server info
        r11_usage_error_is "error: unexpected argument '--server-tls-client-cert' found"
        ;;
    *) return 2 ;;
    esac
}
r11_pass_test() { if "$@"; then test_pass; else test_fail "positive control failed"; fi; }
r11_gap_test() {
    local issue="$1" gap="$2"
    shift 2
    if ! "$@"; then
        test_fail "positive control failed"
        return
    fi
    if r11_parser_gap "$gap"; then
        test_fail "controlled bzr surface is absent"
        expect_gap "$issue"
    else
        test_fail "exact bzr absence did not match"
    fi
}
r11_token_control() { r11_login_control && r11_cached_control; }
r11_bzr_token_control() {
    local config_file token
    token=$(
        curl --fail --silent --show-error \
            --get \
            --data-urlencode "login=$COMPARE_ADMIN_EMAIL" \
            --data-urlencode "password=$COMPARE_ADMIN_PASSWORD" \
            "$BZ_URL/rest/login" | jq --raw-output '.token // empty'
    ) || return 1
    [[ -n $token ]] || return 1
    config_file="$BZR_HOST_CONFIG_DIR/bzr/config.toml"
    printf '\n[servers.r11-token]\nurl = "%s"\nemail = "%s"\ntoken = "%s"\n' \
        "$BZ_URL" "$COMPARE_ADMIN_EMAIL" "$token" >>"$config_file"
    run_bzr --server r11-token whoami
    [[ $BZR_EXIT -eq 0 ]]
}
test_begin "api-key-placement" "API-key placement by server version"
r11_pass_test r11_api_key_control
test_begin "restricted-login" "restricted password login"
r11_pass_test r11_login_control
test_begin "cached-token" "cached login token reuse"
r11_pass_test r11_cached_control
test_begin "logout" "logout token invalidation"
r11_pass_test r11_logout_control
test_begin "bugzillarc-precedence" "three-file bugzillarc precedence"
r11_pass_test r11_bugzillarc_control precedence
test_begin "bugzillarc-default-url" "bugzillarc default URL"
r11_pass_test r11_bugzillarc_control default
test_begin "bugzillarc-substring-section" "bugzillarc URL-substring section"
r11_pass_test r11_bugzillarc_control substring
test_begin "nosslverify" "disable TLS verification"
r11_pass_test r11_tls_control
test_begin "token-transport-gap" "login-token request transport"
r11_pass_test r11_token_control && r11_pass_test r11_bzr_token_control
test_begin "login-command-identity" "named login supports whoami and bug my"
if r11_login_control && {
    run_bzr config set-server r11-login --url "$BZ_URL"
    [[ $BZR_EXIT -eq 0 ]] &&
        run_bzr --server r11-login auth login --email "$COMPARE_ADMIN_EMAIL" \
            --password "$COMPARE_ADMIN_PASSWORD" --restrict-login &&
        [[ $BZR_EXIT -eq 0 ]] &&
        run_bzr --server r11-login whoami &&
        [[ $BZR_EXIT -eq 0 ]] &&
        run_bzr --server r11-login bug my --limit 1 &&
        [[ $BZR_EXIT -eq 0 ]] &&
        run_bzr --server r11-login auth logout &&
        [[ $BZR_EXIT -eq 0 ]]
}; then
    test_pass
else
    test_fail "named login identity flow failed"
fi
test_begin "login-command-xmlrpc" "login and logout commands over XML-RPC"
run_bzr config set-server r11-login-xmlrpc --url "$BZ_URL"
if [[ $BZR_EXIT -eq 0 ]] &&
    run_bzr --server r11-login-xmlrpc --api xmlrpc auth login \
        --email "$COMPARE_ADMIN_EMAIL" --password "$COMPARE_ADMIN_PASSWORD" &&
    [[ $BZR_EXIT -eq 0 ]] &&
    run_bzr --server r11-login-xmlrpc --api xmlrpc auth logout &&
    [[ $BZR_EXIT -eq 0 ]]; then
    test_pass
else
    test_fail "XML-RPC auth login/logout failed"
fi
test_begin "bugzillarc-import" "bugzillarc API-key import"
r11_pass_test r11_bugzillarc_import_control
test_begin "client-certificate-surface-gap" "client certificate configuration"
r11_gap_test 677 certificate r11_certificate_control
test_begin "bearer-gap" "Red Hat Bearer API-key transport"
r11_pass_test r11_bearer_control

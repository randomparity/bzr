# 02-server-auth
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants and shared fixture inputs).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 2: Server & Auth
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 2: Server & Auth ──────────────────────────────────"

test_begin "server-info" "server info"
run_bzr server info
if assert_success && assert_json_exists '.version'; then test_pass; fi

# This runner-owned parent is cleaned on normal and early exits. Keep edited profiles
# isolated from the main fixture profiles and from phase 01's offline contract.
_UPDATE_LIVE_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/update-server-live.XXXXXX")
_UPDATE_LIVE_CONFIG="$_UPDATE_LIVE_DIR/config.toml"

test_begin "config-update-server-authenticated-read" "updated profile remains authenticated"
run_bzr --config "$_UPDATE_LIVE_CONFIG" config set-server editable --url "$BZ_URL" \
  --api-key "$API_KEY" --auth-method query_param
if assert_success; then
  run_bzr --config "$_UPDATE_LIVE_CONFIG" config update-server editable --email "$ADMIN_EMAIL"
  if assert_success; then
    run_bzr --config "$_UPDATE_LIVE_CONFIG" --server editable whoami
    if assert_success && assert_json '.auth_mode' api_key; then test_pass; fi
  fi
fi

test_begin "config-update-server-credentialless-live-read" "credentialless updated read"
run_bzr --config "$_UPDATE_LIVE_CONFIG" config set-server public --url "$BZ_URL"
if assert_success; then
  run_bzr --config "$_UPDATE_LIVE_CONFIG" config update-server public --email public@example.test
  if assert_success; then
    run_bzr --config "$_UPDATE_LIVE_CONFIG" --server public server info
    if assert_success && assert_json_exists '.version'; then test_pass; fi
  fi
fi

test_begin "server-url-login-not-printed" "server URLs with a login work and are not printed"
_LOGIN_URL="http://fixture-user:fixture-pass@${BZ_URL#http://}"
printf 'default_server = "old"\n[servers.old]\nurl = "%s"\n' "$_LOGIN_URL" \
  >"$_UPDATE_LIVE_DIR/url-login.toml"
_url_login_not_printed() {
  assert_success && assert_json_exists '.version' &&
    assert_stdout_not_contains "fixture-user" && assert_stdout_not_contains "fixture-pass" &&
    assert_stderr_not_contains "fixture-user" && assert_stderr_not_contains "fixture-pass"
}
run_bzr -vvv --config "$_UPDATE_LIVE_DIR/url-login.toml" server info
if _url_login_not_printed; then
  run_bzr -vvv --server-url "$_LOGIN_URL" server info
  if _url_login_not_printed; then test_pass; fi
fi
unset _LOGIN_URL
unset -f _url_login_not_printed

test_begin "server-url-query-not-printed" "errors and logs only mark the query of a server URL"
run_bzr -vvv --api rest --server-url "$BZ_URL/?token=fixture-query#fixture-fragment" server info
if assert_failure && assert_stderr_contains "$BZ_URL/[?][.][.][.]#[.][.][.]" &&
  assert_stdout_not_contains "fixture-" && assert_stderr_not_contains "fixture-"; then
  test_pass
fi

test_begin "server-capabilities" "server capabilities"
run_bzr server capabilities
if assert_success && assert_json_exists '.version' &&
  assert_json_exists '.max_attachment_size' &&
  assert_json_array_min_length '.api_modes' 1 &&
  assert_json_array_min_length '.status_transitions' 1 &&
  assert_json 'all(.status_transitions[]; .from != "")' 'true'; then test_pass; fi

test_begin "whoami" "whoami"
run_bzr whoami
if assert_success && assert_json_exists '.id' &&
  assert_json_exists '.server_name' &&
  assert_json '.auth_mode' 'api_key'; then test_pass; fi

# ── Field selection (issue #1467) ────────────────────────────────────
test_begin "whoami-fields" "whoami --fields and --exclude-fields keep the named keys"
run_bzr whoami --fields auth_mode,server_name,id --exclude-fields id
if assert_success && assert_json 'keys | join(",")' "auth_mode,server_name" &&
  assert_json '.auth_mode' 'api_key'; then
  run_bzr_raw --output ndjson whoami --exclude-fields server_name,auth_mode
  if assert_success && assert_ndjson_line_count 1 &&
    assert_json 'keys | join(",")' "id,login,name,real_name"; then test_pass; fi
fi

test_begin "server-capabilities-fields" "server capabilities --fields keeps nested lists whole"
run_bzr server capabilities --fields status_transitions,max_attachment_size
if assert_success && assert_json 'keys | join(",")' "max_attachment_size,status_transitions" &&
  assert_json 'all(.status_transitions[]; has("from") and has("can_change_to"))' 'true'; then
  test_pass
fi

test_begin "identity-server-fields-rejected" "whoami and server reads reject unknown and empty selections"
_SA_FIELDS_OK=1
for _SA_FIELDS_CMD in "whoami" "server info" "server capabilities"; do
  # shellcheck disable=SC2086 # each entry is a command with its verb
  run_bzr_raw --json $_SA_FIELDS_CMD --fields bogus
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' "--fields" &&
    assert_stdout_empty; }; then
    _SA_FIELDS_OK=0
    break
  fi
  # shellcheck disable=SC2086 # each entry is a command with its verb
  run_bzr_raw --json $_SA_FIELDS_CMD --exclude-fields bogus
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' "--exclude-fields"; }; then
    _SA_FIELDS_OK=0
    break
  fi
done
if [[ $_SA_FIELDS_OK -eq 1 ]]; then
  run_bzr_raw --json whoami --fields id --exclude-fields id
  if assert_exit_code 7 && assert_stdout_empty; then
    run_bzr_raw --json server info --exclude-fields version,extensions
    if assert_exit_code 7 && assert_stdout_empty; then
      run_bzr_raw --json server capabilities --fields version --exclude-fields version
      if assert_exit_code 7 && assert_stdout_empty; then test_pass; fi
    fi
  fi
fi
unset _SA_FIELDS_OK _SA_FIELDS_CMD

test_begin "identity-server-fields-table-warning" "table output ignores --fields with a warning"
run_bzr_raw --output table whoami --fields id
if assert_success && assert_stdout_contains "Auth" && assert_stderr_contains "--fields"; then
  run_bzr_raw --output table server info --fields extensions
  if assert_success && assert_stdout_contains "Bugzilla version:" &&
    assert_stderr_contains "--fields"; then
    run_bzr_raw --output table server capabilities --fields version
    if assert_success && assert_stdout_contains "Status transitions" &&
      assert_stderr_contains "--fields"; then test_pass; fi
  fi
fi

# First network use of the `auto` server, which is what runs auth detection --
# keep this case ahead of `server-auto-whoami`. `config set-server` does no
# network I/O, so detection has not run before this point. The valid_login
# fallback asserted on here is only reached when rest/whoami is unavailable;
# bz53 is built from bugzilla/bugzilla master, which serves whoami, so
# detect_auth_method returns before the code under test runs.
test_begin "auto-server-probe-matches-anonymous-response" "header-auth probe compares the anonymous response, then keeps query-param"
case "$BZ_VERSION" in
bz53)
  test_skip "rest/whoami short-circuits the valid_login fallback on $BZ_VERSION"
  ;;
*)
  _SA_PROBE_FAIL=""
  RUST_LOG=bzr=debug run_bzr --server auto whoami
  if [[ $BZR_EXIT -ne 0 ]]; then
    _SA_PROBE_FAIL="detection command exited $BZR_EXIT"
  elif ! grep -q "matched the anonymous response" "$BZR_STDERR"; then
    _SA_PROBE_FAIL="header-auth probe did not report comparing the anonymous response"
  else
    run_bzr config show
    if [[ $BZR_EXIT -ne 0 ]]; then
      _SA_PROBE_FAIL="config show exited $BZR_EXIT"
    elif ! jq -e '.servers.auto.auth_method == "query_param"' "$BZR_STDOUT" >/dev/null; then
      _SA_PROBE_FAIL="auto server did not persist query_param auth"
    fi
  fi
  if [[ -z $_SA_PROBE_FAIL ]]; then test_pass; else test_fail "$_SA_PROBE_FAIL"; fi
  unset _SA_PROBE_FAIL
  ;;
esac

test_begin "server-auto-whoami" "--server auto whoami"
run_bzr_raw --json --server auto whoami
if assert_success && assert_json_exists '.id'; then test_pass; fi

test_begin "named-login-old-server-identity" "named login supports whoami and bug my on 5.0/5.2"
case "$BZ_VERSION" in
bz50 | bz52)
  _SA_LOGIN_IDENTITY_FAIL=""
  run_bzr config set-server login-identity --url "$BZ_URL"
  if [[ $BZR_EXIT -ne 0 ]]; then
    _SA_LOGIN_IDENTITY_FAIL="config set-server exited $BZR_EXIT"
  else
    run_bzr --server login-identity auth login --email "$ADMIN_EMAIL" --password "$ADMIN_PASSWORD"
    if [[ $BZR_EXIT -ne 0 ]]; then
      _SA_LOGIN_IDENTITY_FAIL="auth login exited $BZR_EXIT"
    else
      run_bzr --server login-identity whoami
      if [[ $BZR_EXIT -ne 0 ]]; then
        _SA_LOGIN_IDENTITY_FAIL="whoami fallback exited $BZR_EXIT"
      else
        run_bzr --server login-identity bug my --limit 1
        if [[ $BZR_EXIT -ne 0 ]]; then
          _SA_LOGIN_IDENTITY_FAIL="bug my fallback exited $BZR_EXIT"
        else
          run_bzr --server login-identity auth logout
          if [[ $BZR_EXIT -ne 0 ]]; then
            _SA_LOGIN_IDENTITY_FAIL="auth logout exited $BZR_EXIT"
          fi
        fi
      fi
    fi
  fi
  if [[ -z $_SA_LOGIN_IDENTITY_FAIL ]]; then
    test_pass
  else
    test_fail "$_SA_LOGIN_IDENTITY_FAIL"
  fi
  unset _SA_LOGIN_IDENTITY_FAIL
  ;;
*) test_skip "identity fallback is specific to Bugzilla 5.0/5.2" ;;
esac

test_begin "fixture-flag-types-exist" "fixture flag types exist"
_FLAG_SQL=$(mktemp /tmp/bzr-func-flags.XXXXXX)
cat >"$_FLAG_SQL" <<'SQL'
INSERT INTO flagtypes
    (name, description, target_type, is_active, is_requestable,
     is_requesteeble, is_multiplicable, sortkey)
SELECT 'bzr_bug_review', 'Functional test review flag for bugs', 'b', 1, 1, 1, 1, 10
WHERE NOT EXISTS (
    SELECT 1 FROM flagtypes WHERE name = 'bzr_bug_review' AND target_type = 'b'
);

INSERT INTO flagtypes
    (name, description, target_type, is_active, is_requestable,
     is_requesteeble, is_multiplicable, sortkey)
SELECT 'bzr_attachment_review', 'Functional test review flag for attachments', 'a', 1, 1, 1, 1, 10
WHERE NOT EXISTS (
    SELECT 1 FROM flagtypes WHERE name = 'bzr_attachment_review' AND target_type = 'a'
);

INSERT INTO flagtypes
    (name, description, target_type, is_active, is_requestable,
     is_requesteeble, is_multiplicable, sortkey)
SELECT 'bzr-bug-review', 'Functional test hyphenated review flag for bugs', 'b', 1, 1, 1, 1, 20
WHERE NOT EXISTS (
    SELECT 1 FROM flagtypes WHERE name = 'bzr-bug-review' AND target_type = 'b'
);

INSERT INTO flagtypes
    (name, description, target_type, is_active, is_requestable,
     is_requesteeble, is_multiplicable, sortkey)
SELECT 'bzr-attachment-review', 'Functional test hyphenated review flag for attachments', 'a', 1, 1, 1, 1, 20
WHERE NOT EXISTS (
    SELECT 1 FROM flagtypes WHERE name = 'bzr-attachment-review' AND target_type = 'a'
);

INSERT INTO flaginclusions (type_id, product_id, component_id)
SELECT id, NULL, NULL
FROM flagtypes
WHERE name IN ('bzr_bug_review', 'bzr_attachment_review', 'bzr-bug-review', 'bzr-attachment-review')
  AND target_type IN ('b', 'a')
  AND NOT EXISTS (
      SELECT 1 FROM flaginclusions WHERE flaginclusions.type_id = flagtypes.id
  );
SQL
if run_bugzilla_sql_file "$_FLAG_SQL"; then
  test_pass
else
  test_fail "could not seed functional flag types"
fi
rm -f "$_FLAG_SQL"
unset _FLAG_SQL

test_begin "credentialless-named-server-info" "credentialless named server info"
run_bzr_raw --json --server public server info
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "credentialless-named-server-capabilities-attachment-size-null" "credentialless named server capabilities (attachment size null)"
run_bzr_raw --json --server public server capabilities
if assert_success && assert_json_exists '.version' &&
  assert_json '.max_attachment_size' 'null'; then test_pass; fi

test_begin "credentialless-named-whoami-fails-before-network-auth" "credentialless named whoami fails before network auth"
run_bzr_raw --json --server public whoami
if assert_exit_code 3 && assert_stderr_contains "requires credentials"; then test_pass; fi

test_begin "credentialless-server-fields" "credentialless server reads select fields"
run_bzr_raw --json --server public server info --fields version
if assert_success && assert_json 'keys | join(",")' "version"; then
  run_bzr_raw --output ndjson --server public server info --exclude-fields version
  if assert_success && assert_ndjson_line_count 1 &&
    assert_json 'keys | join(",")' "extensions"; then
    run_bzr_raw --output ndjson --server public server capabilities \
      --fields version,max_attachment_size
    if assert_success && assert_ndjson_line_count 1 &&
      assert_json 'keys | join(",")' "max_attachment_size,version" &&
      assert_json '.max_attachment_size' 'null'; then test_pass; fi
  fi
fi

test_begin "credentialless-whoami-fields-rejected-first" "an invalid whoami selection is reported before missing credentials"
run_bzr_raw --json --server public whoami --fields bogus
if assert_exit_code 7 && assert_stderr_json '.error.field' "--fields"; then
  run_bzr_raw --json --server public whoami --fields id
  if assert_exit_code 3 && assert_stderr_contains "requires credentials"; then test_pass; fi
fi

test_begin "credentialless-named-write-fails-before-mutation" "credentialless named write fails before mutation"
run_bzr_raw --json --server public bug create \
  --product FuncTestProd --component Backend --summary "public write" \
  --description "should not write" --op-sys Linux --platform PC
if assert_exit_code 3 && assert_stderr_contains "requires credentials"; then test_pass; fi

test_begin "inline-credentialless-server-info" "inline credentialless server info"
run_bzr_raw --json --server-url "$BZ_URL" server info
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "request-url-rest-trailing-slashes" "REST preserves trailing slash bases"
run_bzr_raw --json --server-url "$BZ_URL///" --api rest server info
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "request-url-xmlrpc-trailing-slashes" "XML-RPC preserves trailing slash bases"
run_bzr_raw --json --server-url "$BZ_URL///" --api xmlrpc server info
if assert_success && assert_json_exists '.extensions'; then test_pass; fi

test_begin "request-url-anonymous-discovery" "anonymous discovery preserves trailing slash bases"
run_bzr_raw --json --server-url "$BZ_URL/" server info
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "request-url-auth-discovery" "auth discovery preserves trailing slash bases"
BZR_FUNC_REQUEST_URL_KEY="$API_KEY" run_bzr_raw --json --server-url "$BZ_URL/" \
  --server-api-key-env BZR_FUNC_REQUEST_URL_KEY --server-email "$ADMIN_EMAIL" server info
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "inline-client-url" "client debug log hides server URL userinfo"
_SA_LOG_URL="http://marker-user@127.0.0.1:${BZ_PORT}"
RUST_LOG=bzr=debug run_bzr_raw --json --server-url "$_SA_LOG_URL" server info
if assert_success && assert_json_exists '.version' &&
  assert_stderr_contains "created Bugzilla client" &&
  assert_stderr_not_contains "marker-user"; then test_pass; fi

test_begin "inline-plaintext-url" "plaintext warning hides server URL userinfo"
BZR_FUNC_INLINE_KEY="$API_KEY" run_bzr_raw --json --server-url "$_SA_LOG_URL" \
  --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" server info
if assert_success && assert_json_exists '.version' &&
  assert_stderr_contains "server URL is not HTTPS" &&
  assert_stderr_not_contains "marker-user"; then test_pass; fi
unset _SA_LOG_URL

test_begin "inline-credentialed-whoami" "inline credentialed whoami"
export BZR_FUNC_INLINE_KEY="$API_KEY"
if redhat_shape_start "$BZ_PORT"; then
  _SA_PROXY_URL="http://127.0.0.1:${REDHAT_SHAPE_PORT}"
  _SA_OK=1
  run_bzr_raw --json --server-url "$_SA_PROXY_URL" \
    --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" whoami
  if [[ $BZR_EXIT -ne 0 ]] ||
    ! jq -e '.id | type == "number"' "$BZR_STDOUT" >/dev/null ||
    ! jq -e '.server_name == "(inline)" and .auth_mode == "api_key"' \
      "$BZR_STDOUT" >/dev/null; then
    _SA_OK=0
  fi
  case "$BZ_VERSION" in
  bz53)
    if ! grep -Eq 'user-group-shaped route=whoami count=[1-9][0-9]*' \
      "$REDHAT_SHAPE_LOG"; then _SA_OK=0; fi
    ;;
  bz50 | bz52)
    if ! grep -Eq 'user-group-shaped route=user-read count=[1-9][0-9]*' \
      "$REDHAT_SHAPE_LOG" ||
      grep -Eq 'user-group-shaped route=whoami count=[1-9][0-9]*' \
        "$REDHAT_SHAPE_LOG"; then _SA_OK=0; fi
    ;;
  esac
  redhat_shape_stop || _SA_OK=0
  if [[ $_SA_OK -eq 1 ]]; then test_pass; else
    test_fail "version-aware shaped whoami failed; proxy log: $REDHAT_SHAPE_LOG"
  fi
else
  test_fail "response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"
fi
unset BZR_FUNC_INLINE_KEY
unset _SA_PROXY_URL _SA_OK

# ── Failed sign-in detection (issue #1494) ───────────────────────────
# The subshell owns the proxy, so check here without the assert helpers: their
# counters would be lost. Prints the reason of a failure.
_sign_in_case() (
  endpoint=$1 expected=$2
  shift 2
  inject=(status 503)
  if [[ $expected == temporary ]]; then inject=(); fi
  dir=$(mktemp -d "$FUNC_CONFIG_DIR/sign-in.XXXXXX") || exit 1
  python3 "$SCRIPT_DIR/retry-status-proxy.py" "$BZ_URL" GET "/rest/$endpoint" \
    "$dir/port" "$dir/counts" ${inject[@]+"${inject[@]}"} >"$dir/log" 2>&1 &
  pid=$!
  trap 'kill "$pid" 2>/dev/null || :; wait "$pid" 2>/dev/null || :' EXIT
  for _attempt in {1..50}; do
    [[ ! -s "$dir/port" ]] || break
    sleep 0.1
  done
  [[ -s "$dir/port" ]] || {
    echo "status proxy did not publish its port: $(cat "$dir/log")"
    exit 1
  }
  url="http://127.0.0.1:$(<"$dir/port")"
  run_bzr --config "$dir/config.toml" config set-server failing --url "$url" \
    --api-key "$API_KEY" "$@"
  cp "$dir/config.toml" "$dir/before.toml" || exit 1
  run_bzr --config "$dir/config.toml" --server failing server info
  if [[ $expected == temporary ]]; then
    # Default proxy mode injects a single 429 after the first successful GET.
    if [[ $BZR_EXIT != 0 ]] || ! jq -e '. == [200, 200]' "$dir/counts" >/dev/null; then
      echo "expected successful sign-in with two probes after a rate limit"
      exit 1
    fi
    if grep -Eq '^auth_method(_source)? = ' "$dir/config.toml"; then
      echo "temporary sign-in persisted an auth method or stamp"
      exit 1
    fi
    run_bzr --config "$dir/config.toml" --server failing server info
    if [[ $BZR_EXIT != 0 ]] ||
      ! grep -q '^auth_method_source = "differential-probe"' "$dir/config.toml"; then
      echo "next sign-in did not save a confirmed method"
      exit 1
    fi
    exit 0
  fi
  jq -e 'length == 2 and all(.[]; . == 503)' "$dir/counts" >/dev/null || {
    echo "unexpected probes: $(cat "$dir/counts")"
    exit 1
  }
  [[ $BZR_EXIT -eq $expected ]] || {
    echo "expected exit $expected, got $BZR_EXIT: $(cat "$BZR_STDERR")"
    exit 1
  }
  if [[ $expected -eq 0 ]]; then
    grep -q '^auth_method = ' "$dir/config.toml" || {
      echo "the detected sign-in method was not saved"
      exit 1
    }
    exit 0
  fi
  grep '^{' "$BZR_STDERR" | tail -1 | jq -e --arg endpoint "rest/$endpoint" '.error |
    .type == "http" and .status == 503 and .transient and
    (.message | contains($endpoint + " failed during sign-in detection"))' >/dev/null || {
    echo "unexpected error: $(cat "$BZR_STDERR")"
    exit 1
  }
  cmp -s "$dir/before.toml" "$dir/config.toml" || {
    echo "a failed detection changed the config file"
    exit 1
  }
)

test_begin "auth-detection-server-failure" "a 503 during sign-in detection is a server failure"
case "$BZ_VERSION" in
bz53) _SD_ARGS=(whoami 5) ;;
*) _SD_ARGS=(valid_login 5 --email "$ADMIN_EMAIL") ;;
esac
if _SD_FAIL=$(_sign_in_case "${_SD_ARGS[@]}"); then
  test_pass
else
  test_fail "${_SD_FAIL:-the case could not run}"
fi

test_begin "auth-detection-continues-after-failure" "rest/valid_login signs in when rest/whoami fails"
case "$BZ_VERSION" in
bz53)
  if _SD_FAIL=$(_sign_in_case whoami 0 --email "$ADMIN_EMAIL"); then
    test_pass
  else
    test_fail "${_SD_FAIL:-the case could not run}"
  fi
  ;;
*) test_skip "rest/whoami does not exist on $BZ_VERSION" ;;
esac
test_begin "auth-detection-query-temporary" "recheck sign-in after one rate-limited header"
if _SD_FAIL=$(_sign_in_case "${_SD_ARGS[0]}" temporary --email "$ADMIN_EMAIL"); then
  test_pass
else
  test_fail "${_SD_FAIL:-the case could not run}"
fi
unset _SD_FAIL _SD_ARGS
unset -f _sign_in_case

test_begin "auth-detection-bad-key" "a wrong API key is an authentication error with both methods"
# Bugzilla 5.0 and 5.2 ignore the key header, so that probe is anonymous.
case "$BZ_VERSION" in
bz53) _SD_HEADER="valid_login probe failed status=400 Bad Request method=header" ;;
*) _SD_HEADER="valid_login returned false method=header" ;;
esac
BZR_FUNC_BAD_KEY="WrongKey0123456789abcdef0123456789abcdef" RUST_LOG=bzr=debug \
  run_bzr --server-url "$BZ_URL" --server-api-key-env BZR_FUNC_BAD_KEY \
  --server-email "$ADMIN_EMAIL" server info
if assert_exit_code 9 && assert_stderr_json '.error.type' auth &&
  assert_stderr_contains "$_SD_HEADER" &&
  assert_stderr_contains "valid_login probe failed status=400 Bad Request method=query_param" &&
  assert_stderr_not_contains "WrongKey"; then test_pass; fi
unset _SD_HEADER

test_begin "auth-detection-wrong-url" "a server URL without Bugzilla is reported as not found"
BZR_FUNC_INLINE_KEY="$API_KEY" run_bzr --server-url "$BZ_URL/no-such-path" \
  --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" server info
if assert_exit_code 5 && assert_stderr_json '.error.type' http &&
  assert_stderr_json '.error.status' 404 &&
  assert_stderr_contains "rest/valid_login was not found" &&
  assert_stderr_contains "Check the server URL"; then test_pass; fi

test_begin "inline-server-email-help-versions" "inline server email help names whoami versions"
run_bzr_raw --help
if assert_success && assert_stdout_contains "Bugzilla 5.0/5.2 whoami fallback" &&
  assert_stdout_contains "5.3+/BMO-derived"; then test_pass; fi

test_begin "parallel-host-proxy-ports" "overlapping host proxies use distinct listening ports"
if ! tls_tools_available; then
    test_skip "TLS proxy tools not available"
elif (
    unset BZR_FUNC_TLS_PORT BZR_FUNC_REDHAT_PORT
    _assert_released_proxy_pair() {
        local tls_pid=$TLS_FIXTURE_PID redhat_pid=$REDHAT_SHAPE_PID
        redhat_shape_stop && _tls_cleanup || return 1
        [[ -z $TLS_FIXTURE_PID && -z $REDHAT_SHAPE_PID ]] &&
            ! fixture_job_active "$tls_pid" && ! fixture_job_active "$redhat_pid"
    }
    _PROXY_CONFIG_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/proxy-ports.XXXXXX") || exit 1
    trap 'redhat_shape_stop || :; _tls_cleanup' EXIT
    FUNC_CONFIG_DIR="$_PROXY_CONFIG_DIR" tls_fixture_start "$BZ_PORT" &&
        redhat_shape_start "$BZ_PORT" || exit 1
    _FIRST_TLS_PORT=$TLS_PORT
    _FIRST_REDHAT_PORT=$REDHAT_SHAPE_PORT
    _FIRST_REDHAT_LOG=$REDHAT_SHAPE_LOG
    (
        # shellcheck disable=SC2034 # the helpers read this subshell's ownership state
        TLS_FIXTURE_DIR="" TLS_FIXTURE_PID="" REDHAT_SHAPE_PID=""
        _PEER_CONFIG_DIR=$(mktemp -d "$_PROXY_CONFIG_DIR/peer.XXXXXX") || exit 1
        trap 'redhat_shape_stop || :; _tls_cleanup' EXIT
        FUNC_CONFIG_DIR="$_PEER_CONFIG_DIR" tls_fixture_start "$BZ_PORT" &&
            redhat_shape_start "$BZ_PORT" || exit 1
        [[ $TLS_PORT != "$_FIRST_TLS_PORT" && $REDHAT_SHAPE_PORT != "$_FIRST_REDHAT_PORT" &&
            $REDHAT_SHAPE_LOG != "$_FIRST_REDHAT_LOG" ]] || exit 1
        curl --disable --noproxy '*' -fsS --max-time 5 --cacert "$TLS_CA_CERT" \
            "https://127.0.0.1:$TLS_PORT/rest/version" >/dev/null &&
            curl --disable --noproxy '*' -fsS --max-time 5 \
                "http://127.0.0.1:$REDHAT_SHAPE_PORT/rest/version" >/dev/null &&
            _assert_released_proxy_pair
    ) || exit 1
    curl --disable --noproxy '*' -fsS --max-time 5 --cacert "$TLS_CA_CERT" \
        "https://127.0.0.1:$TLS_PORT/rest/version" >/dev/null &&
        curl --disable --noproxy '*' -fsS --max-time 5 \
            "http://127.0.0.1:$REDHAT_SHAPE_PORT/rest/version" >/dev/null &&
        _assert_released_proxy_pair
); then
    test_pass
else
    test_fail "overlapping host proxies did not serve on distinct listening ports"
fi

test_begin "credentialless-server-extension-order" "credentialless server info sorts two extensions"
if BZR_FUNC_REDHAT_MODE=server-capabilities redhat_shape_start "$BZ_PORT"; then
    run_bzr_raw --output table --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" server info
    redhat_shape_stop
    printf '%s\n' 'Bugzilla version: 5.2+' '' 'Extensions:' \
        '  AlphaOrder (1.0)' '  ZuluOrder (2.0)' >"$FUNC_CONFIG_DIR/server-info.expected"
    if assert_success && assert_stdout_equals_file "$FUNC_CONFIG_DIR/server-info.expected"; then
        test_pass
    fi
else
    test_fail "extension order fixture did not become ready: $REDHAT_SHAPE_LOG"
fi

test_begin "production-shaped-server-capabilities" "production-shaped server capabilities"
export BZR_FUNC_REDHAT_MODE=server-capabilities
if redhat_shape_start "$BZ_PORT"; then
    unset BZR_FUNC_REDHAT_MODE
    export BZR_FUNC_INLINE_KEY="$API_KEY"
    run_bzr_raw --json \
        --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
        --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
        server capabilities
    _SERVER_CAPABILITIES_SHAPE_OK=1
    if ! assert_success ||
        ! assert_json '.version' '5.2+' ||
        ! assert_json_exists '.max_attachment_size' ||
        ! assert_json '.api_modes == ["rest"]' 'true' ||
        ! assert_json 'all(.status_transitions[]; .from != "")' 'true' ||
        ! assert_json 'any(.custom_fields[]; .name == "cf_bzr_proxy_probe" and .type == "single_select")' 'true'; then
        _SERVER_CAPABILITIES_SHAPE_OK=0
    fi
    for _SERVER_CAPABILITIES_ROUTE in version parameters status field-type; do
        if ! grep -Fq \
            "server-capability shaped route=${_SERVER_CAPABILITIES_ROUTE} count=1" \
            "$REDHAT_SHAPE_LOG"; then
            _SERVER_CAPABILITIES_SHAPE_OK=0
        fi
    done
    redhat_shape_stop || _SERVER_CAPABILITIES_SHAPE_OK=0
    unset BZR_FUNC_INLINE_KEY
    if [[ $_SERVER_CAPABILITIES_SHAPE_OK -eq 1 ]]; then
        test_pass
    else
        test_fail "production-shaped server capabilities failed; proxy log: $REDHAT_SHAPE_LOG"
    fi
else
    unset BZR_FUNC_REDHAT_MODE
    test_fail "server-capability response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"
fi
unset _SERVER_CAPABILITIES_ROUTE _SERVER_CAPABILITIES_SHAPE_OK

# ══════════════════════════════════════════════════════════════════════
# auth_method provenance stamp (ADR-0066)
#
# `auth_method` is detected once per server and cached, and before ADR-0066
# nothing re-ran detection, so a config written by a bzr predating the
# differential probe (ADR-0056) kept a method the server ignores. A provenance
# stamp decides which cached values may be trusted. These cases drive the stamp
# against a real container; they read and edit `config.toml` directly (the
# provenance display is covered by the `config show` cases in 01-config.sh, ADR-0069).
# ══════════════════════════════════════════════════════════════════════
_SA_CONFIG="$XDG_CONFIG_HOME/bzr/config.toml"

# Print one key's value from the `[servers.<name>]` table, or nothing.
_sa_server_key() {
    python3 - "$_SA_CONFIG" "$1" "$2" <<'PY'
import re
import sys

path, server, key = sys.argv[1:4]
in_table = False
for line in open(path):
    stripped = line.strip()
    if stripped.startswith("["):
        in_table = stripped == "[servers.%s]" % server
        continue
    if in_table:
        m = re.match(r"%s\s*=\s*(.*)" % re.escape(key), stripped)
        if m:
            print(m.group(1).strip().strip('"'))
            break
PY
}

# Replace `key = value` lines inside the `[servers.<name>]` table. TOML rejects
# duplicate keys, so each key is deleted from the table before the replacement
# is inserted under the header; passing a bare key name deletes it outright.
_sa_server_set() {
    local server="$1"
    shift
    python3 - "$_SA_CONFIG" "$server" "$@" <<'PY'
import sys

path, server = sys.argv[1:3]
additions = [a for a in sys.argv[3:] if "=" in a]
keys = {a.split("=", 1)[0].strip() for a in sys.argv[3:]}
out = []
in_table = False
for line in open(path).read().splitlines():
    stripped = line.strip()
    if stripped.startswith("["):
        in_table = stripped == "[servers.%s]" % server
        out.append(line)
        if in_table:
            out.extend(additions)
        continue
    if in_table and stripped.split("=", 1)[0].strip() in keys:
        continue
    out.append(line)
open(path, "w").write("\n".join(out) + "\n")
PY
}

test_begin "login-persists-bound-profile" "login persists identity/token on a credentialless profile"
_SA_BOUND_FAIL=""
run_bzr config set-server login-bound --url "$BZ_URL/"
if [[ $BZR_EXIT -ne 0 || -n $(_sa_server_key login-bound token) ||
    -n $(_sa_server_key login-bound api_key) ]]; then
    _SA_BOUND_FAIL="could not configure a credentialless profile"
else
    _sa_server_set login-bound 'email = "stale@example.test"'
    run_bzr --server login-bound auth login --email "$ADMIN_EMAIL" --password "$ADMIN_PASSWORD"
    if [[ $BZR_EXIT -ne 0 ]]; then
        _SA_BOUND_FAIL="login exited $BZR_EXIT"
    elif [[ -z $(_sa_server_key login-bound token) ||
        $(_sa_server_key login-bound email) != "$ADMIN_EMAIL" ]]; then
        _SA_BOUND_FAIL="login did not save its token and current identity"
    else
        run_bzr --server login-bound whoami
        if [[ $BZR_EXIT -ne 0 ]]; then
            _SA_BOUND_FAIL="saved login identity failed whoami"
        else
            run_bzr --server login-bound auth logout
            if [[ $BZR_EXIT -ne 0 || -n $(_sa_server_key login-bound token) ]]; then
                _SA_BOUND_FAIL="logout did not remove the bound token"
            fi
        fi
    fi
fi
if [[ -z $_SA_BOUND_FAIL ]]; then test_pass; else test_fail "$_SA_BOUND_FAIL"; fi
unset _SA_BOUND_FAIL

test_begin "credentialless-detection-persists-profile-version" "credentialless detection stores the version on the named profile"
_sa_server_set public.discovery api_mode server_version
run_bzr --server public server info
_SA_VERSION=$(_sa_server_key public.discovery server_version)
_SA_MODE=$(_sa_server_key public.discovery api_mode)
# A legacy pair lacks an endpoint binding. An anonymous call refreshes it.
if assert_success && assert_json '.version' "$_SA_VERSION" && [[ -n $_SA_MODE ]]; then
    run_bzr config set-server migration-public --url "$BZ_URL"
    if assert_success; then
        _sa_server_set migration-public "api_mode = \"$_SA_MODE\"" "server_version = \"$_SA_VERSION\""
        run_bzr --server migration-public server info
        if assert_success && assert_json '.version' "$(_sa_server_key migration-public.discovery server_version)" &&
            [[ -z $(_sa_server_key migration-public api_mode) ]] &&
            [[ $(_sa_server_key migration-public.discovery generation) == 1 ]]; then test_pass; fi
    fi
fi
unset _SA_MODE _SA_VERSION

test_begin "auth-method-stamp-written-by-detection" "detection stamps the auth_method provenance"
_SA_STAMP_FAIL=""
_SA_DETECTED_METHOD=$(_sa_server_key auto.discovery auth_method)
if [[ -z $_SA_DETECTED_METHOD ]]; then
    _SA_STAMP_FAIL="auto server has no detected auth_method to stamp"
elif [[ $(_sa_server_key auto.discovery auth_method_source) != "differential-probe" ]]; then
    _SA_STAMP_FAIL="detection did not stamp auth_method_source=differential-probe"
elif [[ $(_sa_server_key test auth_method_source) != "pinned" ]]; then
    # Phase 1 configured `test` with `--auth-method query_param`.
    _SA_STAMP_FAIL="--auth-method did not stamp auth_method_source=pinned"
fi
if [[ -z $_SA_STAMP_FAIL ]]; then test_pass; else test_fail "$_SA_STAMP_FAIL"; fi
unset _SA_STAMP_FAIL

test_begin "auth-method-unstamped-entry-redetects" "an unstamped auth_method is re-detected and re-stamped"
# The population this exists for: a value cached before the stamp existed. Only
# the stamp is removed, so what re-detects here is the ADR-0066 gate and not
# some other difference.
_SA_REDETECT_FAIL=""
_sa_server_set auto.discovery 'auth_method = "header"' auth_method_source
if [[ $(_sa_server_key auto.discovery auth_method) != "header" ]] ||
    [[ -n $(_sa_server_key auto.discovery auth_method_source) ]]; then
    # Without this the case passes vacuously when the edit misses the table:
    # `auto` would still be correctly stamped and take the cached path.
    _SA_REDETECT_FAIL="fixture edit did not land on [servers.auto.discovery]"
fi
RUST_LOG=bzr=debug run_bzr --server auto whoami
if [[ -n $_SA_REDETECT_FAIL ]]; then
    : # already failed on the fixture plant
elif [[ $BZR_EXIT -ne 0 ]]; then
    _SA_REDETECT_FAIL="re-detecting connect exited $BZR_EXIT"
elif [[ $(_sa_server_key auto.discovery auth_method_source) != "differential-probe" ]]; then
    _SA_REDETECT_FAIL="re-detection did not re-stamp the auth_method"
else
    case "$BZ_VERSION" in
    bz50 | bz52)
        # The versions the differential probe changed the answer for: the
        # planted `header` must be overturned, and the change announced.
        if [[ $(_sa_server_key auto.discovery auth_method) != "query_param" ]]; then
            _SA_REDETECT_FAIL="stale header was not corrected to query_param"
        elif ! grep -q "re-detected auth method" "$BZR_STDERR"; then
            _SA_REDETECT_FAIL="changed auth method was not announced on stderr"
        elif ! grep -q -- "--auth-method header" "$BZR_STDERR"; then
            _SA_REDETECT_FAIL="warning did not name the command that pins header back"
        fi
        ;;
    esac
fi
if [[ -z $_SA_REDETECT_FAIL ]]; then test_pass; else test_fail "$_SA_REDETECT_FAIL"; fi
unset _SA_REDETECT_FAIL

test_begin "auth-method-pin-survives-connect" "a pinned auth_method is neither re-detected nor re-stamped"
# Pin the method this container actually uses, so the case turns on the stamp
# rather than on an auth failure. A pin overwritten by detection would show up
# as the stamp flipping to differential-probe.
_SA_PIN_FAIL=""
_SA_PIN_METHOD=$(_sa_server_key auto.discovery auth_method)
run_bzr config set-server pinned --url "$BZ_URL" --api-key "$API_KEY" \
    --email "$ADMIN_EMAIL" --auth-method "$_SA_PIN_METHOD"
if [[ $BZR_EXIT -ne 0 ]]; then
    _SA_PIN_FAIL="config set-server pinned exited $BZR_EXIT"
else
    # First connect fills in the missing api_mode; it must not restamp.
    run_bzr --server pinned whoami
    if [[ $BZR_EXIT -ne 0 ]]; then
        _SA_PIN_FAIL="first pinned connect exited $BZR_EXIT"
    elif [[ -z $(_sa_server_key pinned.discovery api_mode) ||
        $(_sa_server_key pinned.discovery server_version) != "$(_sa_server_key public.discovery server_version)" ]]; then
        _SA_PIN_FAIL="pinned connect did not persist the observed API mode and version"
    elif [[ $(_sa_server_key pinned auth_method_source) != "pinned" ]]; then
        _SA_PIN_FAIL="api_mode detection overwrote the pin marker"
    else
        # Second connect is fully cached, so no auth probe may be issued.
        RUST_LOG=bzr=debug run_bzr --server pinned whoami
        if [[ $BZR_EXIT -ne 0 ]]; then
            _SA_PIN_FAIL="cached pinned connect exited $BZR_EXIT"
        elif [[ $(_sa_server_key pinned auth_method) != "$_SA_PIN_METHOD" ]]; then
            _SA_PIN_FAIL="pinned auth_method was overwritten by re-detection"
        elif [[ $(_sa_server_key pinned auth_method_source) != "pinned" ]]; then
            _SA_PIN_FAIL="pin marker was rewritten to the detection marker"
        elif grep -q "re-detected auth method" "$BZR_STDERR"; then
            _SA_PIN_FAIL="a pinned server reported a re-detected auth method"
        else
            case "$BZ_VERSION" in
            bz50 | bz52)
                if grep -q "matched the anonymous response" "$BZR_STDERR"; then
                    _SA_PIN_FAIL="a fully-cached server still ran the auth probe"
                fi
                ;;
            esac
        fi
    fi
fi
if [[ -z $_SA_PIN_FAIL ]]; then test_pass; else test_fail "$_SA_PIN_FAIL"; fi
unset _SA_PIN_FAIL _SA_PIN_METHOD

test_begin "auth-method-stamp-ignored-without-credentials" "an unknown stamp loads and never reaches a credentialless server"
# Two properties at once: an `auth_method_source` this build does not know must
# still deserialize (or the config file becomes unreadable to every command),
# and a server with no credential must never consult or rewrite the stamp.
_SA_ANON_FAIL=""
_sa_server_set public.discovery 'auth_method = "header"' 'auth_method_source = "from-the-future"'
run_bzr --server public server info
if [[ $BZR_EXIT -ne 0 ]]; then
    _SA_ANON_FAIL="credentialless connect with an unknown stamp exited $BZR_EXIT"
elif ! jq -e '.version' "$BZR_STDOUT" >/dev/null; then
    _SA_ANON_FAIL="credentialless server info returned no version"
elif [[ $(_sa_server_key public.discovery auth_method_source) != "from-the-future" ]]; then
    _SA_ANON_FAIL="a credentialless connect rewrote the stamp"
fi
# Leave `public` as later phases expect it.
_sa_server_set public.discovery auth_method auth_method_source
if [[ -z $_SA_ANON_FAIL ]]; then test_pass; else test_fail "$_SA_ANON_FAIL"; fi
unset _SA_ANON_FAIL _SA_DETECTED_METHOD _SA_CONFIG
unset -f _sa_server_key _sa_server_set

echo ""

# The helper and its isolated default config are removed by the functional harness.
_CC_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/credential-command.XXXXXX")
_CC_HELPER="$_CC_DIR/read-key"
_CC_CALLS="$_CC_DIR/calls"
cat >"$_CC_HELPER" <<'HELPER'
#!/bin/sh
set -eu
printf 'run\n' >>"$1"
if [ "$2" = exit-before-resume ]; then
  printf '%s\n' "$$" >"$1.pid"
  kill -STOP "$$"
fi
if [ "$2" = prompt ] || [ "$2" = prompt-key ]; then
  printf '%s\n' "$$" >"$1.pid"
  printf 'fixture ready\n' >&2
  IFS= read -r response
  if [ "$2" = prompt-key ]; then
    printf 'prompt answered\n' >&2
    printf '%s\n' "$response"
    exit 0
  fi
  printf 'prompt read: %s\n' "$response" >&2
  exit 17
fi
if [ "$2" = fail ]; then
  printf 'SYNTHETIC_PRIVATE_STDOUT\n'
  exit 17
fi
printf '%s\n' "$BZR_FUNCTIONAL_COMMAND_KEY"
HELPER
chmod 700 "$_CC_HELPER"
_CC_OK=$(jq -cn --arg exe "$_CC_HELPER" --arg calls "$_CC_CALLS" '[$exe,$calls,"ok"]')
_CC_BAD=$(jq -cn --arg exe "$_CC_HELPER" --arg calls "$_CC_CALLS" '[$exe,$calls,"fail"]')
_run_credential_fixture() {
    XDG_CONFIG_HOME="$_CC_DIR" BZR_CONFIG='' BZR_FUNCTIONAL_COMMAND_KEY="$API_KEY" run_bzr "$@"
}

test_begin "credential-command-passive" "setting, validating and showing command credentials leaves the helper idle"
_run_credential_fixture config set-server dynamic --url "$BZ_URL" --email "$ADMIN_EMAIL" --api-key-command "$_CC_OK"
if assert_success; then
    _run_credential_fixture config show
    if assert_success && assert_json '.servers.dynamic.api_key_source' command; then
        _run_credential_fixture config set-server ordinary --url "$BZ_URL" --email "$ADMIN_EMAIL" --api-key-env BZR_FUNCTIONAL_COMMAND_KEY
        if assert_success; then
            _run_credential_fixture --server ordinary whoami
            if assert_success && assert_json '.auth_mode' api_key; then
                if [[ -e $_CC_CALLS ]]; then test_fail "idle helper ran"; else test_pass; fi
            fi
        fi
    fi
fi

test_begin "credential-command-automatic-reaping" "automatic child reaping refuses the helper before execution"
if (
    trap '' CHLD
    exec python3 -c 'import signal, sys; sys.exit(signal.getsignal(signal.SIGCHLD) != signal.SIG_IGN)'
); then
    _CC_STATUS=0
    (
        trap '' CHLD
        export XDG_CONFIG_HOME="$_CC_DIR" BZR_CONFIG=''
        exec "$BZR_BIN" --server dynamic whoami
    ) >"$_CC_DIR/reap.out" 2>"$_CC_DIR/reap.err" || _CC_STATUS=$?
    if [[ $_CC_STATUS -eq 3 && ! -e $_CC_CALLS ]] &&
        grep -q 'requires a waitable child' "$_CC_DIR/reap.err"; then
        test_pass
    else
        test_fail "expected a configuration error before the helper ran (exit $_CC_STATUS)"
    fi
    unset _CC_STATUS
else
    test_skip "host resets ignored SIGCHLD on exec"
fi

test_begin "credential-command-whoami" "command-backed key authenticates once"
_run_credential_fixture --server dynamic whoami
if assert_success && assert_json '.auth_mode' api_key && assert_json '.server_name' dynamic; then
    if [[ $(wc -l <"$_CC_CALLS") -eq 1 ]]; then test_pass; else test_fail "expected one helper invocation"; fi
fi

test_begin "credential-command-failure" "unsuccessful helper stops authentication and keeps stdout private"
_run_credential_fixture config set-server dynamic --url "$BZ_URL" --email "$ADMIN_EMAIL" --api-key-command "$_CC_BAD"
if assert_success; then
    _run_credential_fixture --server dynamic whoami
    if assert_exit_code 3 && assert_stderr_contains "17" && assert_stderr_not_contains SYNTHETIC_PRIVATE_STDOUT &&
        assert_stdout_not_contains SYNTHETIC_PRIVATE_STDOUT; then
        if [[ $(wc -l <"$_CC_CALLS") -eq 2 ]]; then test_pass; else test_fail "failed helper retried"; fi
    fi
fi
# Bounded benign service, with independent stop files for each test invocation.
_CC_LIFETIME="$_CC_DIR/lifetime.py"
cat >"$_CC_LIFETIME" <<'PYTHON'
import os
import pathlib
import subprocess
import sys
import time

mode, marker = sys.argv[1:]
marker = pathlib.Path(marker)
if mode == "child":
    temporary = marker.with_suffix(".tmp")
    temporary.write_text(str(os.getpid()))
    temporary.replace(marker.with_suffix(".pid"))
    end = time.monotonic() + 45
    tick = 0
    while not marker.with_suffix(".stop").exists() and time.monotonic() < end:
        marker.with_suffix(".heartbeat").write_text(str(tick))
        tick += 1
        time.sleep(0.05)
else:
    subprocess.Popen([sys.executable, __file__, "child", str(marker)],
                     stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                     stdout=None if mode == "hold" else subprocess.DEVNULL)
    ready = time.monotonic() + 3
    while not marker.with_suffix(".pid").exists() and time.monotonic() < ready:
        time.sleep(0.01)
    if not marker.with_suffix(".pid").exists():
        raise RuntimeError("bounded lifetime fixture did not start")
    if mode == "service":
        print(os.environ["BZR_FUNCTIONAL_COMMAND_KEY"])
PYTHON

_credential_lifetime() {
  local mode="$1" marker="$_CC_DIR/$1" argv alive
  argv=$(jq -cn --arg script "$_CC_LIFETIME" --arg mode "$mode" --arg marker "$marker" \
    '["python3",$script,$mode,$marker]')
  _run_credential_fixture config set-server dynamic --url "$BZ_URL" \
    --email "$ADMIN_EMAIL" --api-key-command "$argv"
  assert_success || return 1
  _run_credential_fixture --server dynamic whoami
  # Observe actual process existence, independently of the CLI's bounded return.
  if ! alive=$(python3 - "$marker.pid" "$mode" <<'PYTHON'
import os
import pathlib
import sys
import time

pid = int(pathlib.Path(sys.argv[1]).read_text())
if pid <= 0:
    raise ValueError("fixture must publish a positive PID")
end = time.monotonic() + 1
while True:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        print(0)
        break
    if sys.argv[2] == "service" or time.monotonic() >= end:
        print(1)
        break
    time.sleep(0.01)
PYTHON
  ); then
    touch "$marker.stop"
    test_fail "could not observe the published fixture process"
    return 1
  fi
  touch "$marker.stop"
  if [[ $mode == service ]]; then
    assert_success && assert_json '.auth_mode' api_key || return 1
    [[ $alive -eq 1 ]] || {
      test_fail "successful lookup terminated its service"
      return 1
    }
  else
    assert_exit_code 3 && assert_stderr_contains 'timed out' || return 1
    [[ $alive -eq 0 ]] || {
      test_fail "timeout left its stdout-holding descendant alive"
      return 1
    }
  fi
}

test_begin "credential-command-service-survives" "successful helper leaves its service running"
if _credential_lifetime service; then test_pass; fi

test_begin "credential-command-descendant-timeout" "timeout terminates an exited helper's attached descendant"
if _credential_lifetime hold; then test_pass; fi
unset -f _credential_lifetime
unset _CC_LIFETIME

_credential_terminal() {
  local mode program prompt argv
  printf '%s\n' '#!/bzr-fixture-missing-interpreter' >"$_CC_DIR/broken"
  chmod 700 "$_CC_DIR/broken"
  for mode in foreign prompt spawn-failure suspend exit-before-resume; do
    program=$_CC_HELPER
    prompt=prompt
    if [[ $mode == spawn-failure ]]; then program=$_CC_DIR/broken; fi
    if [[ $mode == suspend ]]; then prompt='prompt-key'; fi
    if [[ $mode == exit-before-resume ]]; then prompt=$mode; fi
    argv=$(jq -cn --arg exe "$program" --arg marker "$_CC_DIR/terminal" --arg prompt "$prompt" \
      '[$exe,$marker,$prompt]')
    _run_credential_fixture config set-server dynamic --url "$BZ_URL" --email "$ADMIN_EMAIL" \
      --api-key-command "$argv"
    assert_success || return 1
    XDG_CONFIG_HOME="$_CC_DIR" BZR_CONFIG='' BZR_FUNCTIONAL_COMMAND_KEY="$API_KEY" \
      python3 "$SCRIPT_DIR/fixtures/credential-helper-terminal.py" \
      "$BZR_BIN" "$_CC_DIR/terminal.pid" "$mode" || {
      test_fail "credential helper terminal ownership failed in $mode"
      return 1
    }
  done
}

test_begin "credential-command-terminal" "interactive helpers respect terminal ownership and job control"
if _credential_terminal; then test_pass; fi
unset -f _credential_terminal

_credential_query_selection() {
    _run_credential_fixture config set-server dynamic --url "$BZ_URL" --email "$ADMIN_EMAIL" --api-key-command "$_CC_OK"
    assert_success || return 1
    _run_credential_fixture config set-server ordinary --url http://127.0.0.2:1 --api-key-env BZR_FUNCTIONAL_COMMAND_KEY
    assert_success || return 1
    _run_credential_fixture config set-default ordinary
    assert_success || return 1
    local link="$_CC_DIR/config-link.toml"
    ln -s "$_CC_DIR/bzr/config.toml" "$link"
    _run_credential_fixture --config "$link" bug search --from-url "$BZ_URL/buglist.cgi?quicksearch=fixture" --save-as credential-probe --limit 1
    assert_success || return 1
    if [[ ! -L $link ]]; then test_fail "saving the query replaced the config symlink"; return 1; fi
    _run_credential_fixture --config "$link" query run credential-probe --limit 1
    assert_success || return 1
    _run_credential_fixture --config "$link" --server dynamic whoami
    assert_success && assert_json '.auth_mode' api_key
}
test_begin "credential-command-config-symlink" "URL and saved-query selection authenticate through the config symlink"
if _credential_query_selection; then test_pass; fi
_credential_import_replay() {
    local writer calls
    for writer in save update; do
        calls=$(wc -l <"$_CC_CALLS")
        _run_credential_fixture query "$writer" imported --from-url "$BZ_URL/buglist.cgi?quicksearch=fixture&limit=1"
        assert_success || return 1
        if [[ $(wc -l <"$_CC_CALLS") -ne $calls ]]; then
            test_fail "local $writer invoked the helper"
            return 1
        fi
        _run_credential_fixture query run imported
        assert_success || return 1
        if [[ $(wc -l <"$_CC_CALLS") -ne $((calls + 1)) ]]; then
            test_fail "replay after $writer did not use the selected helper once"
            return 1
        fi
    done
}
test_begin "credential-command-query-import-replay" "standalone URL query save and update select the helper only on replay"
if _credential_import_replay; then test_pass; fi
unset -f _credential_import_replay

# Socket-activated services and agent runners connect bzr's standard streams to sockets.
# Darwin reports a different terminal-query errno for each socket family.
_CC_SOCKET="$_CC_DIR/socket-stream.py"
cat >"$_CC_SOCKET" <<'PYTHON'
import socket
import subprocess
import sys

family, stream, binary = sys.argv[1:]
if family == "unix":
    ours, theirs = socket.socketpair()
else:
    with socket.create_server(("127.0.0.1", 0)) as listener:
        theirs = socket.create_connection(listener.getsockname())
        ours, _ = listener.accept()
ours.settimeout(60)
streams = {"stdin": subprocess.DEVNULL, "stdout": subprocess.PIPE, "stderr": subprocess.PIPE}
streams[stream] = theirs.fileno()
lookup = subprocess.Popen([binary, "--json", "--server", "dynamic", "whoami"], **streams)
theirs.close()
try:
    out, err = lookup.communicate(timeout=60)
except subprocess.TimeoutExpired:
    lookup.kill()
    lookup.wait()
    sys.exit("bzr did not finish within 60 seconds")
with ours, ours.makefile("rb") as peer:
    received = b"" if stream == "stdin" else peer.read()
sys.stdout.buffer.write(received if stream == "stdout" else out)
sys.stderr.buffer.write(received if stream == "stderr" else err)
sys.exit(lookup.returncode)
PYTHON
_credential_socket_streams() {
    local family stream calls
    for family in unix tcp; do
        for stream in stdin stdout stderr; do
            calls=$(wc -l <"$_CC_CALLS")
            if ! XDG_CONFIG_HOME="$_CC_DIR" BZR_CONFIG='' BZR_FUNCTIONAL_COMMAND_KEY="$API_KEY" \
                python3 "$_CC_SOCKET" "$family" "$stream" "$BZR_BIN" >"$_CC_DIR/socket.out" 2>"$_CC_DIR/socket.err"; then
                test_fail "lookup with a $family socket $stream failed: $(head -c 400 "$_CC_DIR/socket.err")"
                return 1
            fi
            if ! jq -e '.data.auth_mode == "api_key"' "$_CC_DIR/socket.out" >/dev/null; then
                test_fail "lookup with a $family socket $stream did not authenticate with the helper key"
                return 1
            fi
            if [[ $(wc -l <"$_CC_CALLS") -ne $((calls + 1)) ]]; then
                test_fail "lookup with a $family socket $stream did not run the helper once"
                return 1
            fi
        done
    done
}
test_begin "credential-command-socket-streams" "helper launches when stdin, stdout or stderr is a Unix or TCP socket"
if _credential_socket_streams; then test_pass; fi
unset -f _credential_socket_streams
unset -f _credential_query_selection
unset -f _run_credential_fixture
unset _CC_DIR _CC_HELPER _CC_CALLS _CC_OK _CC_BAD _CC_SOCKET

# Shared diagnostic policy uses only a nonexistent synthetic login here. The
# payload and diagnostic spellings remain independently checked in unit tests.
test_begin "diagnostic-policy-rest-login-refusal" "REST refusal preserves useful diagnostics"
run_bzr config set-server diagnostic-policy --url "$BZ_URL"
if assert_success; then
  RUST_LOG=bzr=trace run_bzr --no-input --server diagnostic-policy --api rest \
    auth login --email diagnostic-fixture@example.test --password synthetic-diagnostic-password
  if assert_exit_code 4 && assert_stderr_json '.error.type' "api" &&
    assert_stderr_contains "Bugzilla API error:" &&
    assert_stderr_not_contains "synthetic-diagnostic-password"; then test_pass; fi
fi

test_begin "diagnostic-policy-xmlrpc-login-refusal" "XML-RPC refusal preserves useful diagnostics"
RUST_LOG=bzr=trace run_bzr --no-input --server diagnostic-policy --api xmlrpc \
  auth login --email diagnostic-fixture@example.test --password synthetic-diagnostic-password
if assert_exit_code 4 && assert_stderr_json '.error.type' "api" &&
  assert_stderr_contains "Bugzilla API error:" &&
  assert_stderr_not_contains "synthetic-diagnostic-password"; then test_pass; fi

test_begin "diagnostic-policy-rest-credentialless" "REST credentialless payload and logs remain useful"
RUST_LOG=bzr=debug run_bzr --server-url "$BZ_URL" --api rest server info
if assert_success && assert_json_exists '.version' &&
  assert_stderr_contains "created Bugzilla client"; then test_pass; fi

test_begin "diagnostic-policy-xmlrpc-credentialless" "XML-RPC credentialless payload and logs remain useful"
RUST_LOG=bzr=debug run_bzr --server-url "$BZ_URL" --api xmlrpc server info
if assert_success && assert_json_exists '.version' &&
  assert_stderr_contains "XML-RPC call"; then test_pass; fi

_check_auth_mutation_results() {
    local format config
    for format in json ndjson; do
        config="$FUNC_CONFIG_DIR/auth-marker-$format.toml"
        run_bzr --config "$config" config set-server result-auth --url "$BZ_URL"
        assert_success || return 1
        run_bzr_raw --config "$config" --server result-auth --api rest --output "$format" \
            auth login --email "$ADMIN_EMAIL" --password "$ADMIN_PASSWORD"
        assert_success || return 1
        assert_json '.resource' auth || return 1
        assert_json '.action' logged-in || return 1
        assert_json '.server' result-auth || return 1
        assert_json 'keys | sort | join(",")' action,resource,server || return 1
        if [[ "$format" == ndjson ]]; then
            assert_ndjson_line_count 1 || return 1
            assert_raw_json 'has("schema_version")' false || return 1
        fi
        run_bzr_raw --config "$config" --server result-auth --api rest --output "$format" \
            auth logout
        assert_success || return 1
        assert_json '.resource' auth || return 1
        assert_json '.action' logged-out || return 1
        assert_json '.server' result-auth || return 1
        assert_json 'keys | sort | join(",")' action,resource,server || return 1
        if [[ "$format" == ndjson ]]; then
            assert_ndjson_line_count 1 || return 1
            assert_raw_json 'has("schema_version")' false || return 1
        fi
    done
}
test_begin "auth-mutation-results-no-credentials" "auth result formats exclude credentials"
if _check_auth_mutation_results; then test_pass; fi
unset -f _check_auth_mutation_results

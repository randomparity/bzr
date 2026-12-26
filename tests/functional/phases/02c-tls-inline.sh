# 02c-tls-inline
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants and shared fixture inputs).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 2c: Ad-hoc TLS trust flags (HTTPS fixture, issue #406)
# ══════════════════════════════════════════════════════════════════════
# Exercise the stateless --server-tls-* trust controls against a real Bugzilla
# server fronted by a TLS-terminating reverse proxy (tls-proxy.py). The
# clap-level mutual-exclusion and require---server-url checks live in
# 17b-arg-validation.sh (tests 125b/125c) and are not duplicated here.
echo "── Phase 2c: Ad-hoc TLS trust flags ────────────────────────"

if ! tls_tools_available; then
    test_begin "https-fixture-tools-unavailable" "ad-hoc TLS HTTPS fixture"
    test_skip "requires python3, openssl, and curl"
    echo ""
    return 0
fi

if ! tls_fixture_start "$BZ_PORT"; then
    test_begin "https-fixture-start-failed" "ad-hoc TLS HTTPS fixture"
    test_fail "TLS reverse proxy did not become ready"
    echo ""
    return 0
fi


TLS_URL="https://127.0.0.1:${TLS_PORT}"

# Snapshot the isolated config to prove no ad-hoc TLS option persists state.
_tls_cfg="${XDG_CONFIG_HOME}/bzr/config.toml"
_tls_cfg_existed=0
if [[ -f "$_tls_cfg" ]]; then
    _tls_cfg_existed=1
    cp "$_tls_cfg" "${TLS_FIXTURE_DIR}/config.snapshot"
fi

# stdin is redirected from /dev/null on each call so the non-interactive
# TOFU/rotation prompts never block when the suite is run from a terminal.

test_begin "server-tls-insecure-accepts-self-signed-cert" "--server-tls-insecure accepts self-signed cert"
run_bzr_raw --json --server-url "$TLS_URL" --server-tls-insecure server info </dev/null
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "server-tls-ca-cert-trusts-the-provided-ca" "--server-tls-ca-cert trusts the provided CA"
run_bzr_raw --json --server-url "$TLS_URL" --server-tls-ca-cert "$TLS_CA_CERT" server info </dev/null
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "server-tls-ca-cert-verifies-localhost-dns-name" "--server-tls-ca-cert verifies a DNS name"
run_bzr_raw --json --server-url "https://localhost:${TLS_PORT}" \
    --server-tls-ca-cert "$TLS_CA_CERT" server info </dev/null
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "server-tls-pin-sha256-accepts-the-correct-pin" "--server-tls-pin-sha256 accepts the correct pin"
run_bzr_raw --json --server-url "$TLS_URL" --server-tls-pin-sha256 "$TLS_GOOD_PIN" server info </dev/null
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "server-tls-pin-sha256-rejects-a-wrong-pin" "--server-tls-pin-sha256 rejects a wrong pin"
run_bzr_raw --json --server-url "$TLS_URL" \
    --server-tls-pin-sha256 "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=" \
    server info </dev/null
# Contract: a wrong pin is rejected — non-zero exit and no version payload. The
# exact code is currently 5 (transport error), not the issue's stated 13; see
# the design spec. We assert rejection without hard-coding the number. On
# rejection bzr writes the error to stderr and leaves stdout empty, so the
# version field must be absent.
if assert_failure; then
    if [[ -z "$(jq -r '.version // empty' "$BZR_STDOUT" 2>/dev/null)" ]]; then
        test_pass
    else
        test_fail "wrong pin unexpectedly returned a version payload"
    fi
fi

test_begin "server-tls-pin-now-pins-the-presented-cert-for-the-run" "--server-tls-pin-now pins the presented cert for the run"
run_bzr_raw --no-input --json --server-url "$TLS_URL" --server-tls-pin-now server info </dev/null
if assert_success && assert_json_exists '.version'; then test_pass; fi

test_begin "no-input-default-hybrid-login-refuses-pin" "no-input Hybrid login refuses pin"
_tls_no_input_config="${TLS_FIXTURE_DIR}/no-input-login.toml"
printf '%s\n' \
  'default_server = "no-input-profile"' \
  '[servers.no-input-profile]' \
  "url = \"$TLS_URL\"" \
  'api_mode = "hybrid"' \
  'tls_pin_sha256 = "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="' \
  >"$_tls_no_input_config"
chmod 600 "$_tls_no_input_config"
cp "$_tls_no_input_config" "${TLS_FIXTURE_DIR}/no-input-login.snapshot"
run_bzr --no-input --retry 1 --config "$_tls_no_input_config" auth login \
  --email synthetic@example.test --password synthetic-fixture-secret </dev/null
if assert_exit_code 13 && assert_stderr_contains 'no-input-profile' &&
  assert_stderr_not_contains 'synthetic-fixture-secret'; then
  if cmp -s "$_tls_no_input_config" "${TLS_FIXTURE_DIR}/no-input-login.snapshot"; then
    test_pass
  else
    test_fail "pin refusal changed the saved profile"
  fi
fi

test_begin "ad-hoc-tls-options-do-not-persist-config" "ad-hoc TLS options do not persist config"
_tls_cfg_ok=1
if [[ "$_tls_cfg_existed" -eq 1 ]]; then
    if [[ ! -f "$_tls_cfg" ]] || ! cmp -s "${TLS_FIXTURE_DIR}/config.snapshot" "$_tls_cfg"; then
        _tls_cfg_ok=0
    fi
elif [[ -f "$_tls_cfg" ]]; then
    _tls_cfg_ok=0
fi
if [[ "$_tls_cfg_ok" -eq 1 ]]; then
    test_pass
else
    test_fail "config.toml changed after ad-hoc TLS runs"
fi

test_begin "untrusted-cert-hint-keeps-its-lines" "the TLS trust hint renders multi-line, not escaped \\n"
# With no trust flag and no interactive answer, the TOFU prompt reaches EOF and
# bzr fails with the "TLS certificate not trusted" error. Its body is a
# bzr-authored, indented, multi-line remediation hint that reaches the terminal
# through main.rs's `error: …` rendering — the one place terminal-control
# escaping is applied to a whole BzrError display. Escaping it in one call turns
# every newline into a literal \n and collapses the hint to one line (ADR 0070),
# so this asserts the line structure a real untrusted cert produces, which no
# wiremock fixture can reach.
run_bzr_raw --output table --server-url "$TLS_URL" server info </dev/null
if assert_failure &&
    assert_stderr_contains 'TLS certificate not trusted' &&
    assert_stderr_contains '^  bzr config set-server <NAME> --tls-insecure$' &&
    assert_stderr_contains '^  bzr config set-server <NAME> --tls-pin-sha256 <PIN>$' &&
    assert_stderr_not_contains '\\n'; then
    test_pass
fi

for _redirect in same scheme port; do
  case "$_redirect" in
  same)
    test_begin "tls-redirect-same-origin" "TLS redirect stays within origin"
    ;;
  scheme)
    test_begin "tls-redirect-rejects-scheme-change" "TLS redirect rejects scheme change"
    _redirect_origin="${TLS_URL/https:/http:}"
    ;;
  port)
    test_begin "tls-redirect-rejects-port-change" "TLS redirect rejects port change"
    _redirect_origin="${BZ_URL/http:/https:}"
    ;;
  esac
  run_bzr_raw --json --api rest --server-url "${TLS_URL}/redirect-${_redirect}" \
    --server-tls-ca-cert "$TLS_CA_CERT" server info </dev/null
  if [[ "$_redirect" == same ]]; then
    if assert_success && assert_json_exists '.version'; then test_pass; fi
  elif assert_failure && assert_stderr_contains 'cross-origin redirect' &&
    assert_stderr_not_contains 'redirect-probe'; then
    if grep -Fq -- \
      "refusing to follow cross-origin redirect to $_redirect_origin (would leak credentials)" \
      "$BZR_STDERR"; then
      test_pass
    else
      test_fail "redirect diagnostic does not name the expected fixture origin"
    fi
  fi
done

# The HTTP origin upgrades to HTTPS on the same effective port. No TLS
# listener is needed: the redirect must be rejected before connecting to it.
_tls_upgrade_ready=$(new_proxy_log ready)
_tls_upgrade_log=$(new_proxy_log upgrade)
python3 "$SCRIPT_DIR/tls-upgrade.py" >"$_tls_upgrade_ready" 2>"$_tls_upgrade_log" &
_tls_upgrade_pid=$!
trap 'stop_fixture_process "$_tls_upgrade_pid"; phase_cleanup' EXIT
_tls_upgrade_port=""
if wait_for_proxy_port "$_tls_upgrade_pid" "$_tls_upgrade_ready" _tls_upgrade_port; then
  for _upgrade_auth in public credential; do
    case "$_upgrade_auth" in
    public)
      test_begin "tls-redirect-upgrade-public" "HTTP upgrade explains HTTPS setup without credentials"
      ;;
    credential)
      test_begin "tls-redirect-upgrade-credential" "HTTP upgrade explains HTTPS setup with credentials"
      ;;
    esac
    _upgrade_args=(--json --api rest)
    if [[ "$_upgrade_auth" == credential ]]; then
      export BZR_TLS_UPGRADE_KEY=synthetic-request-secret
      _upgrade_args+=(--server-api-key-env BZR_TLS_UPGRADE_KEY)
    fi
    run_bzr_raw "${_upgrade_args[@]}" --server-url "http://127.0.0.1:${_tls_upgrade_port}" \
      server info </dev/null
    if assert_exit_code 5 && assert_stderr_json '.error.type' http &&
      assert_stderr_contains "redirect to https://127.0.0.1:${_tls_upgrade_port}" &&
      assert_stderr_contains 'configure the server URL with https://' &&
      assert_stderr_not_contains 'synthetic-' && assert_stderr_not_contains '/private'; then
      test_pass
    fi
  done
else
  test_begin "tls-redirect-upgrade-fixture" "HTTP upgrade fixture starts"
  test_fail "HTTP upgrade fixture did not become ready"
fi
stop_fixture_process "$_tls_upgrade_pid"
trap phase_cleanup EXIT
unset BZR_TLS_UPGRADE_KEY

test_begin "tls-redirect-prefix-segment-boundary" "Similar TLS route names reach the backend"
run_bzr_raw --json --api rest --server-url "${TLS_URL}/redirect-same-extra" \
  --server-tls-ca-cert "$TLS_CA_CERT" server info </dev/null
if assert_failure && assert_stderr_contains 'HTTP 404'; then test_pass; fi

test_begin "tls-redirect-body-closes-connection" "TLS redirect closes an unread body connection"
_tls_redirect_headers="${TLS_FIXTURE_DIR}/redirect.headers"
if _tls_redirect_status=$(curl --disable --noproxy '*' --silent --show-error --max-time 10 \
  --cacert "$TLS_CA_CERT" --dump-header "$_tls_redirect_headers" --output /dev/null \
  --write-out '%{http_code}' --data 'fixture' "${TLS_URL}/redirect-same/rest/version"); then
  if [[ "$_tls_redirect_status" == 302 ]] &&
    grep -Fqx $'Connection: close\r' "$_tls_redirect_headers"; then
    test_pass
  else
    test_fail "Expected HTTP 302 with a closed body-bearing connection"
  fi
else
  test_fail "TLS fixture POST request failed"
fi
# Use a separate saved config so these replacement tests cannot alter later phases.
_tls_ack_config="${TLS_FIXTURE_DIR}/ack.toml"
test_begin "saved-tls-default-warning" "saved insecure server warns without acknowledgment"
run_bzr --config "$_tls_ack_config" config set-server ack --url "$TLS_URL" --tls-insecure
if assert_success; then
    run_bzr --config "$_tls_ack_config" --server ack server info </dev/null
    if assert_success && assert_json_exists '.version' &&
        assert_stderr_contains 'TLS certificate verification disabled'; then
        cp "$BZR_STDOUT" "${TLS_FIXTURE_DIR}/default-output.json"
        test_pass
    fi
fi

test_begin "saved-tls-acknowledged-warning" "acknowledgment suppresses only the TLS warning"
run_bzr --config "$_tls_ack_config" config set-server ack --url "$TLS_URL" \
    --tls-insecure --tls-insecure-acknowledged
if assert_success; then
    run_bzr --config "$_tls_ack_config" --server ack -vv server info </dev/null
    if assert_success && assert_stderr_not_contains 'TLS certificate verification disabled' &&
        assert_stderr_contains 'created Bugzilla client'; then
        if cmp -s "$BZR_STDOUT" "${TLS_FIXTURE_DIR}/default-output.json"; then
            test_pass
        else
            test_fail "acknowledgment changed server info stdout"
        fi
    fi
fi

test_begin "saved-tls-acknowledgment-isolation" "another named server still warns"
run_bzr --config "$_tls_ack_config" config set-server other --url "$TLS_URL" --tls-insecure
if assert_success; then
    run_bzr --config "$_tls_ack_config" --server other server info </dev/null
    if assert_success && assert_stderr_contains 'TLS certificate verification disabled'; then test_pass; fi
fi

test_begin "inline-tls-cannot-inherit-acknowledgment" "inline server still warns with acknowledged saved config"
run_bzr --config "$_tls_ack_config" --server-url "$TLS_URL" --server-tls-insecure server info </dev/null
if assert_success && assert_stderr_contains 'TLS certificate verification disabled'; then test_pass; fi

test_begin "saved-tls-acknowledgment-revocation" "replacement without acknowledgment restores warning"
run_bzr --config "$_tls_ack_config" config set-server ack --url "$TLS_URL" --tls-insecure
if assert_success; then
    run_bzr --config "$_tls_ack_config" --server ack server info </dev/null
    if assert_success && assert_stderr_contains 'TLS certificate verification disabled'; then test_pass; fi
fi

test_begin "credentialed-tls-acknowledgment" "credentialed HTTPS preserves diagnostics and stdout"
run_bzr --config "$_tls_ack_config" config set-server ack --url "$TLS_URL" \
    --api-key "$API_KEY" --email "$ADMIN_EMAIL" --tls-insecure --tls-insecure-acknowledged
if assert_success; then
    run_bzr --config "$_tls_ack_config" --server ack -vv server info </dev/null
    if assert_success && assert_json_exists '.version' &&
        assert_stderr_not_contains 'TLS certificate verification disabled' &&
        assert_stderr_contains 'created Bugzilla client'; then test_pass; fi
fi

# Warm detection caches before taking the byte snapshot, since a saved profile's
# first connection may persist its API mode and server version.
_tls_pin_config="${TLS_FIXTURE_DIR}/saved-pin.toml"
test_begin "saved-tls-pin-preserves-warmed-config" "saved pin preserves warmed config"
run_bzr --config "$_tls_pin_config" config set-server pinned --url "$TLS_URL" \
    --tls-pin-sha256 "$TLS_GOOD_PIN"
if assert_success; then
    run_bzr --config "$_tls_pin_config" --server pinned server info </dev/null
    if assert_success && assert_json_exists '.version'; then
        cp "$_tls_pin_config" "${TLS_FIXTURE_DIR}/saved-pin.snapshot"
        run_bzr --config "$_tls_pin_config" --server pinned server info </dev/null
        if assert_success && assert_json_exists '.version'; then
            if cmp -s "$_tls_pin_config" "${TLS_FIXTURE_DIR}/saved-pin.snapshot"; then
                test_pass
            else
                test_fail "saved-pin connection changed warmed config"
            fi
        fi
    fi
fi

# Cached probe policy (ADR 0141). The proxy logs one `METHOD PATH` line per
# forwarded request; a request whose handshake fails never reaches the log.
test_begin "saved-tls-pin-probes-cached-endpoint" "cached pinned server probes before the command"
: >"$TLS_REQUEST_LOG"
run_bzr --config "$_tls_pin_config" --server pinned server info </dev/null
if assert_success && assert_json_exists '.version'; then
    if [[ $(head -n 1 "$TLS_REQUEST_LOG") == "HEAD /" ]] && grep -q '^GET ' "$TLS_REQUEST_LOG"; then
        test_pass
    else
        test_fail "expected HEAD / before the command's requests: $(tr '\n' ' ' <"$TLS_REQUEST_LOG")"
    fi
fi

_tls_ca_config="${TLS_FIXTURE_DIR}/saved-ca.toml"
test_begin "saved-tls-ca-cert-skips-cached-probe" "cached custom-CA server skips the probe"
run_bzr --config "$_tls_ca_config" config set-server ca --url "$TLS_URL" --tls-ca-cert "$TLS_CA_CERT"
if assert_success; then
    run_bzr --config "$_tls_ca_config" --server ca server info </dev/null
    if ! assert_success; then
        :
    elif ! grep -q '^api_mode = ' "$_tls_ca_config"; then
        # Positive control: without a saved mode the next run re-detects instead.
        test_fail "warming did not record an API mode, so the next run is not cached"
    else
        : >"$TLS_REQUEST_LOG"
        run_bzr --config "$_tls_ca_config" --server ca server info </dev/null
        if assert_success && assert_json_exists '.version'; then
            if grep -q '^HEAD ' "$TLS_REQUEST_LOG"; then
                test_fail "cached custom-CA server sent a HEAD probe"
            elif ! grep -q '^GET ' "$TLS_REQUEST_LOG"; then
                test_fail "request log recorded no command request"
            else
                test_pass
            fi
        fi
    fi
fi

test_begin "saved-tls-rotated-pin-refused-before-command" "rotated pin is refused before any request"
_tls_rotated_config="${TLS_FIXTURE_DIR}/saved-pin-rotated.toml"
_tls_stale_pin="sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
sed "s|^tls_pin_sha256 = .*|tls_pin_sha256 = \"${_tls_stale_pin}\"|" \
    "$_tls_pin_config" >"$_tls_rotated_config"
chmod 600 "$_tls_rotated_config"
if ! grep -qF "$_tls_stale_pin" "$_tls_rotated_config"; then
    test_fail "could not replace the saved pin in the copied config"
else
    : >"$TLS_REQUEST_LOG"
    run_bzr --config "$_tls_rotated_config" --server pinned server info </dev/null
    if assert_failure && assert_stderr_contains 'certificate rotation rejected'; then
        if [[ -s $TLS_REQUEST_LOG ]]; then
            test_fail "a request passed the rotated pin: $(tr '\n' ' ' <"$TLS_REQUEST_LOG")"
        else
            test_pass
        fi
    fi
fi

test_begin "saved-tls-default-trust-prompts-before-command" "cached default-trust server reaches first use first"
_tls_default_config="${TLS_FIXTURE_DIR}/saved-default.toml"
printf '[servers.plain]\nurl = "%s"\napi_mode = "rest"\n' "$TLS_URL" >"$_tls_default_config"
chmod 600 "$_tls_default_config"
: >"$TLS_REQUEST_LOG"
run_bzr --config "$_tls_default_config" --server plain server info </dev/null
if assert_failure && assert_stderr_contains 'TLS certificate not trusted'; then
    # The one logged request is the first-use certificate capture, not the command.
    if [[ $(cat "$TLS_REQUEST_LOG") == "HEAD /" ]]; then
        test_pass
    else
        test_fail "expected only the certificate-capture HEAD /: $(tr '\n' ' ' <"$TLS_REQUEST_LOG")"
    fi
fi

test_begin "tls-first-use-sends-only-the-origin" "an untrusted server gets no login or path of its URL"
_tls_login_url="https://fixture-user:fixture-pass@127.0.0.1:${TLS_PORT}/private?token=fixture-query"
printf '[servers.login]\nurl = "%s"\napi_mode = "rest"\n' "$_tls_login_url" >"$_tls_default_config"
_tls_first_use_ok=1
for _tls_first_use in saved inline; do
    : >"$TLS_REQUEST_LOG"
    if [[ "$_tls_first_use" == saved ]]; then
        run_bzr -vvv --config "$_tls_default_config" --server login server info </dev/null
    else
        run_bzr_raw -vvv --server-url "$_tls_login_url" server info </dev/null
    fi
    if ! assert_failure || ! assert_stderr_contains 'TLS certificate not trusted' ||
        ! assert_stdout_not_contains 'fixture-' || ! assert_stderr_not_contains 'fixture-'; then
        _tls_first_use_ok=0
        break
    fi
    if [[ $(cat "$TLS_REQUEST_LOG") != "HEAD /" ]]; then
        test_fail "expected only HEAD / ($_tls_first_use): $(tr '\n' ' ' <"$TLS_REQUEST_LOG")"
        _tls_first_use_ok=0
        break
    fi
done
if [[ "$_tls_first_use_ok" -eq 1 ]]; then test_pass; fi

# Keep the chain trusted while changing only the leaf's DNS identity. Connecting
# to localhost requires no extra DNS alias and keeps resolution out of cargo tests.
_tls_cleanup
test_begin "server-tls-ca-cert-rejects-wrong-dns-name" "--server-tls-ca-cert rejects a wrong DNS name"
if tls_fixture_start "$BZ_PORT" "wrong-name.invalid"; then
    run_bzr_raw --output table --server-url "https://localhost:${TLS_PORT}" \
        --server-tls-ca-cert "$TLS_CA_CERT" server info </dev/null
    if assert_failure &&
        assert_stderr_contains 'certificate not valid for name' &&
        assert_stderr_contains 'localhost'; then
        test_pass
    fi
else
    test_fail "wrong-name TLS reverse proxy did not become ready"
fi

# Release the TLS fixture before returning.
_tls_cleanup
echo ""

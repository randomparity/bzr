# 01-config
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 1: Config Commands (no network needed)
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 1: Config Commands ────────────────────────────────"

test_begin "config-set-server-test" "config set-server test"
run_bzr config set-server test --url "$BZ_URL" --api-key "$API_KEY" --auth-method query_param --email "$ADMIN_EMAIL"
if assert_success; then test_pass; fi

test_begin "config-show" "config show"
run_bzr config show
if assert_success; then test_pass; fi

test_begin "config-set-server-alt" "config set-server alt"
run_bzr config set-server alt --url "http://localhost:9999" --api-key "fake-key-for-alt-server"
if assert_success; then test_pass; fi

test_begin "config-set-server-auto-detect" "config set-server auto-detect"
run_bzr config set-server auto --url "$BZ_URL" --api-key "$API_KEY" --email "$ADMIN_EMAIL"
if assert_success; then test_pass; fi

test_begin "config-set-server-public-without-credentials" "config set-server public without credentials"
run_bzr config set-server public --url "$BZ_URL"
if assert_success; then
    run_bzr config show
    if assert_json '.servers.public.url' "$BZ_URL" &&
        assert_json '.servers.public.api_key_source' "none"; then test_pass; fi
fi

_IMPORT_DIR=$(mktemp -d /tmp/bzr-func-bugzillarc.XXXXXX)
_IMPORT_RC="$_IMPORT_DIR/bugzillarc"
_IMPORT_CONFIG="$_IMPORT_DIR/config.toml"
printf '[DEFAULT]\nurl=%s\napi_key=%s\nuser=fixture-user\npassword=fixture-password\ncert=fixture.pem\n' \
    "$BZ_URL" "$API_KEY" >"$_IMPORT_RC"

test_begin "config-import-bugzillarc-api-key-only" "config import-bugzillarc imports API key only"
run_bzr --config "$_IMPORT_CONFIG" config import-bugzillarc --path "$_IMPORT_RC"
if assert_success && assert_json '.resource' 'config' &&
    assert_json '.action' 'imported' && assert_json '.imported' '1' &&
    assert_json '.unsupported_password_credentials' '1' &&
    assert_json '.unsupported_certificates' '1'; then
    run_bzr --config "$_IMPORT_CONFIG" config show
    if assert_success &&
        jq -e --arg url "$BZ_URL" '[.servers[] | select(.url == $url)][0].api_key_source == "inline"' \
            "$BZR_STDOUT" >/dev/null &&
        ! grep -Fq 'token =' "$_IMPORT_CONFIG" &&
        ! grep -Fq 'fixture-user' "$_IMPORT_CONFIG" &&
        ! grep -Fq 'fixture-password' "$_IMPORT_CONFIG"; then
        test_pass
    fi
fi
rm -rf "$_IMPORT_DIR"
unset _IMPORT_DIR _IMPORT_RC _IMPORT_CONFIG

_SECTION_IMPORT_DIR=$(mktemp -d /tmp/bzr-func-bugzillarc-sections.XXXXXX)
_SECTION_IMPORT_RC="$_SECTION_IMPORT_DIR/bugzillarc"
_SECTION_IMPORT_CONFIG="$_SECTION_IMPORT_DIR/config.toml"
printf '[DEFAULT]\napi_key=shared-key\nuser=fixture-user\npassword=fixture-password\n[%s]\napi_key=%s\n[http://second.invalid]\n' \
    "$BZ_URL" "$API_KEY" >"$_SECTION_IMPORT_RC"

test_begin "config-import-bugzillarc-url-sections" "config import-bugzillarc imports explicit URL sections"
run_bzr --config "$_SECTION_IMPORT_CONFIG" config import-bugzillarc --path "$_SECTION_IMPORT_RC"
if assert_success && assert_json '.imported' '2' &&
    assert_json '.unsupported_password_credentials' '0'; then
    run_bzr --config "$_SECTION_IMPORT_CONFIG" config show
    if assert_success &&
        jq -e --arg first "$BZ_URL" '[.servers[] | select(.url == $first)][0].api_key_source == "inline"' \
            "$BZR_STDOUT" >/dev/null &&
        jq -e '[.servers[] | select(.url == "http://second.invalid")][0].api_key_source == "none"' \
            "$BZR_STDOUT" >/dev/null &&
        ! grep -Fq 'shared-key' "$_SECTION_IMPORT_CONFIG" &&
        ! grep -Fq 'fixture-user' "$_SECTION_IMPORT_CONFIG" &&
        ! grep -Fq 'fixture-password' "$_SECTION_IMPORT_CONFIG"; then
        test_pass
    fi
fi
rm -rf "$_SECTION_IMPORT_DIR"
unset _SECTION_IMPORT_DIR _SECTION_IMPORT_RC _SECTION_IMPORT_CONFIG

_SECTION_CREDENTIAL_DIR=$(mktemp -d /tmp/bzr-func-bugzillarc-section-credentials.XXXXXX)
_SECTION_CREDENTIAL_RC="$_SECTION_CREDENTIAL_DIR/bugzillarc"
_SECTION_CREDENTIAL_CONFIG="$_SECTION_CREDENTIAL_DIR/config.toml"
printf '[https://user:password@third.invalid]\napi_key=ignored\n' >"$_SECTION_CREDENTIAL_RC"

test_begin "config-import-bugzillarc-url-section-credentials" "config import-bugzillarc rejects URL credentials"
run_bzr --config "$_SECTION_CREDENTIAL_CONFIG" config import-bugzillarc --path "$_SECTION_CREDENTIAL_RC"
if assert_failure && assert_stderr_contains "must not contain credentials" &&
    [[ ! -e "$_SECTION_CREDENTIAL_CONFIG" ]]; then
    test_pass
fi
rm -rf "$_SECTION_CREDENTIAL_DIR"
unset _SECTION_CREDENTIAL_DIR _SECTION_CREDENTIAL_RC _SECTION_CREDENTIAL_CONFIG

# A made-up login in a server URL is refused when saved and never printed. No credentials.
_LOGIN_DIR=$(mktemp -d /tmp/bzr-func-url-login.XXXXXX)
_LOGIN_CONFIG="$_LOGIN_DIR/config.toml"
_LOGIN_URL="http://fixture-user:fixture-pass@${BZ_URL#http://}"

_login_not_printed() {
    assert_stdout_not_contains "fixture-user" && assert_stdout_not_contains "fixture-pass" &&
        assert_stderr_not_contains "fixture-user" && assert_stderr_not_contains "fixture-pass"
}

test_begin "config-url-login-refused" "saving a server URL with a login is refused"
printf '[servers.plain]\nurl = "%s"\n' "$BZ_URL" >"$_LOGIN_CONFIG"
cp "$_LOGIN_CONFIG" "$_LOGIN_DIR/before.toml"
printf '[DEFAULT]\nurl=%s\n' "$_LOGIN_URL" >"$_LOGIN_DIR/bugzillarc"
_LOGIN_OK=true
for _LOGIN_CASE in set update preview import doubled; do
    case "$_LOGIN_CASE" in
    doubled)
        run_bzr --config "$_LOGIN_CONFIG" config set-server new --url "https://$_LOGIN_URL"
        ;;
    set) run_bzr --config "$_LOGIN_CONFIG" config set-server new --url "$_LOGIN_URL" ;;
    update) run_bzr --config "$_LOGIN_CONFIG" config update-server plain --url "$_LOGIN_URL" ;;
    preview)
        run_bzr --config "$_LOGIN_CONFIG" --dry-run config update-server plain --url "$_LOGIN_URL"
        ;;
    import)
        run_bzr --config "$_LOGIN_CONFIG" config import-bugzillarc --path "$_LOGIN_DIR/bugzillarc"
        ;;
    esac
    if ! assert_exit_code 7 || ! assert_stderr_contains "must not contain credentials" ||
        ! _login_not_printed; then
        _LOGIN_OK=false
        break
    fi
done
if [[ "$_LOGIN_OK" == true ]]; then
    if cmp -s "$_LOGIN_CONFIG" "$_LOGIN_DIR/before.toml"; then
        test_pass
    else
        test_fail "a refused URL changed the configuration"
    fi
fi

printf 'default_server = "old"\n[servers.old]\nurl = "%s"\n' "$_LOGIN_URL" >"$_LOGIN_CONFIG"
test_begin "config-url-login-stored-profile" "a stored URL with a login stays editable and is not printed"
run_bzr --config "$_LOGIN_CONFIG" config update-server old --email fixture@example.test
if assert_success && _login_not_printed && assert_file_contains "$_LOGIN_CONFIG" "$_LOGIN_URL"; then
    run_bzr --config "$_LOGIN_CONFIG" config show
    if assert_success && assert_json '.servers.old.url' "$BZ_URL" && _login_not_printed; then
        test_pass
    fi
fi

test_begin "config-url-login-web-link" "bug view --web prints links without the login"
run_bzr --config "$_LOGIN_CONFIG" bug view 1 --web
if assert_success && assert_json '.[0].url' "$BZ_URL/show_bug.cgi?id=1" && _login_not_printed; then
    run_bzr --server-url "$_LOGIN_URL" bug view 1 --web
    if assert_success && assert_json '.[0].url' "$BZ_URL/show_bug.cgi?id=1" &&
        _login_not_printed; then test_pass; fi
fi

test_begin "config-url-login-connect-error" "a connection error does not print the login"
run_bzr -vvv --server-url "http://fixture-user:fixture-pass@127.0.0.1:1" server info
if assert_exit_code 5 && assert_stderr_contains "http://127.0.0.1:1/rest/version)" && _login_not_printed; then
    test_pass
fi

test_begin "config-url-login-doubled-scheme" "a stored URL with a doubled scheme does not print its login"
printf 'default_server = "old"\n[servers.old]\nurl = "%s"\n' "https://$_LOGIN_URL" >"$_LOGIN_CONFIG"
run_bzr --config "$_LOGIN_CONFIG" config show
if assert_success && assert_json '.servers.old.url' "https://$BZ_URL" && _login_not_printed; then
    run_bzr --config "$_LOGIN_CONFIG" bug view 1 --web
    if assert_success && _login_not_printed; then test_pass; fi
fi

test_begin "config-url-query-hidden" "a saved query and fragment are kept, and output only marks them"
_LOGIN_URL="$BZ_URL/?token=fixture-user#fixture-pass"
run_bzr --config "$_LOGIN_CONFIG" config set-server extra --url "$_LOGIN_URL"
if assert_success && _login_not_printed && assert_file_contains "$_LOGIN_CONFIG" "$_LOGIN_URL"; then
    run_bzr --config "$_LOGIN_CONFIG" config show
    if assert_success && assert_json '.servers.extra.url' "$BZ_URL/?...#..." &&
        _login_not_printed; then
        run_bzr -vvv --server-url "http://127.0.0.1:1/?token=fixture-user#fixture-pass" server info
        if assert_exit_code 5 && assert_stderr_contains "http://127.0.0.1:1/?...#.../...)" &&
            _login_not_printed; then
            test_pass
        fi
    fi
fi
rm -rf "$_LOGIN_DIR"
unset _LOGIN_DIR _LOGIN_CONFIG _LOGIN_URL _LOGIN_OK _LOGIN_CASE
unset -f _login_not_printed

test_begin "config-set-default-alt" "config set-default alt"
run_bzr config set-default alt
if assert_success; then test_pass; fi

test_begin "config-set-default-test-restore" "config set-default test (restore)"
run_bzr config set-default test
if assert_success; then test_pass; fi

test_begin "config-set-default-nonexistent-expect-failure" "config set-default nonexistent (expect failure)"
run_bzr config set-default nonexistent
if assert_exit_code 3; then test_pass; fi

# ── config server lifecycle (remove/rename) — isolated sandbox so these
#    mutation tests don't disturb the suite's shared servers/default ──
_CFG_SBX=$(mktemp -d /tmp/bzr-func-cfgsbx.XXXXXX)
_CFG_FILE="$_CFG_SBX/config.toml"
run_bzr --config "$_CFG_FILE" config set-server keep --url "http://example.invalid:1"
run_bzr --config "$_CFG_FILE" config set-server other --url "http://example.invalid:2" --api-key k2
run_bzr --config "$_CFG_FILE" config set-default keep

test_begin "config-rename-server-happy" "config rename-server (happy)"
run_bzr --config "$_CFG_FILE" config rename-server other other2
if assert_success; then
    run_bzr --config "$_CFG_FILE" config show
    if assert_json_exists '.servers.other2' && assert_json '.servers.other' "null"; then test_pass; fi
fi

test_begin "config-remove-server-happy" "config remove-server (happy)"
run_bzr --config "$_CFG_FILE" config remove-server other2
if assert_success; then
    run_bzr --config "$_CFG_FILE" config show
    if assert_json '.servers.other2' "null"; then test_pass; fi
fi

test_begin "config-remove-server-nonexistent-exit-3" "config remove-server nonexistent (exit 3)"
run_bzr --config "$_CFG_FILE" config remove-server ghost
if assert_exit_code 3 && assert_stderr_contains "server 'ghost' not found"; then test_pass; fi

run_bzr --config "$_CFG_FILE" config set-server companion --url "http://example.invalid:3" --api-key k3
test_begin "config-remove-server-refuses-current-default-exit-3" "config remove-server refuses current default (exit 3)"
run_bzr --config "$_CFG_FILE" config remove-server keep
if assert_exit_code 3 && assert_stderr_contains "current default"; then
    run_bzr --config "$_CFG_FILE" config show
    if assert_success && assert_json '.default_server' "keep" &&
        assert_json '.servers.keep.api_key_source' "none" &&
        assert_json_exists '.servers.companion'; then test_pass; fi
fi

test_begin "config-rename-server-name-collision-exit-3" "config rename-server name collision (exit 3)"
run_bzr --config "$_CFG_FILE" config rename-server keep companion
if assert_exit_code 3 && assert_stderr_contains "already exists"; then test_pass; fi

test_begin "config-rename-server-updates-default-pointer" "config rename-server updates default pointer"
run_bzr --config "$_CFG_FILE" config rename-server keep keep2
if assert_success; then
    run_bzr --config "$_CFG_FILE" config show
    if assert_json '.default_server' "keep2"; then test_pass; fi
fi

# No secret is created: removing a shared reference must skip keyring access.
_CFG_SHARED_FILE="$_CFG_SBX/shared.toml"
cat >"$_CFG_SHARED_FILE" <<EOF
default_server = "keep"
[servers.keep]
url = "$BZ_URL"
api_key_keyring = { service = "bzr-functional-${_CFG_SBX##*/}", account = "inert" }
[servers.drop]
url = "$BZ_URL"
api_key_keyring = { service = "bzr-functional-${_CFG_SBX##*/}", account = "inert" }
[servers.public]
url = "$BZ_URL"
EOF

test_begin "config-remove-server-preserves-shared-keyring-reference" "remove shared reference"
run_bzr --config "$_CFG_SHARED_FILE" config remove-server drop
if assert_success; then
    run_bzr --config "$_CFG_SHARED_FILE" config show
    if assert_success && assert_json '.servers.drop' "null" &&
        assert_json '.servers.keep.api_key_source' "keyring" &&
        assert_json '.default_server' "keep"; then test_pass; fi
fi

test_begin "config-remove-server-credentialless" "remove credentialless profile"
run_bzr --config "$_CFG_SHARED_FILE" config remove-server public
if assert_success; then
    run_bzr --config "$_CFG_SHARED_FILE" config show
    if assert_success && assert_json '.servers.public' "null" &&
        assert_json '.servers.keep.api_key_source' "keyring" &&
        assert_json '.default_server' "keep"; then test_pass; fi
fi

# Restore sharing before both rename and unset; neither should access the native keyring.
cat >>"$_CFG_SHARED_FILE" <<EOF
[servers.clear]
url = "$BZ_URL"
api_key_keyring = { service = "bzr-functional-${_CFG_SBX##*/}", account = "inert" }
EOF

test_begin "config-rename-server-explicit-shared-account" "rename explicit shared account"
run_bzr --config "$_CFG_SHARED_FILE" config show
if assert_success && assert_json '.servers.keep.api_key_source' "keyring" &&
    assert_json '.servers.clear.api_key_source' "keyring"; then
    run_bzr --config "$_CFG_SHARED_FILE" config rename-server keep kept
    if assert_success; then
        run_bzr --config "$_CFG_SHARED_FILE" config show
        if assert_success && assert_json '.servers.kept.api_key_source' "keyring" &&
            assert_json '.servers.clear.api_key_source' "keyring" &&
            assert_json '.default_server' "kept"; then test_pass; fi
    fi
fi

test_begin "config-unset-keyring-preserves-shared-reference" "unset shared reference"
run_bzr_raw --config "$_CFG_SHARED_FILE" --output table config unset-keyring clear
if assert_success &&
    assert_stdout_contains "Shared keychain entry preserved for another configured server."; then
    run_bzr --config "$_CFG_SHARED_FILE" config show
    if assert_success && assert_json '.servers.clear.api_key_source' "none" &&
        assert_json '.servers.kept.api_key_source' "keyring"; then test_pass; fi
fi

# Each fixture retains a second reference so unset never opens the native keyring.
test_begin "config-unset-keyring-reports-default-snapshot" "report default status on unset"
_CFG_DEFAULT_OK=true
for _CFG_DEFAULT in clear keep none; do
    _CFG_DEFAULT_FILE="$_CFG_SBX/default-$_CFG_DEFAULT.toml"
    if [[ "$_CFG_DEFAULT" == none ]]; then
        : >"$_CFG_DEFAULT_FILE"
    else
        printf 'default_server = "%s"\n' "$_CFG_DEFAULT" >"$_CFG_DEFAULT_FILE"
    fi
    cat >>"$_CFG_DEFAULT_FILE" <<EOF
[servers.clear]
url = "$BZ_URL"
api_key_keyring = { service = "bzr-functional-${_CFG_SBX##*/}", account = "inert" }
[servers.keep]
url = "$BZ_URL"
api_key_keyring = { service = "bzr-functional-${_CFG_SBX##*/}", account = "inert" }
EOF
    _CFG_EXPECT_DEFAULT=false
    if [[ "$_CFG_DEFAULT" == clear ]]; then _CFG_EXPECT_DEFAULT=true; fi
    run_bzr --config "$_CFG_DEFAULT_FILE" config unset-keyring clear
    if ! { assert_success && assert_json '.is_default' "$_CFG_EXPECT_DEFAULT" &&
        assert_json '.url' "$BZ_URL"; }; then
        _CFG_DEFAULT_OK=false
    fi
done
if [[ "$_CFG_DEFAULT_OK" == true ]]; then test_pass; fi

# Missing source and destination: the configured reference must refuse before OS access.
cat >>"$_CFG_SHARED_FILE" <<EOF
[servers.source]
url = "$BZ_URL"
api_key_keyring = { service = "bzr-functional-${_CFG_SBX##*/}" }
[servers.protect]
url = "$BZ_URL"
api_key_keyring = { service = "bzr-functional-${_CFG_SBX##*/}", account = "destination" }
EOF

test_begin "config-rename-server-refuses-referenced-keyring-destination" "refuse referenced destination"
run_bzr --config "$_CFG_SHARED_FILE" config rename-server source destination
if assert_exit_code 12 && assert_stderr_contains "referenced by a configured server"; then
    run_bzr --config "$_CFG_SHARED_FILE" config show
    if assert_success && assert_json_exists '.servers.source' &&
        assert_json '.servers.destination' "null"; then test_pass; fi
fi

# Partial edits use an isolated config; credentials below belong to the test container.
_UPDATE_CONFIG="$_CFG_SBX/update.toml"
run_bzr --config "$_UPDATE_CONFIG" config set-server editable --url "$BZ_URL" \
  --api-key "$API_KEY" --auth-method query_param
run_bzr --config "$_UPDATE_CONFIG" config set-server public --url "$BZ_URL"

test_begin "config-update-server-preserves-credential" "partial edit preserves credentials"
run_bzr --config "$_UPDATE_CONFIG" config update-server editable --email "$ADMIN_EMAIL"
if assert_success && assert_json '.action' updated && assert_json '.resource' server; then
    run_bzr --config "$_UPDATE_CONFIG" config show
    if assert_success && assert_json '.servers.editable.email' "$ADMIN_EMAIL" &&
        assert_json '.servers.editable.api_key_source' inline &&
        assert_json '.default_server' editable; then test_pass; fi
fi

test_begin "config-update-server-credentialless" "partial edit supports credentialless profile"
run_bzr --config "$_UPDATE_CONFIG" config update-server public --email public@example.test
if assert_success; then
    run_bzr --config "$_UPDATE_CONFIG" config show
    if assert_success && assert_json '.servers.public.email' public@example.test &&
        assert_json '.servers.public.api_key_source' none; then test_pass; fi
fi

test_begin "config-update-server-dry-run-unchanged" "preview preserves config bytes"
cp "$_UPDATE_CONFIG" "$_CFG_SBX/update-before.toml"
run_bzr --config "$_UPDATE_CONFIG" --dry-run config update-server editable --clear credentials \
  --email preview@example.test
if assert_success && assert_json '.action' dry-run && assert_json '.changes.updated_fields[0]' email &&
    assert_json '.changes.cleared_fields[0]' credentials; then
    if cmp -s "$_UPDATE_CONFIG" "$_CFG_SBX/update-before.toml"; then
        test_pass
    else
        test_fail "dry-run changed configuration bytes"
    fi
fi

test_begin "config-update-server-endpoint-refuses-retained-credential" "endpoint disposition"
run_bzr --config "$_UPDATE_CONFIG" config update-server editable --url https://new.example.test
if assert_exit_code 7 && assert_stderr_contains "credentials"; then
    if cmp -s "$_UPDATE_CONFIG" "$_CFG_SBX/update-before.toml"; then
        test_pass
    else
        test_fail "rejected endpoint edit changed configuration bytes"
    fi
fi

test_begin "config-update-server-clear-local-credentials" "clear local credentials only"
run_bzr --config "$_UPDATE_CONFIG" config update-server editable --clear credentials
if assert_success; then
    run_bzr --config "$_UPDATE_CONFIG" config show
    if assert_success && assert_json '.servers.editable.api_key_source' none &&
        assert_json '.servers.editable.email' "$ADMIN_EMAIL"; then test_pass; fi
fi

test_begin "config-update-server-missing-exit-two" "missing profile returns NotFound"
run_bzr --config "$_UPDATE_CONFIG" config update-server missing --email missing@example.test
if assert_exit_code 2; then test_pass; fi

_UPDATE_PRIVATE_CONFIG="$_CFG_SBX/update-private.toml"
cat >"$_UPDATE_PRIVATE_CONFIG" <<EOF
[servers.private]
url = "https://user:url-secret@output.example.invalid/team?token=query-secret"
api_key = "old-synthetic"
api_mode = "rest"
tls_pin_sha256 = "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
EOF

test_begin "config-update-server-json-private-url" "JSON update omits the saved URL"
run_bzr --config "$_UPDATE_PRIVATE_CONFIG" config update-server private \
  --api-key-env NEW_KEY --clear tls-pin-sha256
if assert_success && assert_json 'has("url")' false && assert_json '.action' updated; then
  if grep -Eq '^api_mode[[:space:]]*=[[:space:]]*"rest"[[:space:]]*$' \
    "$_UPDATE_PRIVATE_CONFIG"; then
    test_pass
  else
    test_fail "combined edit dropped the explicit API mode"
  fi
fi

test_begin "config-update-server-ndjson-private-url" "NDJSON update omits the saved URL"
run_bzr_raw --output ndjson --config "$_UPDATE_PRIVATE_CONFIG" config update-server private \
  --email new@example.test
if assert_success && assert_json 'has("url")' false && assert_json '.action' updated &&
  assert_json_not_contains 'tostring' url-secret &&
  assert_json_not_contains 'tostring' query-secret; then test_pass; fi

_UPDATE_ACK_CONFIG="$_CFG_SBX/update-ack.toml"
cat >"$_UPDATE_ACK_CONFIG" <<EOF
[servers.test]
url = "$BZ_URL"
tls_insecure_acknowledged = true
EOF
cp "$_UPDATE_ACK_CONFIG" "$_CFG_SBX/update-ack-before.toml"

test_begin "config-update-server-invalid-ack-omission" "reject invalid omitted acknowledgment"
run_bzr --config "$_UPDATE_ACK_CONFIG" --dry-run config update-server test --email new@example.test
if assert_exit_code 3; then
  if cmp -s "$_UPDATE_ACK_CONFIG" "$_CFG_SBX/update-ack-before.toml"; then
    run_bzr --config "$_UPDATE_ACK_CONFIG" config update-server test --email new@example.test
    if assert_exit_code 3; then
      if cmp -s "$_UPDATE_ACK_CONFIG" "$_CFG_SBX/update-ack-before.toml"; then
        test_pass
      else
        test_fail "rejected edit changed configuration bytes"
      fi
    fi
  else
    test_fail "rejected preview changed configuration bytes"
  fi
fi

test_begin "config-update-server-explicit-ack-repair" "clear repairs invalid acknowledgment"
run_bzr --config "$_UPDATE_ACK_CONFIG" config update-server test --clear tls-insecure-acknowledged
if assert_success; then
  run_bzr --config "$_UPDATE_ACK_CONFIG" config show
  if assert_success; then
    if awk '$1 == "tls_insecure_acknowledged" {found=1} END {exit found}' \
      "$_UPDATE_ACK_CONFIG"; then
      test_pass
    else
      test_fail "explicit clear retained a saved acknowledgment"
    fi
  fi
fi

cp "$_CFG_SBX/update-ack-before.toml" "$_UPDATE_ACK_CONFIG"
test_begin "config-update-server-requires-fresh-ack" "insecure mode drops latent acknowledgment"
run_bzr --config "$_UPDATE_ACK_CONFIG" --dry-run config update-server test --tls-insecure
if assert_success; then
  if cmp -s "$_UPDATE_ACK_CONFIG" "$_CFG_SBX/update-ack-before.toml"; then
    run_bzr --config "$_UPDATE_ACK_CONFIG" config update-server test --tls-insecure
    if assert_success; then
      run_bzr --config "$_UPDATE_ACK_CONFIG" config show
      if assert_success && assert_json '.servers.test.tls_insecure' true; then
        if awk '$1 == "tls_insecure_acknowledged" {found=1} END {exit found}' \
          "$_UPDATE_ACK_CONFIG"; then
          test_pass
        else
          test_fail "insecure mode activated a stale acknowledgment"
        fi
      fi
    fi
  else
    test_fail "dry-run changed configuration bytes"
  fi
fi

run_bzr --config "$_UPDATE_CONFIG" config set-server capture --url https://capture.example.invalid/team

test_begin "config-update-server-pending-pin-offline" "pin dry-run is offline pending intent"
run_bzr --config "$_UPDATE_CONFIG" --no-input --dry-run config update-server capture --tls-pin-now
if assert_success && assert_json '.changes.pending_pin_capture' true &&
    assert_json '.changes.updated_fields[0]' tls-pin-now; then test_pass; fi

test_begin "config-update-server-pin-no-input" "live pin refuses no-input before probing"
run_bzr --config "$_UPDATE_CONFIG" --no-input config update-server capture --tls-pin-now
if assert_exit_code 7 && assert_stderr_contains "interactive confirmation"; then test_pass; fi

rm -rf "$_CFG_SBX"
unset _CFG_FILE _CFG_SHARED_FILE _CFG_SBX

# --config reads an alternate file, bypassing XDG_CONFIG_HOME entirely.
test_begin "config-reads-an-alternate-config-file" "--config reads an alternate config file"
_ALT_DIR=$(mktemp -d /tmp/bzr-func-altcfg.XXXXXX)
printf 'default_server = "altsrv"\n[servers.altsrv]\nurl = "http://example.invalid:9"\napi_key = "k"\n' >"$_ALT_DIR/alt.toml"
run_bzr --config "$_ALT_DIR/alt.toml" config show
if assert_success && assert_json '.default_server' "altsrv" &&
    assert_json '.servers.altsrv.url' "http://example.invalid:9"; then test_pass; fi
rm -rf "$_ALT_DIR"
unset _ALT_DIR

_MASK_CONFIG="$FUNC_CONFIG_DIR/masking.toml"
cat >"$_MASK_CONFIG" <<EOF
[servers.inline]
url = "$BZ_URL"
api_key = "test-api-key-fixture"
[servers.token]
url = "$BZ_URL"
token = "test-token-fixture"
[servers.public]
url = "$BZ_URL"
EOF

test_begin "config-show-masks-inline-credentials-in-table" "config show masks table credentials"
run_bzr_raw --config "$_MASK_CONFIG" --output table config show
if assert_success &&
    assert_stdout_contains '^  API Key  *\*\*\*$' &&
    assert_stdout_contains '^  Token  *\*\*\*$' &&
    assert_stdout_contains '^  API Key  *none$' &&
    assert_stdout_contains '^  API Key Source  inline$' &&
    assert_stdout_contains '^  API Key Source  token$' &&
    assert_stdout_contains '^  API Key Source  none$' &&
    assert_stdout_not_contains 'test-api' &&
    assert_stdout_not_contains 'test-tok'; then test_pass; fi

_MASK_VALUES='.servers | [ .inline.api_key, .inline.api_key_source, .token.api_key,
    .token.api_key_source, .public.api_key, .public.api_key_source ] | join(" ")'
test_begin "config-show-masks-inline-credentials-in-json" "config show masks JSON credentials"
run_bzr --config "$_MASK_CONFIG" config show
if assert_success && assert_json "$_MASK_VALUES" '*** inline *** token none none'; then test_pass; fi

test_begin "config-show-masks-inline-credentials-in-ndjson" "config show masks NDJSON credentials"
run_bzr_raw --config "$_MASK_CONFIG" --output ndjson config show
if assert_success && assert_json "$_MASK_VALUES" '*** inline *** token none none'; then test_pass; fi

# Field selection (issue #1468). Both configs are local; no request is made.
test_begin "config-show-fields-keep-mask" "config show --fields servers keeps credentials masked"
run_bzr_raw --json --config "$_MASK_CONFIG" config show --fields servers
if assert_success && assert_json 'keys | join(",")' "servers" &&
    assert_json "$_MASK_VALUES" '*** inline *** token none none'; then
    run_bzr_raw --output ndjson --config "$_MASK_CONFIG" config show \
        --exclude-fields config_file,default_server
    if assert_success && assert_ndjson_line_count 1 && assert_json 'keys | join(",")' "servers" &&
        assert_json "$_MASK_VALUES" '*** inline *** token none none' &&
        assert_stdout_not_contains 'fixture'; then test_pass; fi
fi
unset _MASK_CONFIG _MASK_VALUES

_CFG_FIELDS="$FUNC_CONFIG_DIR/config-fields.toml"
printf 'default_server = "public"\n[servers.public]\nurl = "%s"\n' "$BZ_URL" >"$_CFG_FIELDS"

test_begin "credentialless-config-show-fields" "config show selects fields without credentials"
run_bzr_raw --json --config "$_CFG_FIELDS" config show --fields default_server
if assert_success && assert_json '. == {"default_server":"public"}' 'true'; then
    run_bzr_raw --output table --config "$_CFG_FIELDS" config show --fields default_server
    if assert_success && assert_stdout_contains "Config file:" &&
        assert_stderr_contains "--fields"; then test_pass; fi
fi

test_begin "credentialless-config-show-fields-rejected" "config show rejects unknown, nested and empty selections"
run_bzr_raw --json --config "$_CFG_FIELDS" config show --fields url
if assert_exit_code 7 && assert_stderr_json '.error.field' "--fields" && assert_stdout_empty; then
    run_bzr_raw --output ndjson --config "$_CFG_FIELDS" config show \
        --exclude-fields config_file,default_server,servers
    if assert_exit_code 7 && assert_stdout_empty; then test_pass; fi
fi
unset _CFG_FIELDS

# config show provenance display (ADR-0069): the three auth-method-source states
# plus the credentialless path. Self-contained (no network) — writes --config files.
_PROV_DIR=$(mktemp -d /tmp/bzr-func-altcfg.XXXXXX)

test_begin "config-show-auth-source-detected" "config show: detected provenance"
printf 'default_server = "det"\n[servers.det]\nurl = "http://example.invalid:1"\napi_key = "k"\nauth_method = "header"\nauth_method_source = "differential-probe"\n' >"$_PROV_DIR/det.toml"
cp "$_PROV_DIR/det.toml" "$_PROV_DIR/det-original.toml"
run_bzr --config "$_PROV_DIR/det.toml" config show
if assert_success && assert_json '.servers.det.auth_method_source' "detected" &&
    cmp -s "$_PROV_DIR/det.toml" "$_PROV_DIR/det-original.toml"; then
    run_bzr_raw --config "$_PROV_DIR/det.toml" config show --output table
    if assert_success && assert_stdout_contains "Auth Source"; then test_pass; fi
fi

test_begin "config-show-auth-source-pinned" "config show: pinned provenance"
printf 'default_server = "pin"\n[servers.pin]\nurl = "http://example.invalid:2"\napi_key = "k"\nauth_method = "header"\nauth_method_source = "pinned"\n' >"$_PROV_DIR/pin.toml"
run_bzr --config "$_PROV_DIR/pin.toml" config show
if assert_success && assert_json '.servers.pin.auth_method_source' "pinned"; then test_pass; fi

test_begin "config-show-auth-source-unstamped" "config show: unstamped provenance"
printf 'default_server = "uns"\n[servers.uns]\nurl = "http://example.invalid:3"\napi_key = "k"\nauth_method = "header"\n' >"$_PROV_DIR/uns.toml"
run_bzr --config "$_PROV_DIR/uns.toml" config show
if assert_success && assert_json '.servers.uns.auth_method_source' "unstamped"; then test_pass; fi

test_begin "config-show-auth-source-credentialless-none" "config show: credentialless has no provenance"
printf 'default_server = "cred"\n[servers.cred]\nurl = "http://example.invalid:4"\n' >"$_PROV_DIR/cred.toml"
run_bzr --config "$_PROV_DIR/cred.toml" config show
if assert_success && assert_json '.servers.cred.auth_method' "null" &&
    assert_json '.servers.cred.auth_method_source' "null"; then test_pass; fi

rm -rf "$_PROV_DIR"
unset _PROV_DIR

# Config-store diagnostics (ADR 0142): broad-permission warnings are tracing
# warnings that --quiet hides, and a directory sync failure after the config
# was replaced reports I/O (exit 6) with guidance to check the new config.
_DIAG_DIR=$(mktemp -d /tmp/bzr-func-config-diag.XXXXXX)
_DIAG_CONFIG="$_DIAG_DIR/config.toml"
printf '[servers.diag]\nurl = "%s"\n' "$BZ_URL" >"$_DIAG_CONFIG"
chmod 644 "$_DIAG_CONFIG"

test_begin "config-broad-permission-warning" "config show warns on a broad config mode"
# Pin the filter: an inherited RUST_LOG may exclude bzr=warn (ADR 0142).
RUST_LOG=bzr=warn run_bzr --config "$_DIAG_CONFIG" config show
if assert_success && assert_stderr_contains 'WARN' &&
    assert_stderr_contains 'overly broad permissions'; then test_pass; fi

test_begin "config-broad-permission-warning-quiet" "--quiet hides the config mode warning"
run_bzr --config "$_DIAG_CONFIG" --quiet config show
if assert_success && assert_stderr_not_contains 'overly broad permissions'; then test_pass; fi

chmod 600 "$_DIAG_CONFIG"
test_begin "config-post-replacement-sync-io" "unreadable config dir reports exit 6 after replace"
if [[ $(id -u) -eq 0 ]]; then
    test_skip "root can read a mode 0300 directory"
else
    chmod 300 "$_DIAG_DIR"
    run_bzr --config "$_DIAG_CONFIG" config set-server diag2 --url "$BZ_URL"
    chmod 700 "$_DIAG_DIR"
    if assert_exit_code 6 && assert_stderr_contains 'may already be visible'; then
        if grep -Fq '[servers.diag2]' "$_DIAG_CONFIG"; then
            test_pass
        else
            test_fail "config was not replaced before the directory sync failed"
        fi
    fi
fi
rm -rf "$_DIAG_DIR"
unset _DIAG_DIR _DIAG_CONFIG

# A config that cannot be parsed must not print its content, which can hold keys (ADR 0271).
_PARSE_CONFIG="$FUNC_CONFIG_DIR/config-parse-error.toml"

# _parse_error_hides_key <position> <toml-lines>
_parse_error_hides_key() {
    local format
    printf '[servers.a]\nurl = "http://example.invalid"\n%b\n' "$2" >"$_PARSE_CONFIG"
    chmod 600 "$_PARSE_CONFIG"
    for format in table json; do
        RUST_LOG=trace run_bzr_raw --output "$format" -vvv --config "$_PARSE_CONFIG" config show
        assert_exit_code 3 && assert_stdout_empty &&
            assert_stderr_not_contains 'FAKE-KEY' &&
            assert_stderr_contains "parse config file '$_PARSE_CONFIG': $1: " || return 1
    done
    assert_stderr_json '.error.type' 'config'
}

test_begin "credentialless-config-parse-error-hides-values" "config parse errors hide file content"
if _parse_error_hides_key 'line 3, column 24' 'api_key = "FAKE-KEY-123' &&
    _parse_error_hides_key 'line 3, column 11' 'api_key = ["FAKE-KEY-123"]' &&
    _parse_error_hides_key 'line 4, column 1' 'api_key = "FAKE-KEY-123"\napi_key = "FAKE-KEY-123"'; then
    test_pass
fi
unset -f _parse_error_hides_key
unset _PARSE_CONFIG

echo ""

test_begin "config-import-mutation-result-ndjson" "credentialless import NDJSON result"
_IMPORT_MARKER_RC="$FUNC_CONFIG_DIR/import-marker.bugzillarc"
printf '[DEFAULT]\nurl=%s\n' "$BZ_URL" >"$_IMPORT_MARKER_RC"
run_bzr_raw --output ndjson --config "$FUNC_CONFIG_DIR/import-marker.toml" \
    config import-bugzillarc --path "$_IMPORT_MARKER_RC"
if assert_success && assert_ndjson_line_count 1 &&
    assert_json '.resource' config && assert_json '.action' imported &&
    assert_json '.imported' 1 &&
    assert_json '.unsupported_password_credentials' 0 &&
    assert_json '.unsupported_certificates' 0 &&
    assert_raw_json 'has("schema_version")' false; then test_pass; fi
unset _IMPORT_MARKER_RC

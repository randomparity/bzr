# 17b-arg-validation
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: BUG1, BUG3 (flag-requestee checks, which still reject before any
# request); otherwise the configured default server and status catalog. Creates a local
# invalid import document in FUNC_CONFIG_DIR; no server resources. Most checks reject
# before network; status validation reads the real server catalog.
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 17b: Argument validation
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 17b: Argument validation ──────────────────────────"

_assert_flag_clear_help() {
    run_bzr_raw "$1" "$2" --help
    if assert_success && assert_stdout_not_contains 'name?,!'; then
        if [[ $(grep -Fc 'nameX' "$BZR_STDOUT") == "$3" ]]; then
            return 0
        fi
        test_fail "expected $3 nameX examples in $1 $2 help"
    fi
    return 1
}

test_begin "flag-help-describes-clear-syntax" "flag help documents the X status for clearing"
if _assert_flag_clear_help attachment upload 1 &&
    _assert_flag_clear_help attachment update 2 &&
    _assert_flag_clear_help bug update 2; then test_pass; fi
unset -f _assert_flag_clear_help

# clap mutual-exclusion conflicts → exit 2, message on stderr.
test_begin "bug-create-description-description-file-conflict" "bug create --description + --description-file conflict"
run_bzr bug create --product P --component C --summary S --description x --description-file /tmp/none
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "comment-add-body-body-file-conflict" "comment add --body + --body-file conflict"
run_bzr comment add 1 --body x --body-file /tmp/none
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "bug-list-offset-paginate-conflict" "bug list --offset + --paginate conflict"
run_bzr bug list --offset 1 --paginate
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "query-run-count-offset-conflict" "query run --count + --offset conflict"
run_bzr query run prod-bugs --count --offset 1
if assert_exit_code 7 &&
    assert_stderr_contains "cannot be combined with --offset or --paginate"; then test_pass; fi

test_begin "query-run-count-paginate-conflict" "query run --count + --paginate conflict"
run_bzr query run prod-bugs --count --paginate
if assert_exit_code 7 &&
    assert_stderr_contains "cannot be combined with --offset or --paginate"; then test_pass; fi

test_begin "bug-create-template-from-json-conflict" "bug create --template + --from-json conflict"
run_bzr bug create --template t --from-json /tmp/none
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "bug-update-status-dupe-of-conflict" "bug update --status + --dupe-of conflict"
run_bzr bug update 1 --status RESOLVED --dupe-of 2
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "server-url-server-conflict" "--server-url + --server conflict"
run_bzr --server-url http://example.invalid:1 --server test whoami
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "server-api-key-env-requires-server-url" "--server-api-key-env requires --server-url"
run_bzr --server-api-key-env BZR_FUNC_INLINE_KEY server info
if assert_exit_code 2 && assert_stderr_contains "required"; then test_pass; fi

test_begin "server-tls-insecure-requires-server-url" "--server-tls-insecure requires --server-url"
run_bzr --server-tls-insecure server info
if assert_exit_code 2 && assert_stderr_contains "required"; then test_pass; fi

test_begin "ad-hoc-tls-flags-are-mutually-exclusive" "ad-hoc TLS flags are mutually exclusive"
run_bzr --server-url "$BZ_URL" --server-tls-insecure \
    --server-tls-pin-now server info
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "tls-acknowledgment-requires-insecure" "acknowledgment requires insecure mode"
run_bzr config set-server ack --url https://example.com --tls-insecure-acknowledged
if assert_exit_code 2 && assert_stderr_contains 'required'; then test_pass; fi

# `config set-server --tls-pin-clear` only clears the pin (#761); clap
# rejects every flag the clear path cannot honour.
test_begin "set-server-pin-clear-api-key-conflict" "set-server --tls-pin-clear + --api-key conflict"
run_bzr config set-server prod --url https://bz.invalid --tls-pin-clear --api-key secret
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "set-server-pin-clear-api-key-env-conflict" "set-server --tls-pin-clear + --api-key-env conflict"
run_bzr config set-server prod --url https://bz.invalid --tls-pin-clear --api-key-env BZR_FUNC_INLINE_KEY
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "set-server-pin-clear-email-conflict" "set-server --tls-pin-clear + --email conflict"
run_bzr config set-server prod --url https://bz.invalid --tls-pin-clear --email me@example.com
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "set-server-pin-clear-auth-method-conflict" "set-server --tls-pin-clear + --auth-method conflict"
run_bzr config set-server prod --url https://bz.invalid --tls-pin-clear --auth-method header
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "set-server-pin-clear-tls-insecure-conflict" "set-server --tls-pin-clear + --tls-insecure conflict"
run_bzr config set-server prod --url https://bz.invalid --tls-pin-clear --tls-insecure
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

test_begin "set-server-pin-clear-tls-ca-cert-conflict" "set-server --tls-pin-clear + --tls-ca-cert conflict"
run_bzr config set-server prod --url https://bz.invalid --tls-pin-clear --tls-ca-cert /tmp/none
if assert_exit_code 2 && assert_stderr_contains "cannot be used with"; then test_pass; fi

# `whoami show` subcommand removed (#323): bare `whoami` only.
test_begin "whoami-show-removed-subcommand-exit-2" "whoami show (removed subcommand → exit 2)"
run_bzr whoami show
if assert_exit_code 2 && assert_stderr_contains "unexpected argument"; then test_pass; fi

# --dry-run rejected on a non-mutation command (input error, exit 7).
test_begin "dry-run-on-non-mutation-exit-7" "--dry-run on non-mutation (exit 7)"
run_bzr --dry-run server info
if assert_exit_code 7 &&
    assert_stderr_contains "bug external-bug" &&
    assert_stderr_contains "comment add" &&
    assert_stderr_contains "attachment upload" &&
    assert_stderr_contains "component update"; then test_pass; fi

test_begin "dry-run-help-lists-support" "dry-run help lists supported commands"
run_bzr_raw --help
if assert_success &&
    assert_stdout_contains "bug external-bug" &&
    assert_stdout_contains "component update"; then test_pass; fi

test_begin "dry-run-component-update-offline" "preview component update without credentials"
run_bzr --server-url http://127.0.0.1:1 --dry-run component update \
    --product P --component C --description preview
if assert_success && assert_json '.action' "dry-run"; then test_pass; fi

# The preview is offline: an unreachable inline URL and no credential must still succeed.
# JSON is checked on the projected `.data` (18a owns the envelope version); NDJSON must be
# exactly one bare record holding the same object.
_preview_equals() {
    local expected=$1 actual
    actual=$(jq -cS . "$BZR_STDOUT" 2>/dev/null)
    if [[ "$actual" != "$expected" ]]; then
        test_fail "preview = '$actual', expected '$expected'"
        return 1
    fi
}

_offline_preview_matches() {
    local expected
    expected=$(jq -cS . <<<"$1")
    shift
    run_bzr --server-url http://127.0.0.1:1 --dry-run "$@"
    assert_success || return 1
    assert_raw_json 'keys | join(",")' "data,schema_version" || return 1
    _preview_equals "$expected" || return 1
    run_bzr_raw --server-url http://127.0.0.1:1 --output ndjson --dry-run "$@"
    assert_success || return 1
    assert_ndjson_line_count 1 || return 1
    assert_raw_json 'has("schema_version")' false || return 1
    _preview_equals "$expected"
}

test_begin "dry-run-external-bug-offline" "preview external bug verbs without credentials"
_text='  café "ready"  '
_head='{"resource":"external_bug","action":"dry-run","ids":[1],"changes":{"operation":'
_target='"tracker_id":7,"external_id":"EXT-1"'
_write="${_target},\"status\":\"NEW\",\"description\":\"  café \\\"ready\\\"  \"}}"
_link=(1 --tracker 7 --external-id EXT-1)
if _offline_preview_matches "${_head}\"add\",${_write}" \
    bug external-bug add "${_link[@]}" --status NEW --description "$_text" &&
    _offline_preview_matches "${_head}\"update\",${_write}" \
        bug external-bug update "${_link[@]}" --status NEW --description "$_text" &&
    _offline_preview_matches "${_head}\"remove\",${_target}}}" \
        bug external-bug remove "${_link[@]}"; then
    test_pass
fi
unset _text _head _target _write _link

test_begin "dry-run-tag-changes-offline" "preview bug and comment tag changes without credentials"
if _offline_preview_matches '{"resource":"bug","action":"dry-run","ids":[1],
    "changes":{"add":["new one"],"remove":["old"]}}' \
    bug tag 1 --add "new one" --remove old &&
    _offline_preview_matches '{"resource":"comment","action":"dry-run","ids":[7],
        "changes":{"remove":["spam"]}}' comment tag 7 --remove spam; then
    test_pass
fi

test_begin "dry-run-comment-add-offline" "preview a private comment without credentials"
if _offline_preview_matches '{"resource":"comment","action":"dry-run","ids":[],
    "changes":{"bug_id":1,"comment":"café  \"ready\"","is_private":true}}' \
    comment add 1 --body 'café  "ready"' --private; then
    test_pass
fi

test_begin "dry-run-group-membership-offline" "preview membership changes without credentials"
_head='{"resource":"group","action":"dry-run","ids":[],"changes":{"operation":'
_who='"user":"nobody@test.bzr","group":"no such group"}}'
if _offline_preview_matches "${_head}\"add\",${_who}" \
    group add-user --group "no such group" --user nobody@test.bzr &&
    _offline_preview_matches "${_head}\"remove\",${_who}" \
        group remove-user --group "no such group" --user nobody@test.bzr; then
    test_pass
fi
unset _head _who

# Each command must fail with its own message, not the unsupported-command
# refusal, which also exits 7.
_offline_preview_rejects() {
    local message=$1
    shift
    run_bzr --server-url http://127.0.0.1:1 --dry-run "$@"
    assert_exit_code 7 && assert_stdout_empty && assert_stderr_contains "$message"
}

test_begin "dry-run-small-mutations-reject-invalid-input" "invalid input fails offline"
if _offline_preview_rejects "no bug tag changes" bug tag 1 &&
    _offline_preview_rejects "XML-RPC signed integer range" \
        bug tag 9223372036854775808 --add new &&
    _offline_preview_rejects "no comment tag changes" comment tag 7 &&
    _offline_preview_rejects "empty comment" comment add 1 --body " " &&
    _offline_preview_rejects "no comment body supplied" --no-input comment add 1 &&
    _offline_preview_rejects "user identifier" group add-user --group g --user . &&
    _offline_preview_rejects "user identifier" group remove-user --group g --user ""; then
    test_pass
fi

_DRY_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/dry-attachments.XXXXXX")
printf 'preview bytes' >"$_DRY_DIR/fix.patch"

test_begin "dry-run-attachments-offline" "preview attachment changes without credentials"
_head='{"resource":"attachment","action":"dry-run","ids":[],"changes":{"bug_ids":'
_file='"file_name":"fix.patch","size":13'
if _offline_preview_matches "${_head}[1],${_file},\"summary\":\"fix.patch\",
    \"content_type\":\"text/x-diff\",\"is_private\":false,\"is_patch\":false}}" \
    attachment upload 1 "$_DRY_DIR/fix.patch" &&
    _offline_preview_matches "${_head}[1,2],${_file},\"summary\":\"Fix\",
        \"content_type\":\"text/plain\",\"is_private\":true,\"is_patch\":true,
        \"flags\":[{\"name\":\"review\",\"status\":\"?\",\"requestee\":\"a@test.bzr\"}],
        \"comment\":\"see this\",\"comment_private\":true}}" \
        attachment upload 1 2 "$_DRY_DIR/fix.patch" --summary Fix --private --patch \
        --comment "see this" --comment-private --flag "review?(a@test.bzr)" &&
    _offline_preview_matches '{"resource":"attachment","action":"dry-run","ids":[7],
        "changes":{"summary":"new","is_obsolete":true}}' \
        attachment update 7 --summary new --obsolete; then
    test_pass
fi
unset _head _file

test_begin "dry-run-attachment-upload-table" "table preview names every target and option"
run_bzr_raw --output table --server-url http://127.0.0.1:1 --dry-run attachment upload 1 2 \
    "$_DRY_DIR/fix.patch" --private --comment-file - <<<"private note"
if assert_success && assert_stdout_contains \
    "Would upload 'fix.patch' (13 bytes, text/x-diff) to bugs #1, #2: private, comment"; then
    test_pass
fi

test_begin "dry-run-attachment-upload-no-acknowledgement" "a large preview needs no --yes"
run_bzr --server-url http://127.0.0.1:1 --no-input attachment upload \
    1 2 3 4 5 6 7 8 9 10 11 "$_DRY_DIR/fix.patch"
if assert_exit_code 7 && assert_stderr_contains --yes; then
    run_bzr --server-url http://127.0.0.1:1 --no-input --dry-run attachment upload \
        1 2 3 4 5 6 7 8 9 10 11 "$_DRY_DIR/fix.patch"
    if assert_success && assert_json '.changes.bug_ids | length' 11; then test_pass; fi
fi

test_begin "dry-run-attachments-reject-invalid-input" "invalid attachment input fails offline"
if _offline_preview_rejects "more than once" attachment upload 1 1 "$_DRY_DIR/fix.patch" &&
    _offline_preview_rejects "invalid flag" \
        attachment upload 1 "$_DRY_DIR/fix.patch" --flag review &&
    _offline_preview_rejects "--comment-private requires" \
        attachment upload 1 "$_DRY_DIR/fix.patch" --comment-private &&
    _offline_preview_rejects "could not be read" \
        attachment upload 1 "$_DRY_DIR/fix.patch" --comment-file "$_DRY_DIR/missing" &&
    _offline_preview_rejects "no attachment fields to update" attachment update 7; then
    run_bzr --server-url http://127.0.0.1:1 --dry-run attachment upload 1 "$_DRY_DIR/missing"
    if assert_exit_code 6 && assert_stdout_empty; then
        run_bzr --server-url http://127.0.0.1:1 --dry-run attachment upload 1 "$_DRY_DIR"
        if assert_exit_code 6 && assert_stdout_empty; then test_pass; fi
    fi
fi

write_json_fixture "$_DRY_DIR/update.json" '{"id":7,"summary":"json","is_obsolete":false,
    "is_private":true,"flags":["review?(a@test.bzr)"]}'
_json_changes='"summary":"json","is_obsolete":false'
_json_flags='"flags":[{"name":"review","status":"?","requestee":"a@test.bzr"}]'

test_begin "dry-run-attachment-update-json-offline" "preview JSON attachment changes without credentials"
_head='{"resource":"attachment","action":"dry-run","ids":[7],"changes":{'
if _offline_preview_matches "${_head}${_json_changes},\"is_private\":true,${_json_flags}}}" \
    attachment update --from-json "$_DRY_DIR/update.json" &&
    _offline_preview_matches "${_head}${_json_changes},\"is_private\":false,
        \"flags\":[{\"name\":\"other\",\"status\":\"+\"}]}}" \
        attachment update --from-json "$_DRY_DIR/update.json" --no-private --flag other+; then
    test_pass
fi
unset _head _json_changes _json_flags

test_begin "attachment-update-json-rejects-invalid-input" "invalid attachment JSON exits 7 offline"
_JSON_INVALID_OK=1
for _JSON_INPUT in '{' '[]' '[{"id":7,"summary":"x"}]' 'null' '{"id":7}' '{"id":7,"flags":[]}' \
    '{"summary":"x"}' '{"id":7,"summary":"x","data":"x"}' '{"id":"7","summary":"x"}' \
    '{"id":7,"is_private":"false"}' '{"id":7,"flags":"review+"}' '{"id":7,"flags":["review"]}'; do
    for _JSON_MODE in --no-input --dry-run; do
        run_bzr --server-url http://127.0.0.1:1 "$_JSON_MODE" attachment update --from-json - \
            <<<"$_JSON_INPUT"
        if ! assert_exit_code 7 || ! assert_stdout_empty; then
            _JSON_INVALID_OK=0
            break 2
        fi
    done
done
if [[ $_JSON_INVALID_OK == 1 ]] &&
    _offline_preview_rejects "cannot combine" \
        attachment update 7 --from-json "$_DRY_DIR/update.json" &&
    _offline_preview_rejects "could not be read" \
        attachment update --from-json "$_DRY_DIR/missing.json"; then
    run_bzr attachment update --summary x
    if assert_exit_code 2; then test_pass; fi
fi
unset _JSON_INVALID_OK _JSON_INPUT _JSON_MODE

rm -f "$_DRY_DIR/fix.patch" "$_DRY_DIR/update.json"
rmdir "$_DRY_DIR"
unset _DRY_DIR
unset -f _offline_preview_matches _offline_preview_rejects _preview_equals

_FLAG_REQUESTEE_STATUS="requestee requires status '?'"

test_begin "bug-create-rejects-grant-requestee" "bug create rejects grant with requestee"
run_bzr --dry-run bug create --product FuncTestProd --component Backend --summary "invalid flag" \
    --description d --op-sys Linux --platform PC --flag "bzr-bug-review+($ADMIN_EMAIL)"
if assert_exit_code 7 && assert_stderr_contains "$_FLAG_REQUESTEE_STATUS"; then test_pass; fi

test_begin "bug-update-rejects-clear-requestee" "bug update rejects clear with requestee"
run_bzr --dry-run bug update "$BUG1" --flag "bzr-bug-reviewX($ADMIN_EMAIL)"
if assert_exit_code 7 && assert_stderr_contains "$_FLAG_REQUESTEE_STATUS"; then test_pass; fi

test_begin "bug-clone-rejects-denial-requestee" "bug clone rejects denial with requestee"
run_bzr --dry-run bug clone "$BUG3" --flag "bzr-bug-review-($ADMIN_EMAIL)"
if assert_exit_code 7 && assert_stderr_contains "$_FLAG_REQUESTEE_STATUS"; then test_pass; fi

test_begin "attachment-upload-rejects-requestee" "attachment upload rejects grant with requestee"
run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" --summary "invalid flag" \
    --flag "bzr-attachment-review+($ADMIN_EMAIL)"
if assert_exit_code 7 && assert_stderr_contains "$_FLAG_REQUESTEE_STATUS"; then test_pass; fi

test_begin "attachment-update-rejects-requestee" "attachment update rejects clear with requestee"
# Phases run isolated, so no attachment ID is shared here. The flag check
# precedes any request, so a bypass would not exit 7 with the requestee message.
run_bzr attachment update 1 --flag "bzr-attachment-reviewX($ADMIN_EMAIL)"
if assert_exit_code 7 && assert_stderr_contains "$_FLAG_REQUESTEE_STATUS"; then test_pass; fi

test_begin "flag-requestee-error-redacts-json" "requestee rejection redacts value in JSON error"
run_bzr --dry-run bug update "$BUG1" --flag $'bzr-bug-review+(secret-requestee\nerror: forged)'
if assert_exit_code 7 && assert_stderr_json '.error.field' 'flags' &&
    assert_stderr_json '.error.value' 'bzr-([REDACTED])' &&
    assert_stderr_not_contains 'secret-requestee' && assert_stderr_not_contains 'forged'; then
    test_pass
fi

test_begin "flag-requestee-error-escapes-table" "requestee rejection is one escaped table line"
run_bzr_raw --output table --dry-run bug update "$BUG1" \
    --flag $'bzrbug\nerror: forged\e[31m-(secret-requestee)'
if assert_exit_code 7 && assert_stderr_not_contains 'secret-requestee'; then
    if [[ $(grep -c '^error: ' "$BZR_STDERR") -eq 1 ]] && ! grep -q $'\e' "$BZR_STDERR" &&
        grep -qF "'bzrbug\\nerror: forged\\u{1b}[31m-([REDACTED])'" "$BZR_STDERR"; then
        test_pass
    else
        test_fail "expected one escaped, redacted stderr line"
    fi
fi

test_begin "flag-requestee-error-redacts-ndjson" "blank requestee rejection redacts ndjson error"
run_bzr_raw --output ndjson --dry-run bug update "$BUG1" --flag $'bzr-bug-review?(\t)'
if assert_exit_code 7 && assert_stderr_json '.error.field' 'flags' &&
    assert_stderr_json '.error.value' 'bzr-([REDACTED])' &&
    assert_stderr_json '.error.message | contains("cannot be blank")' 'true'; then
    test_pass
fi

test_begin "flag-requestee-error-redacts-from-json" "JSON input requestee rejection is redacted"
run_bzr bug update --from-json - <<JSON
{"id":$BUG1,"flags":["bzr-bug-reviewX(secret-requestee\u001b[31m\nerror: forged)"]}
JSON
if assert_exit_code 7 && assert_stderr_json '.error.field' 'flags' &&
    assert_stderr_json '.error.value' 'bzr-([REDACTED])' &&
    assert_stderr_not_contains 'secret-requestee' && assert_stderr_not_contains 'forged'; then
    test_pass
fi

unset _FLAG_REQUESTEE_STATUS

test_begin "malformed-flag-redacts-json" "malformed flag protects requestee without credentials"
run_bzr --server-url "$BZ_URL" --dry-run bug update "$BUG1" \
  --flag $'review\e[31m?(alice+tag@example.com'
if assert_exit_code 7 && assert_stderr_json '.error.field' 'flags' &&
  assert_stderr_json '.error.value' 'review\u{1b}[31m?([REDACTED])' &&
  assert_stderr_not_contains 'alice' && assert_stderr_not_contains 'tag@example.com'; then
  test_pass
fi

test_begin "attachment-update-no-fields-rejected" "attachment update no fields rejected"
run_bzr attachment update 1
if assert_exit_code 7 && assert_stderr_contains "no attachment fields to update"; then test_pass; fi

test_begin "comment-tag-no-changes-rejected" "comment tag no changes rejected"
run_bzr comment tag 1
if assert_exit_code 7 && assert_stderr_contains "no comment tag changes"; then test_pass; fi

echo ""

_parser_migration_confirmation() {
  local flag placement
  for flag in --yes -y; do
    for placement in before between after; do
      case "$placement" in
      before) run_bzr --config "$FUNC_CONFIG_DIR/parser-confirm.toml" "$flag" config migrate-to-keyring missing ;;
      between) run_bzr --config "$FUNC_CONFIG_DIR/parser-confirm.toml" config "$flag" migrate-to-keyring missing ;;
      after) run_bzr --config "$FUNC_CONFIG_DIR/parser-confirm.toml" config migrate-to-keyring missing "$flag" ;;
      esac
      assert_exit_code 3 && assert_stderr_contains "server 'missing' not found" || return 1
    done
  done
  run_bzr --config "$FUNC_CONFIG_DIR/parser-confirm.toml" config migrate-to-keyring missing
  assert_exit_code 7 && assert_stderr_contains 'requires --yes'
}
test_begin "parser-migration-global-confirmation" "migration consumes global long and short confirmation in each placement"
if _parser_migration_confirmation; then test_pass; fi
unset -f _parser_migration_confirmation

_parser_query_modes() {
  local action mode flag value
  for action in save update; do
    for mode in --search --from-url; do
      value=crash
      [[ $mode != --from-url ]] || value="$BZ_URL/buglist.cgi?product=FuncTestProd"
      for flag in product component status assignee creator priority severity whiteboard \
        target-milestone version op-sys platform resolution qa-contact url tag; do
        run_bzr query "$action" parser-conflict "$mode" "$value" "--$flag" test
        assert_exit_code 2 && assert_stderr_contains 'cannot be used with' || return 1
      done
    done
    run_bzr query "$action" parser-conflict --search crash --from-url "$BZ_URL/buglist.cgi?product=FuncTestProd"
    assert_exit_code 2 && assert_stderr_contains 'cannot be used with' || return 1
  done
}
test_begin "parser-query-mode-conflicts" "save and update reject each conflicting manual filter including tags"
if _parser_query_modes; then test_pass; fi
unset -f _parser_query_modes

_parser_global_server_conflicts() {
  local command
  for command in query config bug; do
    case "$command" in
      query) set -- query run prod-bugs ;;
      config) set -- config show ;;
      bug) set -- bug list ;;
    esac
    run_bzr --server test "$@" --server-url "$BZ_URL"
    assert_exit_code 2 && assert_stderr_contains 'cannot be used with' || return 1
    run_bzr --server-url "$BZ_URL" "$@" --server test
    assert_exit_code 2 && assert_stderr_contains 'cannot be used with' || return 1
  done
}
test_begin "parser-global-server-url-conflicts" "global server selectors conflict across commands and split placements"
if _parser_global_server_conflicts; then test_pass; fi
unset -f _parser_global_server_conflicts
_assert_validation_metadata() {
  local format=$1
  run_bzr_raw --output "$format" bug view "$BUG1" --permissive
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' permissive &&
    assert_stderr_json '.error | has("value")' false; }; then return 1; fi

  run_bzr_raw --output "$format" --server-url "$BZ_URL" comment list "$BUG1" --permissive
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' permissive; }; then return 1; fi

  run_bzr_raw --output "$format" --server-url "$BZ_URL" --dry-run server info
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' --dry-run; }; then return 1; fi

  run_bzr_raw --output "$format" bug resolve "$BUG1" --status SYNTHETIC_NOT_CONFIGURED
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' --status &&
    assert_stderr_json '.error | has("value")' false; }; then return 1; fi

  run_bzr_raw --output "$format" bug update --from-json - <<<'{"id":1,"cc_add":[" "]}'
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' cc_add &&
    assert_stderr_json '.error | has("value")' false; }; then return 1; fi

  run_bzr_raw --output "$format" config set-server invalid-input --url "$BZ_URL" \
    --api-key-command synthetic-sensitive-argument
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' --api-key-command &&
    assert_stderr_json '.error | has("value")' false &&
    assert_stderr_not_contains synthetic-sensitive-argument; }; then return 1; fi

  run_bzr_raw --output "$format" --server-url "$BZ_URL" field list \
    --fields ',' --exclude-fields name,source
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' --exclude-fields &&
    assert_stderr_json '.error | has("value")' false; }; then return 1; fi

  run_bzr_raw --output "$format" --server-url "$BZ_URL" bug search \
    --from-url "$BZ_URL/buglist.cgi?fields=synthetic_unknown" --fields ','
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' --from-url &&
    assert_stderr_json '.error | has("value")' false; }; then return 1; fi

  local import_fixture="$FUNC_CONFIG_DIR/validation-invalid-bugzillarc"
  printf '%s\n' '[DEFAULT]' 'url=invalid' >"$import_fixture"
  run_bzr_raw --output "$format" config import-bugzillarc --path "$import_fixture"
  if ! { assert_exit_code 7 && assert_stderr_json '.error.field' --path &&
    assert_stderr_json '.error | has("value")' false; }; then return 1; fi

  run_bzr_raw --output "$format" bug tag "$BUG1"
  assert_exit_code 7 && assert_stderr_json '.error | has("field")' false
}

test_begin "validation-field-attribution-json" "JSON validation identifies CLI and JSON sources"
if _assert_validation_metadata json; then test_pass; fi

test_begin "validation-field-attribution-ndjson" "NDJSON validation preserves source and privacy"
if _assert_validation_metadata ndjson; then test_pass; fi
unset -f _assert_validation_metadata

_cli_order_requires_sort() {
  run_bzr "$@" --order asc
  assert_exit_code 2 && assert_stderr_contains '--sort' || return 1
  run_bzr --server-url "$BZ_URL" "$@" --order desc
  assert_exit_code 2 && assert_stderr_contains '--sort'
}
test_begin "explicit-order-requires-sort-consumers" "explicit order requires sort on six consumers"
if _cli_order_requires_sort bug list && _cli_order_requires_sort bug search term &&
  _cli_order_requires_sort bug my && _cli_order_requires_sort query save q &&
  _cli_order_requires_sort query update q && _cli_order_requires_sort query run q; then test_pass; fi
unset -f _cli_order_requires_sort

test_begin "explicit-sort-order-valid" "explicit sort and order still query the real server"
run_bzr bug list --sort id --order desc --limit 1
if assert_success; then test_pass; fi

test_begin "attachment-description-requires-file" "attachment descriptions require files before credentials"
run_bzr --server-url "$BZ_URL" bug create --summary S --description D --attachment-description note
if assert_exit_code 2 && assert_stderr_contains '--with-attachment'; then test_pass; fi

test_begin "attachment-description-excess-stays-input-validation" "excess descriptions with files retain exit 7"
run_bzr bug create --product FuncTestProd --component Backend --summary S --description D --with-attachment "$FUNC_ATTACH_FILE" --attachment-description one --attachment-description two
if assert_exit_code 7 && assert_stderr_contains 'descriptions pair with attachments'; then test_pass; fi

test_begin "reset-assignee-conflict-credentialless" "reset and explicit assignee conflict without credentials"
run_bzr --server-url "$BZ_URL" bug update 1 --reset-assigned-to --assignee synthetic@test.bzr
if assert_exit_code 2 && assert_stderr_contains 'cannot be used with'; then test_pass; fi

test_begin "key-sources-pairwise-conflicts" "synthetic key sources conflict before helper execution"
_KEY_PAIRS_OK=1
for _KS in --api-key --api-key-env --api-key-command; do
  for _KO in --api-key --api-key-env --api-key-command; do
    if [[ "$_KS" == "$_KO" ]]; then continue; fi
    run_bzr config set-server synthetic --url "$BZ_URL" "$_KS" synthetic "$_KO" synthetic
    if ! assert_exit_code 2; then _KEY_PAIRS_OK=0; fi
  done
done
if [[ $_KEY_PAIRS_OK -eq 1 ]]; then test_pass; fi
unset _KS _KO _KEY_PAIRS_OK

test_begin "external-bug-stock-capability-refused" "stock server refuses external mutation"
run_bzr_raw bug external-bug add 1 --tracker 7 --external-id marker \
    --status NEW --description "must not be sent"
if assert_exit_code 15 &&
    assert_stderr_contains "does not implement the Bugzilla 'ExternalBugs' extension"; then
    test_pass
fi

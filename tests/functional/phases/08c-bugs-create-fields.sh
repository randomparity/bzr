# 08c-bugs-create-fields
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: none. Creates: its own bugs.
# shellcheck shell=bash
#
# Metadata fields on `bug create` and the `--from-json` structured input added
# since v0.4.4. (--alias is intentionally not asserted: bug aliases are disabled
# on these default-config containers, so the field silently no-ops.)
#
# NB: --from-json input is fed by redirection from a temp file, never by a pipe.
# `printf ... | run_bzr` would run run_bzr in a subshell, so its BZR_EXIT capture
# would not propagate to this shell and exit-code assertions would read a stale
# value.

# ══════════════════════════════════════════════════════════════════════
# Phase 8c: Bug create metadata fields & --from-json
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 8c: Bug create fields / --from-json ───────────────"

_CF=(--product FuncTestProd --component Backend --op-sys Linux --platform PC --description d)
_FJ=$(mktemp -d "$FUNC_CONFIG_DIR/fromjson.XXXXXX")
printf '%s' '{"product":"FuncTestProd","component":"Backend","summary":"fj object","op_sys":"Linux","platform":"PC","description":"d","priority":"High"}' >"$_FJ/obj.json"
printf '%s' '[{"product":"FuncTestProd","component":"Backend","summary":"fj arr a","op_sys":"Linux","platform":"PC","description":"d"},{"product":"FuncTestProd","component":"Backend","summary":"fj arr b","op_sys":"Linux","platform":"PC","description":"d"}]' >"$_FJ/arr.json"
printf '%s' '{"product":"FuncTestProd","component":"Backend","summary":"x","op_sys":"Linux","platform":"PC","description":"d","boguskey":1}' >"$_FJ/bad.json"
cat >"$_FJ/override.json" <<'JSON'
{
  "product":"FuncTestProd", "component":"Backend", "summary":"json sum",
  "op_sys":"Linux", "platform":"PC", "description":"d",
  "flags":["bzr-bug-review+(old@example.invalid)"]
}
JSON
printf '%s' '{"product":"FuncTestProd","component":"Backend","summary":"legacy platform alias","op_sys":"Linux","rep_platform":"PC","description":"d"}' >"$_FJ/legacy-platform.json"

test_begin "bug-create-metadata-fields-round-trip-url-whiteboard-cc" "bug create metadata fields round-trip (url/whiteboard/cc)"
_WB="cf$$x${RANDOM}"
CFID=$(make_bug "${_CF[@]}" --summary "create meta" --url "http://example.com/cf" --whiteboard "$_WB" --cc admin@test.bzr)
run_bzr bug view "$CFID"
if assert_success && assert_json '.url' "http://example.com/cf" &&
    assert_json '.whiteboard' "$_WB" && assert_json_contains '.cc | join(",")' "admin@test.bzr"; then test_pass; fi

test_begin "bug-create-from-json-object-via-stdin" "bug create --from-json object via stdin (-)"
run_bzr bug create --from-json - <"$_FJ/obj.json"
if assert_success; then
    FID=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr bug view "$FID"
    if assert_json '.summary' "fj object" && assert_json '.priority' "High"; then test_pass; fi
fi

test_begin "bug-create-from-json-rejects-removed-platform-alias" "bug create --from-json rejects removed rep_platform alias"
run_bzr bug create --from-json "$_FJ/legacy-platform.json"
if assert_failure; then test_pass; fi

test_begin "bug-create-from-json-array-creates-multiple-bugs" "bug create --from-json array creates multiple bugs"
run_bzr bug create --from-json "$_FJ/arr.json"
if assert_success && assert_json '.created | length' "2" && assert_json '.failed | length' "0"; then test_pass; fi

# #462: --progress ndjson streams batch/done events on stderr for the array form;
# stdout stays the clean partial-failure result object.
test_begin "bug-create-from-json-array-progress-ndjson-streams-events" "bug create --from-json array --progress ndjson streams events"
run_bzr bug create --from-json "$_FJ/arr.json" --progress ndjson
if assert_success && assert_json '.created | length' "2" &&
    assert_stderr_contains '"event":"batch"' &&
    assert_stderr_contains '"event":"done"'; then test_pass; fi

test_begin "bug-create-from-json-unknown-key-exit-7" "bug create --from-json unknown key (exit 7)"
run_bzr bug create --from-json "$_FJ/bad.json"
if assert_exit_code 7 && assert_stderr_contains "unknown field"; then test_pass; fi

test_begin "bug-create-from-json-with-cli-flag-override" "bug create --from-json with CLI flag override"
run_bzr bug create --from-json - --summary "cli wins" \
    --flag 'bzr_bug_review?' <"$_FJ/override.json"
if assert_success; then
    OID=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr bug view "$OID"
    if assert_success && assert_json '.summary' "cli wins" &&
        assert_json '.flags | length' '1' && assert_json '.flags[0].name' 'bzr_bug_review' &&
        assert_json '.flags[0].status' '?'; then test_pass; fi
fi

# --keywords round-trip. The fix-needed keyword is seeded only on bz52+; gate so
# older Bugzilla (no keyword definition) skips cleanly rather than erroring.
test_begin "bug-create-keywords-round-trips" "bug create --keywords round-trips"
if require_version 520 "fix-needed keyword seeded on bz52+"; then
    KID=$(make_bug "${_CF[@]}" --summary "kw create" --keywords fix-needed)
    run_bzr bug view "$KID"
    if assert_success && assert_json_contains '.keywords | join(",")' "fix-needed"; then test_pass; fi
fi
unset KID

test_begin "bug-create-target-milestone-and-deadline-round-trip" "bug create --target-milestone and --deadline round-trip"
MID=$(make_bug "${_CF[@]}" --summary "milestone create" \
    --target-milestone=--- --deadline 2026-12-30)
run_bzr bug view "$MID"
if assert_success &&
    assert_json '.target_milestone' "---" &&
    assert_json '.deadline' "2026-12-30"; then test_pass; fi

test_begin "bug-create-groups-restricts-public-access" "bug create --groups restricts public access"
_GROUP_WB=$(unique_name group-restrict)
GID=$(make_bug --marker "$_GROUP_WB" "${_CF[@]}" --summary "group create" --groups functest-grp)
if [[ -z "$GID" ]]; then
    test_fail "no fixture bug: --groups functest-grp create did not succeed"
else
    run_bzr bug view "$GID"
    if assert_success && assert_json '.id' "$GID"; then
        run_bzr_raw --json --server public bug view "$GID"
        # #504: `assert_failure` alone passes for exit 2, 4, 5 and 9 alike, so
        # it could not tell an access error from bzr masking one as
        # "bug not found". Pin the code (ADR 0015); phase 08e covers the
        # authenticated member/non-member directions.
        if assert_exit_code 4 &&
            assert_stderr_json '.error.api_code' "102" &&
            assert_stderr_not_contains "not found"; then
            run_bzr_raw --json --server public bug list --whiteboard "$_GROUP_WB"
            if assert_success && assert_json_array_length '.' 0; then test_pass; fi
        fi
    fi
fi

test_begin "bug-create-flag-round-trips" "bug create --flag round-trips"
FID=$(make_bug "${_CF[@]}" --summary "flag create" \
    --flag 'bzr-bug-review?' --flag "bzr_bug_review?($ADMIN_EMAIL)")
run_bzr bug view "$FID"
if assert_success &&
    assert_json '.flags[] | select(.name == "bzr-bug-review") | .status' '?' &&
    assert_json '.flags[] | select(.name == "bzr-bug-review") | .requestee' 'null' &&
    assert_json '.flags[] | select(.name == "bzr_bug_review") | .status' '?' &&
    assert_json '.flags[] | select(.name == "bzr_bug_review") | .requestee' "$ADMIN_EMAIL"; then
    test_pass
fi

test_begin "bug-create-json-rejects-requestee" "invalid requestee blocks create batch"
_FLAG_MARKER=$(unique_name flag-batch)
run_bzr bug create "${_CF[@]}" --from-json - <<JSON
[
  {"summary":"first bug in flag batch","whiteboard":"$_FLAG_MARKER"},
  {"summary":"invalid flag requestee","flags":["bzr-bug-review+($ADMIN_EMAIL)"]}
]
JSON
if assert_exit_code 7 && assert_stderr_contains "requestee requires status '?'"; then
    run_bzr bug list --whiteboard "$_FLAG_MARKER"
    if assert_success && assert_json_array_length '.' 0; then test_pass; fi
fi
unset _FLAG_MARKER

# #458: compound create — bug + first comment + attachment in one invocation.
_CA_FILE="$_FJ/trace.log"
printf 'boot trace %s\n' "$RANDOM" >"$_CA_FILE"
_CA_MARK="compound$$x${RANDOM}"

test_begin "bug-create-with-comment-with-attachment-compound-flags" "bug create --with-comment --with-attachment (compound flags)"
CCID=$(make_bug "${_CF[@]}" --summary "compound create" \
    --with-comment "${_CA_MARK} reproduced" \
    --with-attachment "$_CA_FILE" --attachment-description "boot trace log")
if [[ -z "$CCID" ]]; then
    test_fail "no fixture bug: --with-comment --with-attachment create did not succeed"
else
    run_bzr comment list "$CCID"
    if assert_success && assert_json_contains '[.[].text] | join("\n")' "$_CA_MARK"; then
        run_bzr attachment list "$CCID"
        if assert_success &&
            assert_json_contains '[.[].summary] | join("\n")' "boot trace log"; then test_pass; fi
    fi
fi

test_begin "bug-create-compound-dry-run-previews-comment-attachment" "bug create compound --dry-run previews comment + attachment"
run_bzr bug create "${_CF[@]}" --summary "compound dry" \
    --with-comment "dry note" --with-attachment "$_CA_FILE" --attachment-description "dry trace" \
    --dry-run
if assert_success && assert_json '.action' "dry-run" &&
    assert_json '.changes.comment' "dry note" &&
    assert_json_exists '.changes.attachments[0].file_name'; then test_pass; fi

test_begin "bug-create-from-json-with-comment-attachments" "bug create --from-json with comment + attachments"
printf '%s' "{\"product\":\"FuncTestProd\",\"component\":\"Backend\",\"summary\":\"fj compound\",\"op_sys\":\"Linux\",\"platform\":\"PC\",\"description\":\"d\",\"comment\":{\"body\":\"${_CA_MARK} json\"},\"attachments\":[{\"file\":\"$_CA_FILE\",\"description\":\"json trace sum\"}]}" >"$_FJ/compound.json"
run_bzr bug create --from-json "$_FJ/compound.json"
if assert_success; then
    JCID=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr comment list "$JCID"
    if assert_success && assert_json_contains '[.[].text] | join("\n")' "${_CA_MARK} json"; then
        run_bzr attachment list "$JCID"
        if assert_success &&
            assert_json_contains '[.[].summary] | join("\n")' "json trace sum"; then test_pass; fi
    fi
fi

test_begin "bug-create-upload-warning" "Rejected uploads escape filenames only on stderr"
_CA_NAME=$'trace\nline.log'
cp "$_CA_FILE" "$_FJ/$_CA_NAME"
# Invalid MIME type makes Bugzilla reject the upload after creating the bug.
jq --arg file "$_FJ/$_CA_NAME" \
    '.attachments = [{file: $file, description: "trace", content_type: "invalid"}]' \
    "$_FJ/compound.json" >"$_FJ/rejected-upload.json"
run_bzr bug create --from-json "$_FJ/rejected-upload.json"
if assert_exit_code 11 && assert_json '.failed[0].step' attachment &&
    assert_json '.failed[0].file' "$_CA_NAME" &&
    assert_stderr_contains "failed to upload attachment 'trace\\\\nline.log'"; then
    test_pass
fi
test_begin "batch-create-attachment-error-identity" "batch create retains attachment error identity"
jq '[.]' "$_FJ/rejected-upload.json" >"$_FJ/rejected-upload-array.json"
run_bzr bug create --from-json "$_FJ/rejected-upload-array.json"
if assert_exit_code 11 &&
  assert_json '.created | length' "1" &&
  assert_json '.failed[0].step' "attachment" &&
  assert_json '.failed[0].bug_id == .created[0]' "true" &&
  assert_json '.failed[0].file' "$_CA_NAME" &&
  assert_json '.failed[0].error_type' "api" &&
  assert_json '.failed[0].exit_code' "4"; then test_pass; fi
unset _CA_NAME

test_begin "bug-create-with-comment-empty-body-exits-7" "bug create --with-comment empty body exits 7"
run_bzr bug create "${_CF[@]}" --summary "empty compound comment" --with-comment "   "
if assert_exit_code 7; then test_pass; fi

# ─ Issue #672: bug create --comment-tag (tags the first/description comment) ─

test_begin "bug-create-comment-tag-round-trips" "bug create --comment-tag tags the first comment"
# Bugzilla caps a comment tag at 24 characters. `unique_name` appends
# "-$$-$RANDOM", which is up to 13 more, so the prefix must stay short:
# "comment-tag" overflows the cap on any host with 7-digit PIDs.
_CT_TAG=$(unique_name ctag)
TID=$(make_bug "${_CF[@]}" --summary "comment-tag create" --comment-tag "$_CT_TAG")
if [[ -z "$TID" ]]; then
    test_fail "no fixture bug: --comment-tag create did not succeed"
else
    run_bzr comment list "$TID"
    if assert_success && jq -e --arg tag "$_CT_TAG" \
        'any(.[]; .tags | index($tag))' "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "first comment missing --comment-tag value"
    fi
fi
unset _CT_TAG

test_begin "bug-create-from-json-comment-tags-without-description-exits-7" "bug create --from-json comment_tags without description (exit 7)"
printf '%s' '{"product":"FuncTestProd","component":"Backend","summary":"no desc comment-tag","op_sys":"Linux","platform":"PC","comment_tags":["orphan-tag"]}' >"$_FJ/comment-tag-no-desc.json"
run_bzr bug create --from-json "$_FJ/comment-tag-no-desc.json"
if assert_exit_code 7 && assert_stderr_contains "--comment-tag"; then test_pass; fi

# #1222: a failed initial-comment tag after a successful create is reported in
# the batch result as step `comment_tags`, and the published
# batch-create-result schema admits that step while still closing the enum.
test_begin "bug-create-from-json-array-comment-tags-failure-matches-schema" "bug create --from-json array comment_tags failure matches published schema"
# Bugzilla caps a comment tag at 24 characters, so the server rejects this
# 30-character tag only after the bug itself has been filed.
printf '[{"product":"FuncTestProd","component":"Backend","summary":"fj tag failure","op_sys":"Linux","platform":"PC","description":"d","comment_tags":["%s"]}]' \
    "tagtoolongtagtoolongtagtoolong" >"$_FJ/comment-tag-fail.json"
run_bzr bug create --from-json "$_FJ/comment-tag-fail.json"
if assert_exit_code 11 && assert_json '.created | length' "1" &&
    assert_json '.failed | length' "1" &&
    assert_json '.failed[0].step' "comment_tags" &&
    assert_json '.failed[0].error_type' "api" &&
    assert_json '.failed[0].exit_code' "4" &&
    assert_json '.failed[0].bug_id == .created[0]' "true"; then
    cp "$BZR_STDOUT" "$_FJ/comment-tag-fail-result.json"
    run_bzr_raw schema batch-create-result
    if assert_success; then
        if jq -e --slurpfile result "$_FJ/comment-tag-fail-result.json" '
            .properties.failed.items.properties.step.enum as $steps
            | all($result[0].failed[]; .step as $step | $steps | index($step) != null)
                and ($steps | index("bogus_step")) == null
        ' "$BZR_STDOUT" >/dev/null; then
            test_pass
        else
            test_fail "published batch-create-result step enum does not admit the live comment_tags failure"
        fi
    fi
fi

test_begin "bug-create-array-table-tag-failure" "Batch create reports a created bug on tag failure"
run_bzr_raw --output table bug create --from-json "$_FJ/comment-tag-fail.json"
if assert_exit_code 11 && assert_stdout_contains '^Created bugs: #[0-9][0-9]*$'; then
    _created_id=$(sed 's/^Created bugs: #//' "$BZR_STDOUT")
    _created="Bug #$_created_id (item 0) was created"
    if assert_stderr_contains "$_created, but its comment_tags step failed:" &&
        assert_stderr_not_contains "Failed to create bug"; then
        test_pass
    fi
fi

test_begin "bug-update-clears-existing-flag" "bug update clears an existing flag with the X status"
run_bzr bug update "$FID" --flag 'bzr-bug-reviewX'
if assert_success; then
    run_bzr bug view "$FID"
    if assert_success &&
        assert_json '[.flags[]? | select(.name == "bzr-bug-review")] | length' "0"; then test_pass; fi
fi

test_begin "batch-create-direct-error-identity" "batch create preserves direct typed failures"
jq '.[0] | del(.comment_tags) | [., (.component = "missing-batch-error-component")]' \
  "$_FJ/comment-tag-fail.json" >"$_FJ/mixed-create-error.json"
run_bzr bug create --from-json "$_FJ/mixed-create-error.json"
if assert_exit_code 11 &&
  assert_json '.created | length' "1" &&
  assert_json '.failed[0].index' "1" &&
  assert_json '.failed[0].error_type' "api" &&
  assert_json '.failed[0].exit_code' "4" &&
  assert_json '.failed[0] | has("step")' "false"; then test_pass; fi
_BI_MARK=$(unique_name body-inputs)
printf '%s' "$_BI_MARK" >"$_FJ/comment.txt"
test_begin "body-inputs-create-comment-file" "create follows up from a file"
run_bzr bug create "${_CF[@]}" --summary "body file" --with-comment-file "$_FJ/comment.txt"
if assert_success; then
  _BI_ID=$(jq -r '.id' "$BZR_STDOUT")
  run_bzr comment list "$_BI_ID"
  if assert_json_contains '[.[].text] | join("\n")' "$_BI_MARK"; then test_pass; fi
fi

test_begin "body-inputs-create-private-stdin" "private stdin follow-up is hidden from public"
run_bzr bug create "${_CF[@]}" --summary "private body" \
  --with-comment-file - --with-comment-private <"$_FJ/comment.txt"
if assert_success; then
  _BI_ID=$(jq -r '.id' "$BZR_STDOUT")
  run_bzr comment list "$_BI_ID"
  if assert_success && jq -e --arg body "$_BI_MARK" \
    'any(.[]; .text == $body and .is_private == true)' "$BZR_STDOUT" >/dev/null; then
    run_bzr_raw --json --server public comment list "$_BI_ID"
    if assert_success && jq -e --arg body "$_BI_MARK" \
      'any(.[]; .text == "d") and all(.[]; .text != $body)' "$BZR_STDOUT" >/dev/null; then
      test_pass
    else
      test_fail "private follow-up was visible to the public fixture"
    fi
  else
    test_fail "admin fixture did not observe the private follow-up"
  fi
fi

test_begin "body-inputs-create-private-preview" "private preview resolves stdin without creating"
run_bzr bug create "${_CF[@]}" --summary "preview body" --whiteboard "$_BI_MARK" \
  --with-comment-file - --with-comment-private --dry-run <"$_FJ/comment.txt"
if assert_success && assert_json '.changes.comment_private' true &&
  assert_json '.changes.comment' "$_BI_MARK"; then
  run_bzr bug list --whiteboard "$_BI_MARK"
  if assert_success && assert_json_array_length '.' 0; then test_pass; fi
fi

printf ' \n' >"$_FJ/empty.txt"
for _BI_CASE in empty missing dash-path double implicit conflict reserved; do
  _BI_ARGS=("${_CF[@]}" --summary "invalid body" --whiteboard "$_BI_MARK")
  _BI_EXIT=7
  case $_BI_CASE in
  empty)
    test_begin "body-inputs-create-reject-empty" "empty follow-up writes nothing"
    _BI_ARGS+=(--with-comment-file "$_FJ/empty.txt")
    ;;
  missing)
    test_begin "body-inputs-create-reject-missing" "missing follow-up writes nothing"
    _BI_ARGS+=(--with-comment-file "$_FJ/missing.txt")
    ;;
  dash-path)
    test_begin "body-inputs-create-reject-dash-path" "dash directory path writes nothing"
    _BI_ARGS+=(--with-comment-file=-/)
    ;;
  double)
    test_begin "body-inputs-create-reject-double" "double stdin writes nothing"
    _BI_ARGS=(--product FuncTestProd --component Backend --summary invalid
      --whiteboard "$_BI_MARK" --description - --with-comment-file -)
    ;;
  implicit)
    test_begin "body-inputs-create-reject-implicit" "implicit competing stdin writes nothing"
    _BI_ARGS=(--product FuncTestProd --component Backend --summary invalid
      --whiteboard "$_BI_MARK" --with-comment-file -)
    ;;
  conflict)
    test_begin "body-inputs-create-reject-conflict" "conflicting comment sources write nothing"
    _BI_ARGS+=(--with-comment note --with-comment-file "$_FJ/comment.txt")
    _BI_EXIT=2
    ;;
  reserved)
    test_begin "body-inputs-create-reject-reserved" "reserved privacy key writes nothing"
    _BI_ARGS+=(--with-comment note --field comment_private=true)
    ;;
  esac
  run_bzr bug create "${_BI_ARGS[@]}" <"$_FJ/comment.txt"
  if assert_exit_code "$_BI_EXIT"; then
    run_bzr bug list --whiteboard "$_BI_MARK"
    if assert_success && assert_json_array_length '.' 0; then test_pass; fi
  fi
done
printf '%s' '[{"id":100}]' >"$_FJ/update-body.json"
printf '%s' '{}' >"$_FJ/update-fields.json"
for _BI_UPDATE in array fields; do
  case $_BI_UPDATE in
  array)
    test_begin "body-inputs-update-array-dash-path" "array update treats dash directory as a file"
    _BI_ARGS=(--from-json "$_FJ/update-body.json" --comment-file=-/)
    ;;
  fields)
    test_begin "body-inputs-update-fields-dash-path" "update fields stdin has no false file conflict"
    _BI_ARGS=(100 --field-json - --comment-file=-/.)
    ;;
  esac
  run_bzr bug update "${_BI_ARGS[@]}" <"$_FJ/update-fields.json"
  if assert_exit_code 7 && assert_stderr_contains 'could not be read' &&
    assert_stderr_not_contains 'stdin'; then test_pass; fi
done
unset _BI_UPDATE
for _BI_SOURCE in inline-stdin file-stdin file; do
  case $_BI_SOURCE in
  inline-stdin)
    test_begin "body-inputs-batch-inline-stdin" "batch reads inline-selected stdin once"
    _BI_ARGS=(--description -)
    ;;
  file-stdin)
    test_begin "body-inputs-batch-file-stdin" "batch reads file-selected stdin once"
    _BI_ARGS=(--description-file -)
    ;;
  file)
    test_begin "body-inputs-batch-file" "batch applies one description file uniformly"
    _BI_ARGS=(--description-file "$_FJ/comment.txt")
    ;;
  esac
  run_bzr bug create --from-json "$_FJ/arr.json" "${_BI_ARGS[@]}" <"$_FJ/comment.txt"
  if assert_success && assert_json '.created | length' 2; then
    jq -r '.created[]' "$BZR_STDOUT" >"$_FJ/batch-ids"
    _BI_BATCH_OK=1
    while IFS= read -r _BI_ID; do
      run_bzr comment list "$_BI_ID"
      if ! assert_success || ! assert_json '.[0].text' "$_BI_MARK"; then _BI_BATCH_OK=0; fi
    done <"$_FJ/batch-ids"
    if [[ $_BI_BATCH_OK -eq 1 ]]; then test_pass; fi
  fi
done
unset _BI_SOURCE _BI_BATCH_OK
unset _BI_MARK _BI_ID _BI_CASE _BI_ARGS _BI_EXIT
rm -r "$_FJ"
unset _CF _FJ _WB _GROUP_WB CFID FID OID MID GID CCID JCID _CA_FILE _CA_MARK TID

echo ""

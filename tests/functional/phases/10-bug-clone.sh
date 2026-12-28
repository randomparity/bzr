# 10-bug-clone
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

CLONE_ID=''

# ══════════════════════════════════════════════════════════════════════
# Phase 10: Bug Clone
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 10: Bug Clone ───────────────────────────────────────"

_BI_CLONE_FILE=$(mktemp "$FUNC_CONFIG_DIR/clone-description.XXXXXX")
printf 'clone description from file' >"$_BI_CLONE_FILE"
for _BI_SOURCE in file stdin; do
  _BI_PATH=$_BI_CLONE_FILE
  if [[ $_BI_SOURCE == stdin ]]; then
    test_begin "body-inputs-clone-stdin" "clone description from stdin"
    _BI_PATH=-
  else
    test_begin "body-inputs-clone-file" "clone description from file"
  fi
  if [[ -z "$BUG3" ]]; then
    test_skip "no BUG3"
    continue
  fi
  run_bzr bug clone "$BUG3" --description-file "$_BI_PATH" --no-comment <"$_BI_CLONE_FILE"
  if assert_success; then
    _BI_CLONE_ID=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr comment list "$_BI_CLONE_ID"
    if assert_json '.[0].text' 'clone description from file'; then test_pass; fi
  fi
done
test_begin "body-inputs-clone-literal-dash" "clone inline dash remains literal"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --description - --no-comment
  if assert_success; then
    _BI_CLONE_ID=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr comment list "$_BI_CLONE_ID"
    if assert_json '.[0].text' '-'; then test_pass; fi
  fi
else test_skip "no BUG3"; fi
test_begin "body-inputs-clone-empty-preview" "empty clone description overrides source"
: >"$_BI_CLONE_FILE"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --description-file "$_BI_CLONE_FILE" --dry-run
  if assert_success && assert_json '.changes.description' ''; then test_pass; fi
else test_skip "no BUG3"; fi
test_begin "body-inputs-clone-preview" "clone file preview creates no bug"
_BI_CLONE_MARK=$(unique_name clone-body)
printf 'clone description from file' >"$_BI_CLONE_FILE"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --description-file "$_BI_CLONE_FILE" --whiteboard "$_BI_CLONE_MARK" --dry-run
  if assert_success && assert_json '.changes.description' 'clone description from file'; then
    run_bzr bug list --whiteboard "$_BI_CLONE_MARK"
    if assert_success && assert_json_array_length '.' 0; then test_pass; fi
  fi
else test_skip "no BUG3"; fi
test_begin "body-inputs-clone-conflict" "clone description sources conflict before writing"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --description literal --description-file - \
    --whiteboard "$_BI_CLONE_MARK" <"$_BI_CLONE_FILE"
  if assert_exit_code 2; then
    run_bzr bug list --whiteboard "$_BI_CLONE_MARK"
    if assert_success && assert_json_array_length '.' 0; then test_pass; fi
  fi
else test_skip "no BUG3"; fi
test_begin "body-inputs-clone-missing" "clone missing file fails before writing"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --description-file "${_BI_CLONE_FILE}.missing" \
    --whiteboard "$_BI_CLONE_MARK"
  if assert_exit_code 7; then
    run_bzr bug clone "$BUG3" --description-file=-/ --whiteboard "$_BI_CLONE_MARK" <"$_BI_CLONE_FILE"
    if assert_exit_code 7; then
      run_bzr bug list --whiteboard "$_BI_CLONE_MARK"
      if assert_success && assert_json_array_length '.' 0; then test_pass; fi
    fi
  fi
else test_skip "no BUG3"; fi
unlink "$_BI_CLONE_FILE"
unset _BI_CLONE_FILE _BI_SOURCE _BI_PATH _BI_CLONE_ID _BI_CLONE_MARK
test_begin "bug-clone-defaults" "bug clone (defaults)"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3"
  if assert_success && assert_json_exists '.id'; then
    CLONE_ID=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
  fi
else test_skip "no BUG3"; fi

test_begin "bug-view-verify-clone-fields" "bug view (verify clone fields)"
if [[ -n "$CLONE_ID" ]]; then
  run_bzr bug view "$CLONE_ID"
  if assert_success && assert_json '.summary' "Clone source bug" &&
    assert_json '.priority' "Highest" && assert_json '.platform' "PC"; then
    test_pass
  fi
else test_skip "no CLONE_ID"; fi

test_begin "bug-clone-with-overrides" "bug clone (with overrides)"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --summary "Overridden summary" --no-comment --op-sys Linux --platform PC
  if assert_success && assert_json_exists '.id'; then test_pass; fi
else test_skip "no BUG3"; fi

test_begin "bug-clone-add-depends-on" "bug clone --add-depends-on"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --summary "Depends on source" --add-depends-on --no-cc --no-keywords --op-sys Linux --platform PC
  if assert_success && assert_json_exists '.id'; then test_pass; fi
else test_skip "no BUG3"; fi

test_begin "bug-clone-copies-source-metadata" "bug clone copies source metadata"
if [[ -n "$BUG3" ]]; then
  run_bzr bug update "$BUG3" --url "http://example.com/source-$BUG3" \
    --whiteboard "clone-source-$BUG3" --target-milestone=--- \
    --deadline 2026-12-29
  if assert_success; then
    run_bzr bug clone "$BUG3" --op-sys Linux --platform PC --no-comment
    if assert_success && assert_json_exists '.id'; then
      _CL_META=$(jq -r '.id' "$BZR_STDOUT")
      run_bzr bug view "$_CL_META"
      if assert_json '.url' "http://example.com/source-$BUG3" &&
        assert_json '.whiteboard' "clone-source-$BUG3" &&
        assert_json '.deadline' "2026-12-29"; then test_pass; fi
    fi
  fi
else test_skip "no BUG3"; fi

test_begin "bug-clone-metadata-overrides" "bug clone metadata overrides"
if [[ -n "$BUG3" ]]; then
  _CL_WB="clone-override-$$"
  run_bzr bug clone "$BUG3" --op-sys Linux --platform PC --no-comment \
    --url "http://example.com/clone-override" --whiteboard "$_CL_WB" \
    --target-milestone=--- --deadline 2026-12-28 \
    --cc "$ADMIN_EMAIL" --flag 'bzr_bug_review?'
  if assert_success && assert_json_exists '.id'; then
    _CL_OVERRIDE=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr bug view "$_CL_OVERRIDE"
    if assert_json '.url' "http://example.com/clone-override" &&
      assert_json '.whiteboard' "$_CL_WB" &&
      assert_json_contains '[.flags[].name] | join(",")' "bzr_bug_review"; then test_pass; fi
  fi
else test_skip "no BUG3"; fi
unset _CL_META _CL_WB _CL_OVERRIDE

echo ""

# #1368: the primary write is committed before its follow-up fails.
_CB_MARKER="compound-recovery-$$-$RANDOM"
_CB_PROXY_PID=''
_compound_proxy_cleanup() {
  local phase_status=$?
  if [[ -n $_CB_PROXY_PID ]]; then
    if ! stop_fixture_process "$_CB_PROXY_PID"; then phase_status=1; fi
  fi
  phase_cleanup
  exit "$phase_status"
}
trap _compound_proxy_cleanup EXIT
test_begin "compound-update-tag-failure-preserves-write" "single update reports its committed write after tag failure"
if [[ -n "$BUG3" ]]; then
  python3 "$SCRIPT_DIR/retry-status-proxy.py" "$BZ_URL" GET "/rest/bug/$BUG3/comment" \
    "$FUNC_CONFIG_DIR/compound-port" "$FUNC_CONFIG_DIR/compound-counts" \
    >"$FUNC_CONFIG_DIR/compound-proxy.log" 2>&1 &
  _CB_PROXY_PID=$!
  for _CB_ATTEMPT in {1..50}; do
    [[ ! -s "$FUNC_CONFIG_DIR/compound-port" ]] || break
    kill -0 "$_CB_PROXY_PID" 2>/dev/null || break
    sleep 0.1
  done
  if [[ -s "$FUNC_CONFIG_DIR/compound-port" ]]; then
    _CB_PORT=$(<"$FUNC_CONFIG_DIR/compound-port")
    export BZR_COMPOUND_KEY="$API_KEY"
    run_bzr --server-url "http://127.0.0.1:$_CB_PORT" --server-email "$ADMIN_EMAIL" \
      --server-api-key-env BZR_COMPOUND_KEY --api rest --retry 0 \
      bug update "$BUG3" --whiteboard "$_CB_MARKER" --comment "$_CB_MARKER" --comment-tag q1368
    if assert_exit_code 11 && assert_json '.id' "$BUG3" &&
      assert_json '.failed[0].step' comment_tags &&
      assert_json '.failed[0].error | contains("429")' true &&
      assert_stderr_contains "warning: updated bug #$BUG3"; then
      if jq -e '. == [200]' "$FUNC_CONFIG_DIR/compound-counts" >/dev/null; then
        cp "$BZR_STDOUT" "$FUNC_CONFIG_DIR/compound-update-result.json"
        stop_fixture_process "$_CB_PROXY_PID"
        _CB_PROXY_PID=''
        run_bzr bug view "$BUG3"
        if assert_success && assert_json '.whiteboard' "$_CB_MARKER"; then
          run_bzr comment list "$BUG3"
          if assert_success &&
            assert_json "[.[] | select(.text == \"$_CB_MARKER\")] | length" 1; then
            test_pass
          fi
        fi
      else test_fail "expected exactly one successful upstream comment lookup"; fi
    fi
  else
    test_fail "compound lookup proxy did not publish its port"
  fi
  if [[ -n $_CB_PROXY_PID ]]; then
    stop_fixture_process "$_CB_PROXY_PID"
    _CB_PROXY_PID=''
  fi
  unset BZR_COMPOUND_KEY
else test_skip "no BUG3"; fi

test_begin "compound-update-unconfirmed-skips-tags" "HTTP 202 leaves older comments untouched"
if [[ -n "$BUG3" ]]; then
  run_bzr --api rest comment list "$BUG3"
  if assert_success && assert_json 'length > 0' true; then
    cp "$BZR_STDOUT" "$FUNC_CONFIG_DIR/older-comments.json"
    python3 "$SCRIPT_DIR/retry-status-proxy.py" "$BZ_URL" PUT "/rest/bug/$BUG3" \
      "$FUNC_CONFIG_DIR/pending-port" "$FUNC_CONFIG_DIR/pending-counts" status 202 \
      >"$FUNC_CONFIG_DIR/pending-proxy.log" 2>&1 &
    _CB_PROXY_PID=$!
    for _CB_ATTEMPT in {1..50}; do
      [[ ! -s "$FUNC_CONFIG_DIR/pending-port" ]] || break
      kill -0 "$_CB_PROXY_PID" 2>/dev/null || break
      sleep 0.1
    done
    if [[ -s "$FUNC_CONFIG_DIR/pending-port" ]]; then
      _CB_PORT=$(<"$FUNC_CONFIG_DIR/pending-port")
      export BZR_COMPOUND_KEY="$API_KEY"
      run_bzr --server-url "http://127.0.0.1:$_CB_PORT" --server-email "$ADMIN_EMAIL" \
        --server-api-key-env BZR_COMPOUND_KEY --api rest \
        bug update "$BUG3" --comment "pending-$_CB_MARKER" --comment-tag q1585
      unset BZR_COMPOUND_KEY
      if assert_exit_code 11 && assert_json '.failed[0].step' comment_tags &&
        assert_json '.failed[0].error | contains("skipped")' true &&
        assert_json '.updates[0].outcome' unknown &&
        assert_json '.updates[0] | has("receipt") and .receipt == null' true &&
        assert_stderr_contains "identify the intended comment"; then
        run_bzr --api rest comment list "$BUG3"
        if assert_success &&
          jq -e '. == [202]' "$FUNC_CONFIG_DIR/pending-counts" >/dev/null &&
          jq -e --slurpfile old "$FUNC_CONFIG_DIR/older-comments.json" \
            '. == $old[0]' "$BZR_STDOUT" >/dev/null; then
          test_pass
        else test_fail "expected one update attempt and unchanged older comments"; fi
      fi
    else test_fail "pending update proxy did not publish its port"; fi
    stop_fixture_process "$_CB_PROXY_PID"
    _CB_PROXY_PID=''
  fi
else test_skip "no BUG3"; fi
trap phase_cleanup EXIT

test_begin "compound-update-published-schema" "published update schema describes the live recovery body"
if [[ -s "$FUNC_CONFIG_DIR/compound-update-result.json" ]]; then
  run_bzr_raw schema compound-update-result
  if assert_success; then
    if jq -e --slurpfile result "$FUNC_CONFIG_DIR/compound-update-result.json" '
      .properties.failed.minItems == 1 and
      .properties.failed.items.properties.step.enum == [$result[0].failed[0].step] and
      .required == ["resource", "action", "id", "failed"] and
      .additionalProperties == false
    ' "$BZR_STDOUT" >/dev/null; then
      test_pass
    else test_fail "published update schema disagrees with live recovery"; fi
  fi
else test_skip "no partial update result"; fi

# Restrict the SQL fault to this clone's supplementary comment. Description
# insertion and bug creation still reach the real server without a proxy.
_CB_TRIGGER="bzr_q1368_$$_$RANDOM"
_CB_TRIGGER_ACTIVE=0
_CB_DROP="$FUNC_CONFIG_DIR/compound-drop.sql"
printf 'DROP TRIGGER %s;\n' "$_CB_TRIGGER" >"$_CB_DROP"
_compound_cleanup() {
  local phase_status=$?
  if [[ $_CB_TRIGGER_ACTIVE == 1 ]]; then
    if ! run_bugzilla_sql_file "$_CB_DROP"; then
      echo "ERROR: could not remove compound comment fixture trigger" >&2
      phase_status=1
    fi
  fi
  phase_cleanup
  exit "$phase_status"
}
trap _compound_cleanup EXIT

test_begin "compound-clone-comment-failure-preserves-write" "clone reports its new ID when the back-reference fails"
if [[ $BUG3 =~ ^[0-9]+$ ]]; then
  cat >"$FUNC_CONFIG_DIR/compound-reject.sql" <<SQL
DELIMITER //
CREATE TRIGGER \`$_CB_TRIGGER\` BEFORE INSERT ON longdescs FOR EACH ROW
BEGIN
  IF NEW.thetext = 'Cloned from bug #$BUG3' THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'compound comment fixture rejection';
  END IF;
END//
DELIMITER ;
SQL
  if run_bugzilla_sql_file "$FUNC_CONFIG_DIR/compound-reject.sql"; then
    _CB_TRIGGER_ACTIVE=1
    run_bzr bug clone "$BUG3" --summary "$_CB_MARKER" --description "compound description"
    if assert_exit_code 11 && assert_json_exists '.id' &&
      assert_json '.failed[0].step' comment &&
      assert_json '.failed[0].error | length > 0' true &&
      assert_stderr_contains 'warning: created bug #'; then
      _CB_CREATED=$(jq -r '.id' "$BZR_STDOUT")
      run_bzr bug list --summary "$_CB_MARKER"
      if assert_success && assert_json "[.[].id] == [$_CB_CREATED]" true; then
        run_bzr comment list "$_CB_CREATED"
        if assert_success && assert_json '[.[] | select(.text == "compound description")] | length' 1 &&
          assert_json "[.[] | select(.text == \"Cloned from bug #$BUG3\")] | length" 0; then
          test_pass
        fi
      fi
    fi
    run_bugzilla_sql_file "$_CB_DROP"
    _CB_TRIGGER_ACTIVE=0
  else test_fail "could not create compound comment rejection fixture"; fi
else test_skip "no numeric BUG3"; fi
trap phase_cleanup EXIT

test_begin "compound-clone-success-after-fixture-cleanup" "clone full success retains its normal result after fixture cleanup"
if [[ -n "$BUG3" ]]; then
  run_bzr bug clone "$BUG3" --description "compound success control"
  if assert_success && assert_json '.action' created && assert_json 'has("failed")' false; then
    _CB_CREATED=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr comment list "$_CB_CREATED"
    if assert_success &&
      assert_json "[.[] | select(.text == \"Cloned from bug #$BUG3\")] | length" 1; then test_pass; fi
  fi
else test_skip "no BUG3"; fi

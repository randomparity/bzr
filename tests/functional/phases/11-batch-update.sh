# 11-batch-update
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 11: Batch Update
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 11: Batch Update ────────────────────────────────────"

test_begin "bug-update-batch-two-bugs" "bug update (batch — two bugs)"
if [[ -n "$BUG2" ]] && [[ -n "$BUG4" ]]; then
    run_bzr bug update "$BUG2" "$BUG4" --whiteboard "batch-test"
    if assert_success; then test_pass; fi
else test_skip "no BUG2/BUG4"; fi

test_begin "bug-view-verify-batch-bug2" "bug view (verify batch — bug2)"
if [[ -n "$BUG2" ]]; then
    run_bzr bug view "$BUG2"
    if assert_success && assert_json '.whiteboard' "batch-test"; then test_pass; fi
else test_skip "no BUG2"; fi

test_begin "bug-view-verify-batch-bug4" "bug view (verify batch — bug4)"
if [[ -n "$BUG4" ]]; then
    run_bzr bug view "$BUG4"
    if assert_success && assert_json '.whiteboard' "batch-test"; then test_pass; fi
else test_skip "no BUG4"; fi

test_begin "bug-update-duplicate-positional" "bug update rejects duplicate positional IDs"
if [[ -n "$BUG2" ]] && [[ -n "$BUG4" ]]; then
    run_bzr --yes bug update "$BUG2" "$BUG4" "0$BUG2" --whiteboard "duplicate-positional"
    if assert_exit_code 7 && assert_stderr_json '.error.value' "$BUG2" &&
        assert_stdout_empty; then
        run_bzr bug view "$BUG2"
        if assert_json '.whiteboard' "batch-test"; then test_pass; fi
    fi
else test_fail "missing BUG2/BUG4 fixtures"; fi

test_begin "bug-update-duplicate-json-stdin" "bug update rejects duplicate IDs in stdin JSON"
if [[ -n "$BUG2" ]] && [[ -n "$BUG4" ]]; then
    _BATCH_UPDATE_JSON="$FUNC_CONFIG_DIR/batch-update.json"
    write_json_fixture "$_BATCH_UPDATE_JSON" "[
        {\"id\":$BUG2,\"whiteboard\":\"duplicate-json\"},
        {\"id\":$BUG4,\"whiteboard\":\"duplicate-json\"},
        {\"id\":$BUG2,\"whiteboard\":\"duplicate-json\"}
    ]"
    run_bzr --yes bug update --from-json - <"$_BATCH_UPDATE_JSON"
    if assert_exit_code 7 && assert_stderr_json '.error.value' "$BUG2" &&
        assert_stdout_empty; then
        run_bzr bug view "$BUG2"
        if assert_json '.whiteboard' "batch-test"; then test_pass; fi
    fi
    unset _BATCH_UPDATE_JSON
else test_fail "missing BUG2/BUG4 fixtures"; fi

test_begin "bug-update-duplicate-preview" "bug update rejects duplicate IDs without credentials"
if [[ -n "$BUG2" ]]; then
    _BATCH_UPDATE_OBJECT="$FUNC_CONFIG_DIR/batch-update-object.json"
    write_json_fixture "$_BATCH_UPDATE_OBJECT" '{"whiteboard":"duplicate-preview"}'
    run_bzr --config "$FUNC_CONFIG_DIR/batch-update-no-config.toml" --dry-run \
        bug update "$BUG2" "$BUG2" --from-json "$_BATCH_UPDATE_OBJECT"
    if assert_exit_code 7 && assert_stderr_json '.error.value' "$BUG2" &&
        assert_stdout_empty; then test_pass; fi
    unset _BATCH_UPDATE_OBJECT
else test_fail "missing BUG2 fixture"; fi

echo ""

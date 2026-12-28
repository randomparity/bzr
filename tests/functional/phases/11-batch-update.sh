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
    run_bzr bug update "$BUG2" "$BUG4" --whiteboard "batch-test" \
        --receipt-file "$FUNC_CONFIG_DIR/batch.jsonl"
    if assert_success &&
        assert_json '.updates | map(.id) | join(",")' "$BUG2,$BUG4" &&
        assert_json '.updates | all(.outcome == "confirmed")' true &&
        assert_json '.updates | all(.receipt.last_change_time | length > 0)' true; then
        if jq -se --arg server "$BZ_URL" --slurpfile result "$BZR_STDOUT" '
            .[0] == {version:1,server:$server,ids:($result[0].updates | map(.id))}
            and .[1:] == $result[0].updates' "$FUNC_CONFIG_DIR/batch.jsonl" >/dev/null; then
            test_pass
        else
            test_fail "receipt header or records do not match this update"
        fi
    fi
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

test_begin "bug-update-receipt-header" "receipt header schema without credentials"
run_bzr --config "$FUNC_CONFIG_DIR/batch-update-no-config.toml" schema bug-update-receipt-header
if assert_success && assert_json '.properties.version.const' 1 &&
    assert_json '.required | sort | join(",")' "ids,server,version"; then test_pass; fi

test_begin "bug-update-receipt-preview" "bug update preview has no receipt without credentials"
if [[ -n "$BUG2" ]]; then
    run_bzr --config "$FUNC_CONFIG_DIR/batch-update-no-config.toml" --dry-run \
        bug update "$BUG2" --whiteboard preview --receipt-file "$FUNC_CONFIG_DIR/preview.jsonl"
    if assert_success && assert_json '.action' dry-run &&
        assert_json 'has("updates")' false; then
        if [[ -e "$FUNC_CONFIG_DIR/preview.jsonl" ]]; then
            test_fail "dry run created a receipt file"
        else
            test_pass
        fi
    fi
else test_fail "missing BUG2 fixture"; fi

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

test_begin "bug-update-duplicate-before-prompt" "bug update rejects duplicates before prompting"
if [[ -z "$BUG2" ]]; then
    test_fail "missing BUG2 fixture"
elif python3 - "$BZR_BIN" "$BUG2" "$FUNC_CONFIG_DIR/batch-update-tty.json" <<'PYTHON'
import json
import os
import subprocess
import sys
from pathlib import Path

binary, bug_id, fixture = sys.argv[1:]
entries = [{"id": int(bug_id), "whiteboard": "duplicate-tty"}] * 11
Path(fixture).write_text(json.dumps(entries), encoding="utf-8")
master, slave = os.openpty()
try:
    result = subprocess.run(
        [binary, "--json", "bug", "update", "--from-json", fixture],
        stdin=slave,
        capture_output=True,
        check=False,
        timeout=15,
    )
finally:
    os.close(slave)
    os.close(master)
if result.returncode != 7 or result.stdout:
    sys.exit(f"expected exit 7 with empty stdout, got exit {result.returncode}")
error = json.loads(result.stderr)["error"]
if error["field"] != "ids" or error["value"] != bug_id:
    sys.exit("expected the duplicate bug ID in the input error")
PYTHON
then
    test_pass
else
    test_fail "interactive update did not reject duplicates before prompting"
fi

echo ""

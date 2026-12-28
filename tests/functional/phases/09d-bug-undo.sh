# shellcheck shell=bash
# Sourced after products and components. Own each bug and receipt.
echo "── Phase 9d: Undo guarded bug updates ──────────────────────"

_undo_args=(--product FuncTestProd --component Backend --description "undo fixture"
  --platform PC --op-sys Linux --severity normal --priority Normal)

undo_round_trip() {
  local id peer receipt before fields
  fields='{summary, whiteboard, url, priority, severity, platform, op_sys, assigned_to}'
  receipt="$FUNC_CONFIG_DIR/round-trip.jsonl"
  id=$(make_bug "${_undo_args[@]}" --summary "Before, original")
  peer="undo-$id@test.bzr"
  run_bzr user create --email "$peer" --real-name "Undo Peer" --password "TestPass1!"
  assert_success || return 1
  run_bzr bug view "$id"
  assert_success || return 1
  before=$(jq -c "$fields" "$BZR_STDOUT") || return 1

  run_bzr bug update "$id" --receipt-file "$receipt" --summary "After, revised" \
    --whiteboard "alpha, beta" --url https://example.com/undo --priority High \
    --severity major --platform All --field op_sys=All --assignee "$peer" \
    --alias "kept-$id" --comment "retained note"
  assert_success || return 1
  run_bzr bug undo "$receipt" --dry-run
  assert_success && assert_json '.rows[0].status' preview &&
    assert_json '.rows[0].fields | sort | join(",")' \
      'assigned_to,op_sys,platform,priority,severity,summary,url,whiteboard' &&
    assert_json_exists '.rows[0].skipped.alias' || return 1
  run_bzr bug view "$id"
  assert_success && assert_json '.summary' "After, revised" &&
    assert_json '.assigned_to' "$peer" || return 1

  run_bzr bug undo "$receipt"
  assert_success && assert_json '.rows[0].status' confirmed &&
    assert_json_exists '.rows[0].skipped.alias' || return 1
  run_bzr bug view "$id"
  assert_success && assert_json "$fields | tojson" "$before" &&
    assert_json '.alias[0]' "kept-$id" || return 1
  run_bzr comment list "$id"
  assert_success && assert_stdout_contains 'retained note'
}

undo_refusal() {
  local first second receipt clock foreign
  first=$(make_bug "${_undo_args[@]}" --summary "undo first")
  second=$(make_bug "${_undo_args[@]}" --summary "undo second")
  receipt="$FUNC_CONFIG_DIR/partial.jsonl"
  foreign="$FUNC_CONFIG_DIR/foreign.jsonl"
  run_bzr bug update --receipt-file "$receipt" --from-json - <<JSON
[{"id":$first,"priority":"High"},{"id":$second,"alias":"guarded-$second"}]
JSON
  assert_success || return 1
  jq -c 'if has("server") then .server += "/elsewhere" else . end' "$receipt" >"$foreign" || return 1
  run_bzr bug undo "$foreign"
  assert_exit_code 7 || return 1
  clock=$(jq -sr '.[2].receipt.last_change_time' "$receipt") || return 1
  # Bugzilla clocks have one-second resolution.
  sleep 1
  run_bzr bug update "$second" --whiteboard "intervening"
  assert_success && wait_for_changed "$second" "$clock" || return 1
  run_bzr bug undo "$receipt" --dry-run
  assert_exit_code 11 && assert_json '.rows[1].failure.evidence.fields.status' available || return 1
  run_bzr bug undo "$receipt"
  assert_exit_code 11 && assert_json '.rows[0].status' unattempted &&
    assert_json '.rows[1].status' refused && assert_json_exists '.rows[1].skipped.alias' &&
    assert_json '.rows[1].failure.evidence.fields.status' available || return 1
  run_bzr bug view "$first"
  assert_success && assert_json '.priority' High || return 1
  run_bzr bug view "$second"
  assert_success && assert_json '.whiteboard' intervening && assert_json '.alias[0]' "guarded-$second"
}

test_begin "bug-undo-round-trip" "restore seven scalar fields and assignment while retaining alias and comment"
if undo_round_trip; then test_pass; else test_fail "undo round trip failed"; fi

test_begin "bug-undo-refusal" "refuse foreign receipts and stale batches including skip-only targets"
if undo_refusal; then test_pass; else test_fail "undo preflight failed"; fi

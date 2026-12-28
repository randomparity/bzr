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

assert_undo_row() {
  local id=$1 outcome=$2 field=$3
  assert_success && assert_json '.rows | length' 1 &&
    assert_json '.rows[0].id' "$id" &&
    assert_json '.rows[0].status' "$outcome" || return 1
  if [[ $outcome == noop ]]; then
    assert_json '.rows[0].fields' '[]' &&
      assert_json '.rows[0].skipped.keywords' 'reverse conditions not established'
  else
    assert_json '.rows[0].fields | tojson' "[\"$field\"]" &&
      assert_json '.rows[0].skipped' '{}'
  fi
}

undo_single_field() {
  local id=$1 field=$2 edited=$3 final=$4
  [[ $id =~ ^[1-9][0-9]*$ ]] || return 1
  shift 4
  local receipt="$FUNC_CONFIG_DIR/undo-$id.jsonl" before
  local preview=preview live=confirmed

  run_bzr bug update "$id" --receipt-file "$receipt" "$@"
  assert_success || return 1
  if [[ $final == noop ]]; then
    # An ambiguous delta gets the same omission reason before the catalogue lookup.
    if ! jq -es '.[1].receipt.changes == {keywords: {added: "", removed: "fix-needed"}}' \
      "$receipt" >/dev/null; then
      test_fail "expected a receipt removing only fix-needed"
      return 1
    fi
    preview=noop
    live=noop
    final=$edited
  fi

  run_bzr bug view "$id"
  assert_success && assert_json ".$field | tojson" "$edited" || return 1
  before=$(jq -c . "$BZR_STDOUT") || return 1

  run_bzr bug undo "$receipt" --dry-run
  assert_undo_row "$id" "$preview" "$field" && assert_json '.dry_run' true || return 1
  run_bzr bug view "$id"
  assert_success && assert_json 'tojson' "$before" || return 1

  run_bzr bug undo "$receipt"
  assert_undo_row "$id" "$live" "$field" && assert_json '.dry_run' false || return 1
  run_bzr bug view "$id"
  assert_success && assert_json ".$field | tojson" "$final"
}

undo_milestone() {
  local id sql="$FUNC_CONFIG_DIR/undo-milestone.sql"
  cat >"$sql" <<'SQL' || return 1
INSERT INTO milestones (product_id, value)
SELECT id, 'M2' FROM products WHERE name = 'FuncTestProd'
ON DUPLICATE KEY UPDATE value = 'M2';
SQL
  run_bugzilla_sql_file "$sql" || return 1
  id=$(make_bug "${_undo_args[@]}" --summary "undo milestone" --target-milestone=---)
  undo_single_field "$id" target_milestone '"M2"' '"---"' --target-milestone M2
}

test_begin "bug-undo-milestone" "restore the original active milestone"
if undo_milestone; then test_pass; else test_fail "milestone undo failed"; fi

test_begin "bug-undo-keyword-add" "remove an added keyword"
_undo_id=$(make_bug "${_undo_args[@]}" --summary "undo keyword addition")
if undo_single_field "$_undo_id" keywords '["fix-needed"]' '[]' --keywords-add fix-needed; then
  test_pass
else
  test_fail "undo of keyword addition failed"
fi

test_begin "bug-undo-keyword-remove" "leave a removed keyword absent without proof of activity"
_undo_id=$(make_bug "${_undo_args[@]}" --summary "undo keyword removal" --keywords fix-needed)
if undo_single_field "$_undo_id" keywords '[]' noop --keywords-remove fix-needed; then
  test_pass
else
  test_fail "undo of keyword removal failed"
fi

# 09b-bug-collision
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: none. Creates: its own bugs.
# shellcheck shell=bash
#
# Optimistic-concurrency guard `bug update --expect-unchanged-since` (exit 14
# MidAirCollision). The collision case uses wait_for_changed to make the
# second-granular last_change_time advance deterministically.

# ══════════════════════════════════════════════════════════════════════
# Phase 9b: Mid-air collision guard (--expect-unchanged-since)
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 9b: Mid-air collision guard ───────────────────────"

_CC=(--product FuncTestProd --component Backend --op-sys Linux --platform PC --description d)

test_begin "bug-update-expect-unchanged-since-happy-path" "bug update --expect-unchanged-since happy path"
CID=$(make_bug "${_CC[@]}" --summary "collision happy")
run_bzr bug view "$CID"
# Capture last_change_time only after confirming the view succeeded — otherwise
# BZR_STDOUT is empty and the jq capture would trip set -e and abort the run.
if assert_success; then
    LCT=$(jq -r '.last_change_time' "$BZR_STDOUT" 2>/dev/null || true)
    run_bzr bug update "$CID" --priority High --expect-unchanged-since "$LCT"
    if assert_success; then
        run_bzr bug view "$CID"
        if assert_json '.priority' "High"; then test_pass; fi
    fi
fi

test_begin "bug-update-expect-unchanged-since-detects-collision-exit-14" "bug update --expect-unchanged-since detects collision (exit 14)"
CID=$(make_bug "${_CC[@]}" --summary "collision detect")
run_bzr bug view "$CID"
if assert_success; then
    LCT=$(jq -r '.last_change_time' "$BZR_STDOUT" 2>/dev/null || true)
    # Mutate, then wait until last_change_time strictly advances, so the stale
    # guard timestamp is genuinely older than the server's current value.
    # last_change_time is second-granular: an update in the same second as the
    # create leaves it equal to $LCT, so cross a second boundary first.
    sleep 1
    run_bzr bug update "$CID" --whiteboard "collision-touch"
    if wait_for_changed "$CID" "$LCT"; then
        run_bzr bug update "$CID" --priority Low --expect-unchanged-since "$LCT"
        if assert_exit_code 14; then test_pass; fi
    else
        test_skip "last_change_time did not advance within retry budget"
    fi
fi

test_begin "bug-update-expect-unchanged-since-aborts-whole-batch" "batch collision prevents writes"
MATCH_ID=$(make_bug --marker "collision-original" "${_CC[@]}" --summary "matching batch target")
COLLISION_ID=$(make_bug "${_CC[@]}" --summary "changed batch target")
run_bzr bug view "$MATCH_ID"
if assert_success && assert_json_exists '.last_change_time'; then
    LCT=$(jq -r '.last_change_time' "$BZR_STDOUT")
    # Advance the second target beyond the first target's timestamp before the guarded command.
    sleep 1
    run_bzr bug update "$COLLISION_ID" --whiteboard "collision-changed"
    if assert_success; then
        if wait_for_changed "$COLLISION_ID" "$LCT"; then
            run_bzr --yes bug update "$MATCH_ID" "$COLLISION_ID" \
                --expect-unchanged-since "$LCT" --whiteboard "collision-unexpected"
            if assert_exit_code 14 && assert_stderr_json '.error.bug_id' "$COLLISION_ID"; then
                run_bzr bug view "$MATCH_ID"
                if assert_success && assert_json '.whiteboard' "collision-original"; then
                    run_bzr bug view "$COLLISION_ID"
                    if assert_success && assert_json '.whiteboard' "collision-changed"; then
                        test_pass
                    fi
                fi
            fi
        else
            test_fail "second target's last_change_time did not advance beyond the first target's"
        fi
    fi
fi

# The bzr-triage-bug skill tells agents which activity the guard detects.
test_begin "bug-update-expect-unchanged-since-activity" "guard detects comments and attachments, not tags or linked bugs"
CID=$(make_bug "${_CC[@]}" --summary "collision activity")
LINKED_ID=$(make_bug "${_CC[@]}" --summary "collision linked bug" --blocks "$CID")
_ACTIVITY_FILE="$FUNC_CONFIG_DIR/collision-activity.txt"
echo "activity" >"$_ACTIVITY_FILE"
# check_activity EXIT COMMAND...: run COMMAND between a read and a guarded update that must
# end with EXIT. last_change_time is second-granular, so COMMAND starts in a later second.
check_activity() {
    local expected="$1" before
    shift
    run_bzr bug view "$CID"
    assert_success && assert_json_exists '.last_change_time' || return 1
    before=$(jq -r '.last_change_time' "$BZR_STDOUT")
    sleep 1.1
    run_bzr "$@"
    assert_success || return 1
    run_bzr bug update "$CID" --whiteboard "after $1 $2" --expect-unchanged-since "$before"
    assert_exit_code "$expected"
}
if check_activity 14 comment add "$CID" --body "collision comment" &&
    check_activity 14 attachment upload "$CID" "$_ACTIVITY_FILE"; then
    run_bzr comment list "$CID"
    COMMENT_ID=$(jq -r '.[-1].id' "$BZR_STDOUT" 2>/dev/null || true)
    if check_activity 0 comment tag "$COMMENT_ID" --add collision-tag &&
        check_activity 0 bug tag "$CID" --add collision-tag &&
        check_activity 0 bug update "$LINKED_ID" --priority High; then
        test_pass
    fi
fi

unset -f check_activity
unset _CC CID LCT MATCH_ID COLLISION_ID LINKED_ID COMMENT_ID _ACTIVITY_FILE
echo ""

test_begin "collision-evidence-schema" "publish the shared collision evidence schema"
run_bzr --server public schema collision-evidence
if assert_success && assert_json '.required | sort == ["comments","fields"]' true; then test_pass; fi

test_begin "collision-second-editor" "a second editor changes a field and comments before a guarded write"
collision_second_editor() {
    local id stamp item expected
    run_bzr --server restricted bug create --product FuncTestProd --component Backend \
        --op-sys Linux --platform PC --description d --summary "Before collision"
    assert_success && assert_json_exists '.id' || return 1
    id=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr --server restricted bug view "$id"
    assert_success && assert_json_exists '.last_change_time' || return 1
    stamp=$(jq -r '.last_change_time' "$BZR_STDOUT")
    sleep 1.1
    run_bzr bug update "$id" --summary "After collision" --comment "Second editor"
    assert_success || return 1
    expected='(.fields.entries | any(.who == "admin@test.bzr" and .field == "summary"
        and .removed == "Before collision" and .added == "After collision" and (.when | length > 0)))
        and (.comments.entries | length == 1 and .[0].who == "admin@test.bzr"
        and .[0].id > 0 and (.[0].when | length > 0))'
    run_bzr --server restricted bug update "$id" --summary stale --expect-unchanged-since "$stamp"
    assert_exit_code 14 && assert_stderr_json ".error.evidence | $expected" true || return 1
    item=$(jq -n --argjson id "$id" --arg stamp "$stamp" \
        '{id:$id, summary:"stale", expect_unchanged_since:$stamp}')
    run_bzr --server restricted bug update --from-json - <<<"$item"
    assert_exit_code 14 && assert_stderr_json ".error.evidence | $expected" true || return 1
    run_bzr --server restricted --yes bug update --from-json - <<<"[$item]"
    assert_exit_code 11 && assert_json ".failed[0].evidence | $expected" true || return 1
    run_bzr bug view "$id"
    assert_success && assert_json '.summary' "After collision"
}
if collision_second_editor; then test_pass; fi
unset -f collision_second_editor

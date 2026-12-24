# 15-comments
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants and shared fixture inputs).
# shellcheck shell=bash

COMMENT_ID=''

# ══════════════════════════════════════════════════════════════════════
# Phase 14: Comments
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 14: Comments ───────────────────────────────────────"

test_begin "comment-add-first" "comment add (first)"
if [[ -n "$BUG1" ]]; then
    run_bzr comment add "$BUG1" --body "First test comment"
    if assert_success && assert_json_exists '.id'; then
        COMMENT_ID=$(jq -r '.id' "$BZR_STDOUT")
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "comment-add-second" "comment add (second)"
if [[ -n "$BUG1" ]]; then
    run_bzr comment add "$BUG1" --body "Second comment"
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

# Run `comment add "$BUG1"` with a PTY on stdin; "$@" are env assignments.
# _ADD_FLAGS holds extra global flags.
_ADD_FLAGS=()
_comment_add_at_tty() {
    env "$@" python3 - "$BZR_BIN" "$BUG1" ${_ADD_FLAGS[@]+"${_ADD_FLAGS[@]}"} <<'PYTHON'
import os
import subprocess
import sys

master, slave = os.openpty()
try:
    os.umask(0o022)
    command = [sys.argv[1], "--json", *sys.argv[3:], "comment", "add", sys.argv[2]]
    code = subprocess.run(command, stdin=slave, timeout=90).returncode
finally:
    os.close(slave)
    os.close(master)
sys.exit(code)
PYTHON
}

test_begin "comment-add-private-editor-draft" "comment add opens a private editor draft"
if [[ -n "$BUG1" ]]; then
    _DRAFT_EDITOR="$FUNC_CONFIG_DIR/check-editor"
    cat >"$_DRAFT_EDITOR" <<'SH'
#!/bin/sh
set -eu
test -n "$(find "$1" -prune -type f -perm 0600)"
printf '%s\n' "$1" > "$DRAFT_PATH_RECORD"
printf '%s\n' "Private editor fixture" > "$1"
SH
    chmod 700 "$_DRAFT_EDITOR"
    if _comment_add_at_tty DRAFT_PATH_RECORD="$FUNC_CONFIG_DIR/draft-path" \
        EDITOR="$_DRAFT_EDITOR"; then
        if [[ -s "$FUNC_CONFIG_DIR/draft-path" && ! -e "$(cat "$FUNC_CONFIG_DIR/draft-path")" ]]; then
            run_bzr comment list "$BUG1"
            if assert_success && assert_stdout_contains "Private editor fixture"; then test_pass; fi
        else
            test_fail "editor draft was missing during editing or remained after exit"
        fi
    else
        test_fail "interactive comment add failed its editor permission check or submission"
    fi
else test_skip "no BUG1"; fi

test_begin "comment-add-dry-run-editor" "comment add --dry-run previews the editor text"
if [[ -n "$BUG1" ]]; then
    _DRY_EDITOR="$FUNC_CONFIG_DIR/dry-run-editor"
    cat >"$_DRY_EDITOR" <<'SH'
#!/bin/sh
printf '%s\n' "Dry-run editor fixture" > "$1"
SH
    chmod 700 "$_DRY_EDITOR"
    _ADD_FLAGS=(--dry-run)
    if _comment_add_at_tty EDITOR="$_DRY_EDITOR" >"$FUNC_CONFIG_DIR/dry-run-preview" &&
        jq -e '.data.changes.comment == "Dry-run editor fixture"' \
            "$FUNC_CONFIG_DIR/dry-run-preview" >/dev/null; then
        run_bzr comment list "$BUG1"
        if assert_success && assert_stdout_not_contains "Dry-run editor fixture"; then
            test_pass
        fi
    else
        test_fail "editor text was not previewed"
    fi
    _ADD_FLAGS=()
    unset _DRY_EDITOR
else test_skip "no BUG1"; fi

# A quoted program path with a space plus a quoted argument (ADR 0150).
_ARGV_EDITOR="$FUNC_CONFIG_DIR/argv dir/argv editor"
_ARGV_RECORD="$FUNC_CONFIG_DIR/argv-record"
mkdir -p "$FUNC_CONFIG_DIR/argv dir"
cat >"$_ARGV_EDITOR" <<'SH'
#!/bin/sh
set -eu
printf '%s\n' "$#" "$1" "$2" > "$ARGV_RECORD"
printf '%s\n' "Editor argv fixture" > "$3"
SH
chmod 700 "$_ARGV_EDITOR"

test_begin "comment-add-editor-arguments" "comment add passes quoted EDITOR words, then the draft"
if [[ -n "$BUG1" ]]; then
    rm -f "$_ARGV_RECORD"
    if _comment_add_at_tty ARGV_RECORD="$_ARGV_RECORD" \
        EDITOR="'$_ARGV_EDITOR' --flag 'two words'"; then
        if [[ "$(cat "$_ARGV_RECORD" 2>/dev/null)" == $'3\n--flag\ntwo words' ]]; then
            run_bzr comment list "$BUG1"
            if assert_success && assert_stdout_contains "Editor argv fixture"; then test_pass; fi
        else
            test_fail "editor argv was not [--flag, two words, draft]"
        fi
    else
        test_fail "interactive comment add with a quoted EDITOR failed"
    fi
else test_skip "no BUG1"; fi

test_begin "comment-add-editor-malformed" "comment add rejects an unterminated EDITOR quote with exit 7"
if [[ -n "$BUG1" ]]; then
    rm -f "$_ARGV_RECORD"
    if _comment_add_at_tty ARGV_RECORD="$_ARGV_RECORD" \
        EDITOR="'$_ARGV_EDITOR --flag" 2>/dev/null; then
        _rc=0
    else
        _rc=$?
    fi
    if [[ "$_rc" -ne 7 ]]; then
        test_fail "expected exit 7 for an unterminated EDITOR quote, got $_rc"
    elif [[ -e "$_ARGV_RECORD" ]]; then
        test_fail "the editor ran despite a malformed EDITOR value"
    else
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "comment-add-editor-unquoted-spaced-path" "comment add fails an unquoted spaced EDITOR path with a quoting hint (exit 6)"
if [[ -n "$BUG1" ]]; then
    rm -f "$_ARGV_RECORD"
    _ARGV_STDERR="$FUNC_CONFIG_DIR/argv-stderr"
    if _comment_add_at_tty ARGV_RECORD="$_ARGV_RECORD" \
        EDITOR="$_ARGV_EDITOR" 2>"$_ARGV_STDERR"; then
        _rc=0
    else
        _rc=$?
    fi
    if [[ "$_rc" -ne 6 ]]; then
        test_fail "expected exit 6 for an unquoted spaced EDITOR path, got $_rc"
    elif [[ -e "$_ARGV_RECORD" ]]; then
        test_fail "the editor ran despite an unquoted spaced EDITOR path"
    elif ! grep -qF "quote a program path that contains spaces" "$_ARGV_STDERR" ||
        ! grep -qF "$_ARGV_EDITOR" "$_ARGV_STDERR"; then
        test_fail "exit-6 error did not name the EDITOR value and the quoting remedy"
    else
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "comment-list-help-matches-output" "comment list --help matches write_comments output"
run_bzr comment list --help
if assert_success &&
    assert_stdout_contains "number, author, creation time, tags," &&
    assert_stdout_contains "and body in chronological order"; then
    test_pass
fi

test_begin "comment-list" "comment list"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1"
    # Bug description counts as comment 0, plus our 2 = at least 3
    if assert_success && assert_json_array_min_length '.' 3; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "comment-list-since" "comment list --since"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1" --since 2020-01-01
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "comment-list-fields-projects-keys" "comment list --fields projects keys"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1" --fields id,creator
    if assert_success && assert_json '.[0] | keys | length' 2 &&
        assert_json_exists '.[0].id'; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "comment-list-fields-unknown-exits-7" "comment list --fields unknown exits 7"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1" --fields bogus_xyz
    if assert_exit_code 7; then test_pass; fi
else test_skip "no BUG1"; fi

# ─ Issue #699: comment list accepts multiple bug IDs ─

test_begin "comment-list-multi-id-fixture" "comment list multi-ID fixture"
_MULTI_BUG=$(make_bug --product FuncTestProd --component Backend --op-sys Linux \
    --platform PC --description d --summary "comment multi-id second bug")
if [[ -n "$_MULTI_BUG" ]]; then
    run_bzr comment add "$_MULTI_BUG" --body "second bug comment"
    if assert_success; then test_pass; fi
else
    test_fail "could not create the second bug; the multi-ID block cannot run"
fi

test_begin "comment-list-multi-id-json-flat-array" "comment list multi-ID JSON is one flat array"
if [[ -n "$BUG1" ]] && [[ -n "$_MULTI_BUG" ]]; then
    run_bzr comment list "$BUG1" "$_MULTI_BUG"
    if assert_success &&
        jq -e --argjson a "$BUG1" --argjson b "$_MULTI_BUG" \
            'map(.bug_id) | (index($a) != null) and (index($b) != null)' \
            "$BZR_STDOUT" >/dev/null &&
        jq -e 'all(.[]; .bug_id != null)' "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "multi-ID JSON did not carry both bug_ids"
    fi
else test_skip "no BUG1 or second bug"; fi

test_begin "comment-list-multi-id-table-headers" "comment list multi-ID table headers"
if [[ -n "$BUG1" ]] && [[ -n "$_MULTI_BUG" ]]; then
    run_bzr_raw --output table comment list "$BUG1" "$_MULTI_BUG"
    # Anchor to whole lines: assert_stdout_contains is an unanchored grep, and
    # $BUG1 is a low single-digit id while $_MULTI_BUG is two digits, so a bare
    # "Bug #1" would be satisfied by "Bug #13" -- the second bug's header
    # passing the first bug's assertion, which is the regression this catches.
    # assert_success and assert_stdout_contains each call test_fail themselves,
    # so the count gate gets its own branch: an `else` on the whole chain would
    # report a second FAIL for a failure already named.
    if assert_success &&
        assert_stdout_contains "^Bug #$BUG1\$" &&
        assert_stdout_contains "^Bug #$_MULTI_BUG\$"; then
        if [[ $(grep -c '^Bug #' "$BZR_STDOUT") -eq 2 ]]; then
            test_pass
        else
            test_fail "expected exactly two Bug # headers"
        fi
    fi
else test_skip "no BUG1 or second bug"; fi

test_begin "comment-list-single-id-has-no-bug-header" "comment list single ID keeps its shape"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --output table comment list "$BUG1"
    if assert_success && assert_stdout_contains "Comment #" &&
        assert_stdout_not_contains "Bug #"; then
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "comment-list-multi-id-permissive-skips-missing" "comment list --permissive skips a missing bug"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1" 99999999 --permissive
    # `all` over an empty array is vacuously true, so the length gate is what
    # proves the reachable bug's comments actually came back.
    if assert_success &&
        jq -e --argjson a "$BUG1" 'all(.[]; .bug_id == $a)' "$BZR_STDOUT" >/dev/null &&
        jq -e 'length > 0' "$BZR_STDOUT" >/dev/null &&
        assert_stderr_contains "99999999"; then
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "comment-list-multi-id-strict-aborts-on-missing" "comment list without --permissive aborts"
if [[ -n "$BUG1" ]]; then
    # Check $BZR_EXIT directly: assert_success calls test_fail on a non-zero
    # exit, which is the outcome this test wants.
    run_bzr comment list "$BUG1" 99999999
    if [[ $BZR_EXIT -ne 0 ]]; then test_pass; else test_fail "strict multi-ID did not abort"; fi
else test_skip "no BUG1"; fi

test_begin "comment-list-permissive-single-id-exits-7" "comment list --permissive with one ID exits 7"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1" --permissive
    if assert_exit_code 7; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "comment-list-multi-id-fields-keeps-bug-id" "comment list multi-ID --fields keeps bug_id"
if [[ -n "$BUG1" ]] && [[ -n "$_MULTI_BUG" ]]; then
    run_bzr comment list "$BUG1" "$_MULTI_BUG" --fields id
    if assert_success &&
        jq -e 'all(.[]; has("bug_id") and has("id"))' "$BZR_STDOUT" >/dev/null &&
        jq -e 'length > 0' "$BZR_STDOUT" >/dev/null &&
        assert_stderr_contains "keeping bug_id"; then
        test_pass
    else
        test_fail "--fields id dropped bug_id on a multi-ID call"
    fi
else test_skip "no BUG1 or second bug"; fi

test_begin "credentialless-comment-list-multi-id" "credentialless multi-ID comment list"
if [[ -n "$BUG1" ]] && [[ -n "$_MULTI_BUG" ]]; then
    run_bzr_raw --json --server public comment list "$BUG1" "$_MULTI_BUG"
    # Gate on both bugs being represented, not just on every record having a
    # bug_id: `all` over an empty array is vacuously true, and a silently
    # dropped second bug would leave every remaining record well-formed.
    if assert_success &&
        jq -e --argjson a "$BUG1" --argjson b "$_MULTI_BUG" \
            'map(.bug_id) | (index($a) != null) and (index($b) != null)' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "credentialless multi-ID did not return both bugs"
    fi
else test_skip "no BUG1 or second bug"; fi

unset _MULTI_BUG

test_begin "comment-tag-add" "comment tag --add"
if [[ -n "${COMMENT_ID:-}" ]] && [[ "$COMMENT_ID" != "null" ]]; then
    run_bzr comment tag "$COMMENT_ID" --add important
    if assert_success; then test_pass; fi
else
    test_skip "no comment ID"
fi

test_begin "comment-list-table-shows-tags" "comment list table shows tags before the body"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --output table comment list "$BUG1"
    if assert_success &&
        awk '
            $0 == "  Tags: important" {
                if ((getline blank) <= 0 || blank != "") next
                if ((getline body) <= 0 || body != "  First test comment") next
                found = 1
            }
            END { exit found ? 0 : 1 }
        ' "$BZR_STDOUT"; then
        test_pass
    else
        test_fail "tag line was not immediately before the indented tagged comment body"
    fi
else test_skip "no BUG1"; fi

test_begin "comment-list-rest-json-shows-tags" "comment list REST JSON shows tags"
if [[ -n "$BUG1" ]] && [[ -n "${COMMENT_ID:-}" ]] && [[ "$COMMENT_ID" != "null" ]]; then
    run_bzr --api rest comment list "$BUG1"
    if assert_success &&
        jq -e --argjson id "$COMMENT_ID" \
            'any(.[]; .id == $id and .tags == ["important"])' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "REST JSON did not return the tagged comment with its tag"
    fi
else test_skip "no BUG1 or comment ID"; fi

test_begin "comment-list-xmlrpc-json-shows-tags" "comment list XML-RPC JSON shows tags"
if [[ -n "$BUG1" ]] && [[ -n "${COMMENT_ID:-}" ]] && [[ "$COMMENT_ID" != "null" ]]; then
    run_bzr --api xmlrpc comment list "$BUG1"
    if assert_success &&
        jq -e --argjson id "$COMMENT_ID" \
            'any(.[]; .id == $id and .tags == ["important"])' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "XML-RPC JSON did not return the tagged comment with its tag"
    fi
else test_skip "no BUG1 or comment ID"; fi

test_begin "comment-list-json-projects-tags" "comment list JSON --fields tags"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1" --fields tags
    if assert_success &&
        jq -e 'all(.[]; keys == ["tags"]) and
            any(.[]; . == {"tags":["important"]})' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "JSON tag projection did not contain only tags and the tagged comment"
    fi
else test_skip "no BUG1"; fi

test_begin "comment-list-ndjson-shows-tags" "comment list full NDJSON shows tags"
if [[ -n "$BUG1" ]] && [[ -n "${COMMENT_ID:-}" ]] && [[ "$COMMENT_ID" != "null" ]]; then
    run_bzr_raw --api rest --output ndjson comment list "$BUG1"
    if assert_success &&
        jq -se --argjson id "$COMMENT_ID" \
            'any(.[]; .id == $id and .tags == ["important"])' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "full NDJSON did not return the tagged comment with its tag"
    fi
else test_skip "no BUG1 or comment ID"; fi

test_begin "comment-list-ndjson-projects-tags" "comment list NDJSON --fields tags"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --api rest --output ndjson comment list "$BUG1" --fields tags
    if assert_success &&
        jq -se 'all(.[]; keys == ["tags"]) and
            ([.[] | select(. == {"tags":["important"]})] | length == 1)' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "NDJSON tag projection did not contain exactly one tagged record"
    fi
else test_skip "no BUG1"; fi

test_begin "comment-list-multi-id-json-projects-tags" "comment list multi-ID JSON --fields tags"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    run_bzr comment list "$BUG1" "$BUG2" --fields tags
    if assert_success &&
        jq -e --argjson a "$BUG1" --argjson b "$BUG2" \
            'all(.[]; keys == ["bug_id", "tags"]) and
             (map(.bug_id) | (index($a) != null) and (index($b) != null))' \
            "$BZR_STDOUT" >/dev/null &&
        [[ $(awk '/keeping bug_id/ { count++ } END { print count + 0 }' \
            "$BZR_STDERR") -eq 1 ]]; then
        test_pass
    else
        test_fail "multi-ID JSON tag projection lost attribution or emitted the notice incorrectly"
    fi
else test_skip "no BUG1 or BUG2"; fi

test_begin "comment-list-multi-id-ndjson-projects-tags" "comment list multi-ID NDJSON --fields tags"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    run_bzr_raw --api rest --output ndjson comment list "$BUG1" "$BUG2" --fields tags
    if assert_success &&
        jq -se --argjson a "$BUG1" --argjson b "$BUG2" \
            'all(.[]; keys == ["bug_id", "tags"]) and
             (map(.bug_id) | (index($a) != null) and (index($b) != null))' \
            "$BZR_STDOUT" >/dev/null &&
        [[ $(awk '/keeping bug_id/ { count++ } END { print count + 0 }' \
            "$BZR_STDERR") -eq 1 ]]; then
        test_pass
    else
        test_fail "multi-ID NDJSON tag projection lost attribution or emitted the notice incorrectly"
    fi
else test_skip "no BUG1 or BUG2"; fi

test_begin "credentialless-comment-list-tags-are-arrays" "credentialless comment tags are arrays"
if [[ -n "$BUG1" ]]; then
    run_bzr --server public comment list "$BUG1"
    if assert_success &&
        jq -e 'length > 0 and all(.[]; has("tags") and (.tags | type == "array"))' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "credentialless comment list was empty or returned a non-array tags field"
    fi
else test_skip "no BUG1"; fi

test_begin "comment-tag-dry-run-writes-nothing" "comment tag --dry-run leaves the tags unchanged"
if [[ -n "$BUG1" ]] && [[ -n "${COMMENT_ID:-}" ]] && [[ "$COMMENT_ID" != "null" ]]; then
    run_bzr --dry-run comment tag "$COMMENT_ID" --add previewed --remove important
    if assert_success && assert_json '.ids[0]' "$COMMENT_ID" &&
        assert_json '.changes.add[0]' previewed; then
        run_bzr comment list "$BUG1"
        if assert_success &&
            jq -e --argjson id "$COMMENT_ID" 'any(.[]; .id == $id and .tags == ["important"])' \
                "$BZR_STDOUT" >/dev/null; then
            test_pass
        else
            test_fail "the preview changed the comment's tags"
        fi
    fi
else test_skip "no BUG1 or comment ID"; fi

test_begin "comment-tag-remove" "comment tag --remove"
if [[ -n "${COMMENT_ID:-}" ]] && [[ "$COMMENT_ID" != "null" ]]; then
    run_bzr comment tag "$COMMENT_ID" --remove important
    if assert_success; then test_pass; fi
else
    test_skip "no comment ID"
fi

test_begin "comment-list-json-shows-removed-tag" "comment list JSON shows removed tag as empty"
if [[ -n "$BUG1" ]] && [[ -n "${COMMENT_ID:-}" ]] && [[ "$COMMENT_ID" != "null" ]]; then
    run_bzr comment list "$BUG1"
    if assert_success &&
        jq -e --argjson id "$COMMENT_ID" 'any(.[]; .id == $id and .tags == [])' \
            "$BZR_STDOUT" >/dev/null; then
        test_pass
    else
        test_fail "removed tag did not round trip as an empty array"
    fi
else test_skip "no BUG1 or comment ID"; fi

test_begin "comment-search-tags" "comment search-tags"
run_bzr comment search-tags important
# May return empty if tag was fully removed, but should succeed
if assert_success; then test_pass; fi

test_begin "comment-search-tags-dot-exits-7" "comment search-tags . rejects locally"
run_bzr comment search-tags "."
if assert_exit_code 7 && assert_stderr_contains "cannot be used in a REST path"; then
    test_pass
fi

test_begin "credentialless-comment-search-tags-dot-exits-7" "anonymous dot tag"
run_bzr_raw --json --server public comment search-tags "."
if assert_exit_code 7 && assert_stderr_contains "cannot be used in a REST path"; then
    test_pass
fi

test_begin "comment-search-tags-double-dot-exits-7" "comment search-tags .. rejects locally"
run_bzr comment search-tags ".."
if assert_exit_code 7 && assert_stderr_contains "cannot be used in a REST path"; then
    test_pass
fi

test_begin "credentialless-comment-search-tags-double-dot-exits-7" "anonymous double-dot tag"
run_bzr_raw --json --server public comment search-tags ".."
if assert_exit_code 7 && assert_stderr_contains "cannot be used in a REST path"; then
    test_pass
fi

# ─ Issue #161: bug update --comment / --comment-file / --comment-private ─

test_begin "bug-update-comment-posts-atomically" "bug update --comment posts atomically"
if [[ -n "$BUG1" ]]; then
    # Capture pre-update comment count.
    run_bzr comment list "$BUG1"
    pre_count=$(jq '. | length' "$BZR_STDOUT")
    run_bzr bug update "$BUG1" --whiteboard "atomic-comment-test" \
        --comment "atomic comment from #161 test"
    if assert_success; then
        run_bzr comment list "$BUG1"
        post_count=$(jq '. | length' "$BZR_STDOUT")
        if [[ "$post_count" -eq $((pre_count + 1)) ]] &&
            jq -e '.[-1].text == "atomic comment from #161 test"' "$BZR_STDOUT" >/dev/null; then
            test_pass
        else
            test_fail "comment not appended atomically (pre=$pre_count post=$post_count)"
        fi
    fi
else test_skip "no BUG1"; fi

test_begin "bug-update-comment-comment-private" "bug update --comment --comment-private"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --comment "private atomic comment" --comment-private
    if assert_success; then
        run_bzr --api hybrid comment list "$BUG1"
        if jq -e '.[-1].is_private == true' "$BZR_STDOUT" >/dev/null &&
            jq -e '.[-1].text == "private atomic comment"' "$BZR_STDOUT" >/dev/null; then
            test_pass
        else
            test_fail "last comment not private or text mismatch"
        fi
    fi
else test_skip "no BUG1"; fi

# ─ Issue #672: bug update --comment-tag / --minor-update ─

test_begin "bug-update-comment-tag-and-minor-update" "bug update --comment-tag --minor-update"
if [[ -n "$BUG1" ]]; then
    # Bugzilla caps a comment tag at 24 characters. `unique_name` appends
    # "-$$-$RANDOM", which is up to 13 more, so the prefix must stay short:
    # "comment-tag" overflows the cap on any host with 7-digit PIDs.
    _CT_TAG=$(unique_name ctag)
    run_bzr bug update "$BUG1" --comment "tagged atomic comment" \
        --comment-tag "$_CT_TAG" --minor-update
    if assert_success; then
        run_bzr comment list "$BUG1"
        if jq -e --arg tag "$_CT_TAG" \
            'any(.[]; .text == "tagged atomic comment" and (.tags | index($tag)))' \
            "$BZR_STDOUT" >/dev/null; then
            test_pass
        else
            test_fail "posted comment missing --comment-tag value"
        fi
    fi
    unset _CT_TAG
else test_skip "no BUG1"; fi

test_begin "bug-update-minor-update-dry-run-request" "bug update --minor-update --dry-run request shape"
if [[ -n "$BUG1" ]]; then
    run_bzr --dry-run bug update "$BUG1" --minor-update
    if assert_success && assert_json '.changes.minor_update' "true"; then test_pass; fi
else test_skip "no BUG1"; fi

# minor_update is core upstream Bugzilla functionality with a version floor
# (verified against server source: present in 5.3.3+, absent in 5.0.6/5.2),
# not a vendor extension -- bzr has no runtime detection for it and instead
# warns below the floor rather than failing. Both sides of the floor get a
# real assertion: below, the warning fires; at/above, it does not.
test_begin "bug-update-minor-update-warns-below-floor" "bug update --minor-update warns below the version floor"
if [[ -n "$BUG1" ]]; then
    if [[ $(bz_version_num) -lt 530 ]]; then
        run_bzr bug update "$BUG1" --minor-update
        if assert_success && assert_stderr_contains "minor_update support"; then test_pass; fi
    else
        test_skip "only relevant below the minor_update floor (Bugzilla 5.3)"
    fi
else test_skip "no BUG1"; fi

test_begin "bug-update-minor-update-silent-at-floor" "bug update --minor-update has no warning at/above the version floor"
if [[ -n "$BUG1" ]]; then
    if require_version 530 "minor_update floor is Bugzilla 5.3"; then
        run_bzr bug update "$BUG1" --minor-update
        if assert_success && assert_stderr_not_contains "minor_update support"; then test_pass; fi
    fi
else test_skip "no BUG1"; fi

test_begin "bug-update-comment-tag-without-comment-rejected" "bug update --comment-tag without --comment (exit 7)"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --comment-tag "orphan-tag"
    if assert_exit_code 7 && assert_stderr_contains "--comment-tag"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "credentialless-bug-update-minor-update-rejected" "credentialless bug update --minor-update is still an auth failure"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --server public bug update "$BUG1" --minor-update
    if assert_failure; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-update-comment-file" "bug update --comment-file"
if [[ -n "$BUG1" ]]; then
    tmpfile=$(mktemp)
    printf 'comment from file\nsecond line\n' >"$tmpfile"
    run_bzr bug update "$BUG1" --comment-file "$tmpfile"
    if assert_success; then
        run_bzr comment list "$BUG1"
        if jq -e '.[-1].text | contains("comment from file")' "$BZR_STDOUT" >/dev/null; then
            test_pass
        else
            test_fail "file comment not posted"
        fi
    fi
    rm -f "$tmpfile"
else test_skip "no BUG1"; fi

# comment add --body-file (and stdin via `-`). Self-contained fixtures; stdin is
# fed by redirection, not a pipe, so run_bzr's exit capture stays in this shell.
_CB=$(make_bug --product FuncTestProd --component Backend --op-sys Linux --platform PC --description d --summary "comment bodyfile host")
_CBF=$(mktemp /tmp/bzr-func-cbody.XXXXXX)

test_begin "comment-add-body-file" "comment add --body-file"
printf 'body from a file' >"$_CBF"
run_bzr comment add "$_CB" --body-file "$_CBF"
if assert_success; then
    run_bzr comment list "$_CB"
    if assert_stdout_contains "body from a file"; then test_pass; fi
fi

test_begin "comment-add-body-file-stdin" "comment add --body-file - (stdin)"
printf 'body via stdin dash' >"$_CBF"
run_bzr comment add "$_CB" --body-file - <"$_CBF"
if assert_success; then
    run_bzr comment list "$_CB"
    if assert_stdout_contains "body via stdin dash"; then test_pass; fi
fi

test_begin "comment-add-dry-run-posts-nothing" "comment add --dry-run previews file and stdin bodies"
printf 'previewed body' >"$_CBF"
run_bzr --dry-run comment add "$_CB" --body-file "$_CBF"
if assert_success && assert_json '.changes.comment' "previewed body"; then
    run_bzr --dry-run comment add "$_CB" --body-file - <"$_CBF"
    if assert_success && assert_json '.changes.comment' "previewed body" &&
        assert_json '.changes.bug_id' "$_CB"; then
        run_bzr comment list "$_CB"
        if assert_success && assert_stdout_contains "body via stdin dash" &&
            assert_stdout_not_contains "previewed body"; then test_pass; fi
    fi
fi

rm -f "$_CBF"
unset _CB _CBF

# Exercise the integer privacy response seen on production Bugzilla servers
# through the public REST command path. The proxy mode is opt-in so the default
# functional consumers continue to see the container's native response.
_AC_COMMENT_BUG=$(make_bug --product FuncTestProd --component Backend \
    --op-sys Linux --platform PC --description d \
    --summary "attachment-comment proxy comment host")
run_bzr comment add "$_AC_COMMENT_BUG" --body "proxy private comment" --private

test_begin "production-shaped-comment-privacy" "production-shaped integer comment privacy"
export BZR_FUNC_REDHAT_MODE=attachment-comment
if redhat_shape_start "$BZ_PORT"; then
    unset BZR_FUNC_REDHAT_MODE
    export BZR_FUNC_INLINE_KEY="$API_KEY"
    run_bzr --api rest \
        --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
        --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
        comment list "$_AC_COMMENT_BUG"
    _AC_COMMENT_OK=1
    if ! assert_success ||
        ! jq -e 'any(.[]; .text == "proxy private comment" and .is_private == true)' \
            "$BZR_STDOUT" >/dev/null ||
        ! grep -Fq "attachment-comment shaped route=comment-privacy count=" \
            "$REDHAT_SHAPE_LOG"; then
        _AC_COMMENT_OK=0
    fi
    redhat_shape_stop || _AC_COMMENT_OK=0
    unset BZR_FUNC_INLINE_KEY
    if [[ $_AC_COMMENT_OK -eq 1 ]]; then
        test_pass
    else
        test_fail "production-shaped comment proof failed; proxy log: $REDHAT_SHAPE_LOG"
    fi
else
    unset BZR_FUNC_REDHAT_MODE
    test_fail "attachment-comment response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"
fi
unset _AC_COMMENT_BUG _AC_COMMENT_OK
echo ""

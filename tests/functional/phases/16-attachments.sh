# 16-attachments
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants and shared fixture inputs).
# shellcheck shell=bash

ATTACH_ID=''

# ══════════════════════════════════════════════════════════════════════
# Phase 15: Attachments
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 15: Attachments ───────────────────────────────────"

test_begin "create-temp-file" "create temp file"
echo "bzr functional test content $(date +%s)" >"$FUNC_ATTACH_FILE"
test_pass

test_begin "attachment-upload" "attachment upload"
if [[ -n "$BUG1" ]]; then
    run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" --summary "Test file"
    if assert_success && assert_json_exists '.id'; then
        ATTACH_ID=$(jq -r '.id' "$BZR_STDOUT" 2>/dev/null || jq -r '.ids[0]' "$BZR_STDOUT" 2>/dev/null || echo "")
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "attachment-list" "attachment list"
if [[ -n "$BUG1" ]]; then
    run_bzr attachment list "$BUG1"
    if assert_success && assert_json_array_min_length '.' 1; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "attachment-list-fields-projects-keys" "attachment list --fields projects keys"
if [[ -n "$BUG1" ]]; then
    run_bzr attachment list "$BUG1" --fields file_name,size
    if assert_success && assert_json '.[0] | keys | length' 2 &&
        assert_json_exists '.[0].file_name'; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "attachment-list-fields-unknown-exits-7" "attachment list --fields unknown exits 7"
if [[ -n "$BUG1" ]]; then
    run_bzr attachment list "$BUG1" --fields bogus_xyz
    if assert_exit_code 7; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "attachment-download" "attachment download"
if [[ -n "${ATTACH_ID:-}" ]] && [[ "$ATTACH_ID" != "null" ]]; then
    rm -f "$FUNC_DOWNLOAD_FILE"
    run_bzr attachment download "$ATTACH_ID" --out "$FUNC_DOWNLOAD_FILE"
    if assert_success && assert_file_contains "$FUNC_DOWNLOAD_FILE" "bzr functional test content"; then
        test_pass
    fi
else
    test_skip "no attachment ID"
fi

test_begin "attachment-download-out-streams-raw-bytes" "attachment download --out - streams raw bytes"
if [[ -n "${ATTACH_ID:-}" ]] && [[ "$ATTACH_ID" != "null" ]]; then
    run_bzr_raw attachment download "$ATTACH_ID" --out -
    if assert_success && assert_stdout_equals_file "$FUNC_ATTACH_FILE"; then test_pass; fi
else
    test_skip "no attachment ID"
fi

test_begin "attachment-update" "attachment update"
if [[ -n "${ATTACH_ID:-}" ]] && [[ "$ATTACH_ID" != "null" ]]; then
    run_bzr attachment update "$ATTACH_ID" --summary "Updated summary" --obsolete
    if assert_success; then test_pass; fi
else
    test_skip "no attachment ID"
fi

test_begin "attachment-upload-explicit-mime" "attachment upload (explicit MIME)"
if [[ -n "$BUG1" ]]; then
    run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" --content-type text/plain
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "attachment-upload-comment-posts-comment-in-same-call" "attachment upload --comment posts comment in same call"
if [[ -n "$BUG1" ]]; then
    run_bzr comment list "$BUG1"
    if assert_success; then
        PRECOMMENT_COUNT=$(jq '. | length' "$BZR_STDOUT" 2>/dev/null || echo "")
        run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" \
            --summary "with comment" \
            --comment "see #165 -- bzl-parity"
        if assert_success; then
            run_bzr comment list "$BUG1"
            if assert_success; then
                POSTCOMMENT_COUNT=$(jq '. | length' "$BZR_STDOUT" 2>/dev/null || echo "")
                if [[ -n "$PRECOMMENT_COUNT" ]] &&
                    [[ -n "$POSTCOMMENT_COUNT" ]] &&
                    [[ "$POSTCOMMENT_COUNT" -eq $((PRECOMMENT_COUNT + 1)) ]]; then
                    test_pass
                else
                    test_fail "comment count did not grow by 1 (pre=$PRECOMMENT_COUNT post=$POSTCOMMENT_COUNT)"
                fi
            fi
        fi
    fi
else test_skip "no BUG1"; fi

test_begin "attachment-upload-patch-marks-attachment-as-a-patch" "attachment upload --patch marks attachment as a patch"
if [[ -n "$BUG1" ]]; then
    run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" \
        --summary "patch test" --patch
    if assert_success; then
        run_bzr attachment list "$BUG1"
        if assert_success &&
            assert_json '[.[] | select(.summary == "patch test")][-1].is_patch' "true"; then
            test_pass
        fi
    fi
else test_skip "no BUG1"; fi

test_begin "attachment-upload-comment-private-flips-comment-privacy" "attachment upload --comment-private flips comment privacy"
if [[ -n "$BUG1" ]]; then
    run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" \
        --summary "private comment test" \
        --comment "sensitive context for #170" \
        --comment-private
    if assert_success && assert_json_exists '.id'; then
        ATTACH_PRIV_ID=$(jq -r '.id' "$BZR_STDOUT" 2>/dev/null || echo "")
        run_bzr comment list "$BUG1"
        if assert_success; then
            # The new comment is the one whose attachment_id matches
            # the just-uploaded attachment. Assert it's marked private.
            MATCHED=$(jq --arg a "$ATTACH_PRIV_ID" \
                '[.[] | select(.attachment_id == ($a | tonumber))] | last' \
                "$BZR_STDOUT" 2>/dev/null || echo "")
            IS_PRIVATE=$(echo "$MATCHED" | jq -r '.is_private' 2>/dev/null || echo "")
            if [[ "$IS_PRIVATE" == "true" ]]; then
                test_pass
            else
                test_fail "comment matching attachment #${ATTACH_PRIV_ID} not marked private (is_private=${IS_PRIVATE})"
            fi
        fi
    fi
else test_skip "no BUG1"; fi

test_begin "attachment-upload-comment-file" "attachment upload --comment-file"
if [[ -n "$BUG1" ]]; then
    _ACF=$(mktemp /tmp/bzr-func-attachment-comment.XXXXXX)
    printf 'attachment comment from file' >"$_ACF"
    run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" \
        --summary "comment file upload" --comment-file "$_ACF"
    if assert_success; then
        run_bzr comment list "$BUG1"
        if assert_stdout_contains "attachment comment from file"; then test_pass; fi
    fi
    rm -f "$_ACF"
else test_skip "no BUG1"; fi

test_begin "attachment-upload-comment-file-stdin" "attachment upload --comment-file -"
if [[ -n "$BUG1" ]]; then
    _ACF=$(mktemp /tmp/bzr-func-attachment-comment.XXXXXX)
    printf 'attachment comment from stdin' >"$_ACF"
    run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" \
        --summary "comment stdin upload" --comment-file - <"$_ACF"
    if assert_success; then
        run_bzr comment list "$BUG1"
        if assert_stdout_contains "attachment comment from stdin"; then test_pass; fi
    fi
    rm -f "$_ACF"
else test_skip "no BUG1"; fi

test_begin "attachment-upload-empty-comment-file-rejected" "attachment upload empty --comment-file rejected"
if [[ -n "$BUG1" ]]; then
    _ACF=$(mktemp /tmp/bzr-func-attachment-comment.XXXXXX)
    printf '   ' >"$_ACF"
    run_bzr attachment upload "$BUG1" "$FUNC_ATTACH_FILE" \
        --summary "empty comment upload" --comment-file "$_ACF"
    if assert_exit_code 7 && assert_stderr_contains "empty comment, aborting"; then test_pass; fi
    rm -f "$_ACF"
else test_skip "no BUG1"; fi
unset _ACF

test_begin "attachment-download-bug-bulk-into-per-bug-subdir" "attachment download --bug bulk into per-bug subdir"
if [[ -n "$BUG1" ]]; then
    BULK_DIR="$(mktemp -d /tmp/bzr-func-bulk.XXXXXX)"
    run_bzr attachment download --bug "$BUG1" --out-dir "$BULK_DIR"
    if assert_success; then
        # Per-bug subdir must exist
        if [[ -d "$BULK_DIR/$BUG1" ]]; then
            # Bug had at least 5 attachments uploaded earlier in Phase 15;
            # require ≥2 to be safe against per-deployment fixture drift.
            NUM_FILES=$(find "$BULK_DIR/$BUG1" -type f | wc -l | tr -d ' ')
            if [[ "$NUM_FILES" -ge 2 ]]; then
                test_pass
            else
                test_fail "expected ≥2 files in $BULK_DIR/$BUG1, found $NUM_FILES"
            fi
        else
            test_fail "expected per-bug subdir $BULK_DIR/$BUG1 not created"
        fi
    fi
    rm -rf "$BULK_DIR"
else test_skip "no BUG1"; fi

# Render an expected failure in a subshell so the live report checks cannot alter
# the actual phase counters or the preserved CLI captures.
_assert_attachment_batch_preview() {
    local expected="$1" report="$FUNC_CONFIG_DIR/attachment-batch-preview"
    if ! assert_exit_code 11; then return; fi
    (
        test_fail "expected batch failure preview"
    ) >"$report"
    if jq -e '[.bug_results[], .attachment_results[]] | map(.status) | sort == ["error", "ok"]' \
        "$BZR_STDOUT" >/dev/null 2>&1 &&
        grep -Fq "$expected" "$report" && [[ $(wc -c <"$report") -lt 700 ]]; then
        test_pass
    else
        test_fail "expected a partial attachment batch and failed-target preview"
    fi
}

test_begin "attachment-download-positional-failure-preview" "attachment positional failure preview"
if [[ -n "${ATTACH_ID:-}" && "$ATTACH_ID" != null ]]; then
    _PREVIEW_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/batch-preview.XXXXXX")
    run_bzr attachment download "$ATTACH_ID" 999999 --out-dir "$_PREVIEW_DIR"
    _assert_attachment_batch_preview "attachment 999999: not found"
    rm -r "$_PREVIEW_DIR"
else test_skip "no attachment ID"; fi

test_begin "attachment-download-bug-failure-preview" "attachment batch bug failure preview"
if [[ -n "$BUG1" ]]; then
    _PREVIEW_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/batch-preview.XXXXXX")
    run_bzr attachment download --bug "$BUG1" --bug 999999 --out-dir "$_PREVIEW_DIR"
    _assert_attachment_batch_preview "bug 999999: not found"
    rm -r "$_PREVIEW_DIR"
else test_skip "no BUG1"; fi

test_begin "attachment-download-public-failure-preview" "credentialless batch failure preview"
if [[ -n "${ATTACH_ID:-}" && "$ATTACH_ID" != null ]]; then
    _PREVIEW_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/batch-preview.XXXXXX")
    run_bzr --server public attachment download "$ATTACH_ID" 999999 --out-dir "$_PREVIEW_DIR"
    _assert_attachment_batch_preview "attachment 999999: not found"
    rm -r "$_PREVIEW_DIR"
else test_skip "no attachment ID"; fi

test_begin "attachment-download-public-bug-continuation" "anonymous bug batch continues"
if [[ -n "$BUG1" ]]; then
    _PREVIEW_DIR=$(mktemp -d "$FUNC_CONFIG_DIR/public-bugs.XXXXXX")
    run_bzr --server public attachment download --bug 999999 --bug "$BUG1" \
        --out-dir "$_PREVIEW_DIR"
    if assert_exit_code 11 && assert_json '.bug_results[0].status' error &&
        assert_json '.bug_results[1].status' ok; then
        if [[ ! -e "$_PREVIEW_DIR/999999" && -d "$_PREVIEW_DIR/$BUG1" ]]; then
            test_pass
        else
            test_fail "expected files only for the public bug"
        fi
    fi
else test_skip "no BUG1"; fi
unset _PREVIEW_DIR
unset -f _assert_attachment_batch_preview

test_begin "attachment-download-mixes-bug-and-positional-ids" "attachment download mixes --bug and positional IDs"
if [[ -n "$BUG1" ]] && [[ -n "${ATTACH_ID:-}" ]] && [[ "$ATTACH_ID" != "null" ]]; then
    MIX_DIR="$(mktemp -d /tmp/bzr-func-mix.XXXXXX)"
    # Use BUG1 (multi-attachment) AND a specific ATTACH_ID (which also
    # belongs to BUG1, so positional + --bug both land in the same
    # per-bug subdir). The test verifies the dispatch handles both
    # input shapes; the disk layout is the same as the per-bug case.
    run_bzr attachment download --bug "$BUG1" "$ATTACH_ID" --out-dir "$MIX_DIR"
    if assert_success; then
        if [[ -d "$MIX_DIR/$BUG1" ]]; then
            # The positional ATTACH_ID's file must exist with the att-id
            # prefix even though it would have been included by --bug too.
            # The per-bug walk runs first, then positional — silent
            # overwrite means the second write wins, but the file must
            # exist either way.
            POS_FILE_COUNT=$(find "$MIX_DIR/$BUG1" -name "${ATTACH_ID}.*" -type f | wc -l | tr -d ' ')
            if [[ "$POS_FILE_COUNT" -ge 1 ]]; then
                test_pass
            else
                test_fail "expected file ${ATTACH_ID}.* in $MIX_DIR/$BUG1, found $POS_FILE_COUNT"
            fi
        else
            test_fail "expected per-bug subdir $MIX_DIR/$BUG1 not created"
        fi
    fi
    rm -rf "$MIX_DIR"
else test_skip "no BUG1 or no ATTACH_ID"; fi

test_begin "attachment-upload-fans-out-to-several-bugs" "attachment upload fans out to several bugs"
if [[ -n "$BUG1" ]]; then
    _FANOUT_BUG=$(make_bug --product FuncTestProd --component Backend --op-sys Linux \
        --platform PC --description d --summary "fanout upload target")
    _FANOUT_FILE=$(mktemp /tmp/bzr-func-fanout.XXXXXX)
    printf 'fanout upload bytes' >"$_FANOUT_FILE"
    run_bzr attachment upload "$BUG1" "$_FANOUT_BUG" "$_FANOUT_FILE" --summary "fanout"
    if assert_success; then
        _FANOUT_OK=1
        for _FANOUT_TARGET in "$BUG1" "$_FANOUT_BUG"; do
            run_bzr attachment list "$_FANOUT_TARGET"
            # assert_success reports its own failure, so it gets its own arm —
            # folding it into the jq condition would count one test failed
            # twice and attribute a listing error to a missing attachment.
            if ! assert_success; then
                _FANOUT_OK=0
                break
            fi
            if ! jq -e '[.[] | select(.summary == "fanout")] | length == 1' \
                "$BZR_STDOUT" >/dev/null; then
                test_fail "bug $_FANOUT_TARGET did not receive the fanout attachment"
                _FANOUT_OK=0
                break
            fi
        done
        if [[ $_FANOUT_OK -eq 1 ]]; then test_pass; fi
    fi
else test_skip "no BUG1"; fi

test_begin "attachment-upload-rejects-a-repeated-bug-id" "attachment upload rejects a repeated bug ID"
if [[ -n "$BUG1" ]] && [[ -n "${_FANOUT_FILE:-}" ]]; then
    run_bzr attachment upload "$BUG1" "$BUG1" "$_FANOUT_FILE"
    if assert_exit_code 7; then test_pass; fi
else test_skip "no BUG1 or no fanout file"; fi

test_begin "attachment-upload-fanout-reports-partial-failure" "attachment upload fan-out reports a partial failure"
if [[ -n "$BUG1" ]] && [[ -n "${_FANOUT_FILE:-}" ]]; then
    run_bzr attachment upload "$BUG1" 999999 "$_FANOUT_FILE" --summary "fanout partial"
    # Nested rather than `assert_exit_code 11 && jq ... || test_fail`: a failing
    # assert_ helper reports the failure itself, so an `else` on the combined
    # condition would count the same test failed twice and print a second,
    # wrong reason.
    if assert_exit_code 11; then
        # Pair each bug with its outcome, not just the array lengths: lengths
        # alone are symmetric, so a regression that swapped the two bugs would
        # still satisfy them, and the pairing is what the published schema
        # exists to carry.
        if jq -e '(.uploaded | length == 1) and (.failed | length == 1)
            and (.uploaded[0].bug_id != 999999) and (.failed[0].bug_id == 999999)
            and (.failed[0].error_type == "api") and (.failed[0].exit_code == 4)' \
            "$BZR_STDOUT" >/dev/null; then
            test_pass
        else
            test_fail "expected one uploaded and one failed entry, got: $(cat "$BZR_STDOUT")"
        fi
    fi
else test_skip "no BUG1 or no fanout file"; fi
# The fanout file is only created on the non-skip path, and phases run under
# set -u, so an unguarded expansion here would abort the whole suite instead
# of skipping.
if [[ -n "${_FANOUT_FILE:-}" ]]; then rm -f "$_FANOUT_FILE"; fi
unset _FANOUT_BUG _FANOUT_FILE _FANOUT_OK _FANOUT_TARGET

test_begin "attachment-download-ignore-obsolete-skips-obsolete" "attachment download --ignore-obsolete skips obsolete"
_OBS_BUG=$(make_bug --product FuncTestProd --component Backend --op-sys Linux \
    --platform PC --description d --summary "ignore-obsolete download host")
_OBS_FILE1=$(mktemp /tmp/bzr-func-obsolete-1.XXXXXX)
_OBS_FILE2=$(mktemp /tmp/bzr-func-obsolete-2.XXXXXX)
printf 'obsolete attachment bytes' >"$_OBS_FILE1"
printf 'live attachment bytes' >"$_OBS_FILE2"
run_bzr attachment upload "$_OBS_BUG" "$_OBS_FILE1" --summary "obsolete one"
if assert_success && assert_json_exists '.id'; then
    _OBS_ID1=$(jq -r '.id' "$BZR_STDOUT" 2>/dev/null)
    run_bzr attachment upload "$_OBS_BUG" "$_OBS_FILE2" --summary "obsolete two"
    if assert_success; then
        run_bzr attachment update "$_OBS_ID1" --obsolete
        if assert_success; then
            _OBS_DIR="$(mktemp -d /tmp/bzr-func-obsolete.XXXXXX)"
            run_bzr attachment download --bug "$_OBS_BUG" --ignore-obsolete --out-dir "$_OBS_DIR"
            if assert_success; then
                NUM_FILES=$(find "$_OBS_DIR/$_OBS_BUG" -type f | wc -l | tr -d ' ')
                OBSOLETE_FILE_COUNT=$(find "$_OBS_DIR/$_OBS_BUG" -name "${_OBS_ID1}.*" -type f |
                    wc -l | tr -d ' ')
                if [[ "$NUM_FILES" -eq 1 ]] && [[ "$OBSOLETE_FILE_COUNT" -eq 0 ]]; then
                    test_pass
                else
                    test_fail "expected exactly 1 non-obsolete file in $_OBS_DIR/$_OBS_BUG, found $NUM_FILES (obsolete matches: $OBSOLETE_FILE_COUNT)"
                fi
            fi
        fi
    fi
fi
rm -f "$_OBS_FILE1" "$_OBS_FILE2"

test_begin "attachment-download-ignore-obsolete-requires-bug" "attachment download --ignore-obsolete without --bug exits 7"
if [[ -n "${ATTACH_ID:-}" ]] && [[ "$ATTACH_ID" != "null" ]]; then
    _REQ_DIR="$(mktemp -d /tmp/bzr-func-obsolete-req.XXXXXX)"
    run_bzr attachment download "$ATTACH_ID" --ignore-obsolete --out-dir "$_REQ_DIR"
    if assert_exit_code 7; then test_pass; fi
    rm -rf "$_REQ_DIR"
else test_skip "no attachment ID"; fi

test_begin "attachment-download-ignore-obsolete-anonymous" "attachment download --ignore-obsolete without credentials"
if [[ -n "${_OBS_BUG:-}" ]]; then
    run_bzr config set-server obsolete-anon --url "$BZ_URL" --api rest
    if assert_success; then
        _OBS_ANON_DIR="$(mktemp -d /tmp/bzr-func-obsolete-anon.XXXXXX)"
        run_bzr --server obsolete-anon attachment download --bug "$_OBS_BUG" \
            --ignore-obsolete --out-dir "$_OBS_ANON_DIR"
        if assert_success; then
            NUM_FILES=$(find "$_OBS_ANON_DIR/$_OBS_BUG" -type f | wc -l | tr -d ' ')
            if [[ "$NUM_FILES" -eq 1 ]]; then
                test_pass
            else
                test_fail "expected exactly 1 file in $_OBS_ANON_DIR/$_OBS_BUG, found $NUM_FILES"
            fi
        fi
        rm -rf "$_OBS_ANON_DIR"
    fi
    run_bzr config remove-server obsolete-anon
else test_skip "no obsolete-download bug"; fi
# Assigned only once the upload/obsolete-marking chain succeeds. Unguarded,
# a failure in that chain would abort every later phase under set -u rather
# than reporting the one failed test.
if [[ -n "${_OBS_DIR:-}" ]]; then rm -rf "$_OBS_DIR"; fi
unset _OBS_BUG _OBS_FILE1 _OBS_FILE2 _OBS_ID1 _OBS_DIR _REQ_DIR _OBS_ANON_DIR
unset NUM_FILES OBSOLETE_FILE_COUNT

# attachment view (metadata only) and attachment update --file-name. Self-
# contained: creates its own bug and attachment.
_AB=$(make_bug --product FuncTestProd --component Backend --op-sys Linux --platform PC --description d --summary "att view host")
_AF=$(mktemp /tmp/bzr-func-att.XXXXXX)
printf 'attachment bytes' >"$_AF"

test_begin "attachment-view-metadata" "attachment view metadata"
run_bzr attachment upload "$_AB" "$_AF" --summary "viewme"
if assert_success; then
    _AID=$(jq -r '.id // .attachment_id // (.ids[0] // empty)' "$BZR_STDOUT" 2>/dev/null)
    run_bzr attachment view "$_AID"
    if assert_success && assert_json '.summary' "viewme"; then test_pass; fi
fi

# ── Field selection (issue #1466) ────────────────────────────────────
test_begin "attachment-view-fields" "attachment view field selection on both transports"
run_bzr --api rest attachment view "$_AID" --fields size,summary
if assert_success && assert_json '. == {"summary": "viewme", "size": 16}' "true"; then
    run_bzr --api xmlrpc attachment view "$_AID" --fields summary,data
    if assert_success && assert_json '. == {"summary": "viewme"}' "true"; then
        run_bzr_raw --output ndjson attachment view "$_AID" --exclude-fields flags,creator
        if assert_success && assert_ndjson_line_count 1 && assert_json '.summary' "viewme" &&
            assert_json 'has("flags") or has("creator")' "false"; then test_pass; fi
    fi
fi

test_begin "attachment-view-fields-rejected" "attachment view rejects unknown and empty field selections"
run_bzr_raw --json attachment view "$_AID" --fields bogus
if assert_exit_code 7 && assert_stderr_json '.error.field' "--fields" && assert_stdout_empty; then
    run_bzr_raw --json attachment view "$_AID" --fields id --exclude-fields id
    if assert_exit_code 7 && assert_stdout_empty; then test_pass; fi
fi

test_begin "attachment-view-fields-table-warning" "attachment view table output ignores --fields with a warning"
run_bzr_raw --output table attachment view "$_AID" --fields id
if assert_success && assert_stdout_contains "viewme" &&
    assert_stderr_contains "--fields"; then test_pass; fi

test_begin "credentialless-attachment-view-fields" "credentialless attachment view field selection"
run_bzr_raw --json --server public attachment view "$_AID" --fields summary
if assert_success && assert_json '. == {"summary": "viewme"}' "true"; then test_pass; fi

# Save the attachments and comments of $_AB and the attachments of a second
# bug in file $1, so a preview can be shown to change none of them.
_attachment_state() {
    run_bzr attachment list "$_AB" "$BUG1"
    assert_success || return 1
    cat "$BZR_STDOUT" >"$1"
    run_bzr comment list "$_AB"
    assert_success || return 1
    cat "$BZR_STDOUT" >>"$1"
}

test_begin "attachment-dry-run-writes-nothing" "attachment previews leave the server unchanged"
if [[ -n "$BUG1" ]] && [[ -n "${_AID:-}" ]]; then
    _BEFORE="$FUNC_CONFIG_DIR/attachments-before"
    if _attachment_state "$_BEFORE"; then
        run_bzr --dry-run attachment upload "$_AB" "$BUG1" "$_AF" --summary "previewed" --private \
            --patch --comment "previewed comment" --comment-private --flag "bzr-attachment-review?"
        if assert_success && assert_json '.changes.bug_ids | join(",")' "$_AB,$BUG1" &&
            assert_json '.changes.size' 16 && assert_json '.changes.content_type' text/plain &&
            assert_stdout_not_contains "attachment bytes"; then
            run_bzr --dry-run attachment update "$_AID" --summary "previewed" --obsolete
            if assert_success && assert_json '.ids[0]' "$_AID" &&
                assert_json '.changes.is_obsolete' true; then
                if _attachment_state "$_BEFORE.new"; then
                    if cmp -s "$_BEFORE" "$_BEFORE.new"; then
                        test_pass
                    else
                        test_fail "a preview changed the attachments or comments"
                    fi
                fi
            fi
        fi
    fi
    rm -f "$_BEFORE" "$_BEFORE.new"
    unset _BEFORE
else test_skip "no BUG1 or no attachment id"; fi
unset -f _attachment_state

test_begin "attachment-update-file-name-round-trips" "attachment update --file-name round-trips"
if [[ -n "${_AID:-}" ]]; then
    run_bzr attachment update "$_AID" --file-name "renamed-att.bin"
    if assert_success; then
        run_bzr attachment view "$_AID"
        if assert_json '.file_name' "renamed-att.bin"; then test_pass; fi
    fi
else test_skip "no attachment id"; fi

test_begin "attachment-update-content-type-and-flag" "attachment update --content-type and --flag"
if [[ -n "${_AID:-}" ]]; then
    run_bzr attachment update "$_AID" --content-type text/plain --flag 'bzr-attachment-review?'
    if assert_success; then
        run_bzr attachment view "$_AID"
        if assert_json '.content_type' "text/plain" &&
            assert_json_contains '[.flags[].name] | join(",")' "bzr-attachment-review"; then test_pass; fi
    fi
else test_skip "no attachment id"; fi

# A separate attachment, because later checks read the state of $_AID.
_JID=""
test_begin "attachment-update-from-json-file" "attachment update --from-json reads a file"
if [[ -n "$_AB" ]]; then
    run_bzr attachment upload "$_AB" "$_AF" --summary "json target"
    if assert_success && assert_json_exists '.id'; then
        _JID=$(jq -r '.id' "$BZR_STDOUT")
        _AJSON="$FUNC_CONFIG_DIR/attachment-update.json"
        write_json_fixture "$_AJSON" "{\"id\":$_JID,\"summary\":\"json summary\",
            \"file_name\":\"json.txt\",\"content_type\":\"text/csv\",\"is_private\":true,
            \"is_obsolete\":true,\"flags\":[\"bzr-attachment-review+\"]}"
        run_bzr attachment update --from-json "$_AJSON"
        if assert_success && assert_json '.id' "$_JID"; then
            run_bzr attachment view "$_JID"
            if assert_json '.summary' "json summary" && assert_json '.file_name' "json.txt" &&
                assert_json '.content_type' "text/csv" && assert_json '.is_private' true &&
                assert_json '.is_obsolete' true && assert_json '.flags | length' 1 &&
                assert_json '.flags[0] | .name + .status' "bzr-attachment-review+"; then
                test_pass
            fi
        fi
        rm -f "$_AJSON"
        unset _AJSON
    fi
else test_skip "no attachment host bug"; fi

test_begin "attachment-update-from-json-stdin" "attachment JSON on stdin: false is sent, omitted is kept"
if [[ -n "$_JID" ]]; then
    run_bzr attachment update "$_JID" --from-json - --summary "cli summary" \
        <<<'{"summary":"json loses","is_obsolete":false}'
    if assert_success; then
        run_bzr attachment view "$_JID"
        if assert_json '.summary' "cli summary" && assert_json '.is_obsolete' false &&
            assert_json '.is_private' true && assert_json '.file_name' "json.txt"; then
            run_bzr attachment update "$_JID" --from-json - <<<'{"is_private":false}'
            if assert_success; then
                run_bzr attachment view "$_JID"
                if assert_json '.is_private' false && assert_json '.summary' "cli summary"; then
                    test_pass
                fi
            fi
        fi
    fi
else test_skip "no attachment id"; fi
unset _JID

_assert_transport_timestamp_parity() {
    local resource="$1"
    local filter="$2"
    shift 2
    local rest="$FUNC_CONFIG_DIR/xmlrpc-parity-${resource}-rest.json"
    local xmlrpc="$FUNC_CONFIG_DIR/xmlrpc-parity-${resource}-xmlrpc.json"

    run_bzr --api rest "$@"
    if ! assert_success; then return; fi
    if ! jq -cS "$filter" "$BZR_STDOUT" >"$rest"; then
        test_fail "could not capture REST $resource timestamps"
        return
    fi

    run_bzr --api xmlrpc "$@"
    if ! assert_success; then return; fi
    if ! jq -cS "$filter" "$BZR_STDOUT" >"$xmlrpc"; then
        test_fail "could not capture XML-RPC $resource timestamps"
        return
    fi

    if cmp -s "$rest" "$xmlrpc"; then
        test_pass
    else
        test_fail "REST and XML-RPC $resource timestamps differ"
    fi
}

test_begin "bug-view-timestamps-match-rest-and-xmlrpc-on-bz50" "bug view timestamps match across bz50 transports"
if [[ "$BZ_VERSION" == "bz50" ]] && [[ -n "${_AB:-}" ]]; then
    _assert_transport_timestamp_parity bug \
        '{creation_time, last_change_time}' bug view "$_AB"
else test_skip "XML-RPC transport parity applies to bz50"; fi

test_begin "comment-list-timestamps-match-rest-and-xmlrpc-on-bz50" "comment list timestamps match across bz50 transports"
if [[ "$BZ_VERSION" == "bz50" ]] && [[ -n "${_AB:-}" ]]; then
    _assert_transport_timestamp_parity comment \
        '[.[] | {id, creation_time}] | sort_by(.id)' comment list "$_AB"
else test_skip "XML-RPC transport parity applies to bz50"; fi

test_begin "attachment-list-timestamps-match-rest-and-xmlrpc-on-bz50" "attachment list timestamps match across bz50 transports"
if [[ "$BZ_VERSION" == "bz50" ]] && [[ -n "${_AB:-}" ]]; then
    _assert_transport_timestamp_parity attachment \
        '[.[] | {id, creation_time, last_change_time}] | sort_by(.id)' \
        attachment list "$_AB"
else test_skip "XML-RPC transport parity applies to bz50"; fi

test_begin "attachment-list-and-view-flags-match-on-bz50" "XML-RPC attachment list and view flags match on bz50"
if [[ "$BZ_VERSION" == "bz50" ]] && [[ -n "${_AB:-}" ]] && [[ -n "${_AID:-}" ]]; then
    _XP_LIST="$FUNC_CONFIG_DIR/xmlrpc-parity-flags-list.json"
    _XP_VIEW="$FUNC_CONFIG_DIR/xmlrpc-parity-flags-view.json"
    run_bzr --api xmlrpc attachment list "$_AB"
    if assert_success; then
        if ! jq -ceS --argjson id "$_AID" \
            '[.[] | select(.id == $id)][0].flags | sort_by(.name, .status, .setter, .requestee)' \
            "$BZR_STDOUT" >"$_XP_LIST" ||
            ! jq -e 'length > 0 and any(.[]; .name == "bzr-attachment-review")' \
                "$_XP_LIST" >/dev/null; then
            test_fail "XML-RPC attachment list did not return the review flag"
        else
            run_bzr --api xmlrpc attachment view "$_AID"
            if assert_success; then
                if ! jq -ceS '.flags | sort_by(.name, .status, .setter, .requestee)' \
                    "$BZR_STDOUT" >"$_XP_VIEW" ||
                    ! jq -e 'length > 0 and any(.[]; .name == "bzr-attachment-review")' \
                        "$_XP_VIEW" >/dev/null; then
                    test_fail "XML-RPC attachment view did not return the review flag"
                elif cmp -s "$_XP_LIST" "$_XP_VIEW"; then
                    test_pass
                else
                    test_fail "XML-RPC attachment list and view flags differ"
                fi
            fi
        fi
    fi
else test_skip "XML-RPC attachment flag parity applies to bz50"; fi

# Ordinary attachment responses contain nested arrays/structs and XML-RPC booleans.
for _XP_SERVER in test public; do
    case "$_XP_SERVER" in
        test)
            test_begin "xmlrpc-attachment-booleans-authenticated" "XML-RPC attachment booleans (auth)"
            ;;
        public)
            test_begin "xmlrpc-attachment-booleans-public" "XML-RPC attachment booleans (public)"
            ;;
    esac
    if [[ "$BZ_VERSION" == "bz50" ]] && [[ -n "${_AB:-}" ]] && [[ -n "${_AID:-}" ]]; then
        run_bzr --server "$_XP_SERVER" --api xmlrpc attachment list "$_AB"
        if assert_success; then
            if jq -e --argjson id "$_AID" \
                '[.[] | select(.id == $id)][0] | .is_private == false and
                 .is_obsolete == false and .is_patch == false and
                 any(.flags[]; .name == "bzr-attachment-review")' "$BZR_STDOUT" >/dev/null; then
                test_pass
            else
                test_fail "XML-RPC attachment booleans or nested review flag differed"
            fi
        fi
    else test_skip "XML-RPC compatibility fixture requires bz50"; fi
done
unset _XP_SERVER

rm -f "$_AF"
unset -f _assert_transport_timestamp_parity
unset _AB _AF _AID _XP_LIST _XP_VIEW

# Prove the production attachment response variants together so the same
# self-contained fixture covers create, metadata reads, body reads, list body
# exclusion, bulk re-fetch, and a named credentialless metadata read.
_AC_ATTACH_BUG=$(make_bug --product FuncTestProd --component Backend \
    --op-sys Linux --platform PC --description d \
    --summary "attachment-comment proxy attachment host")
_AC_ATTACH_FILE=$(mktemp "$FUNC_CONFIG_DIR/ac-attachment.XXXXXX")
_AC_ATTACH_DOWNLOAD=$(mktemp "$FUNC_CONFIG_DIR/ac-download.XXXXXX")
_AC_ATTACH_BULK=$(mktemp -d "$FUNC_CONFIG_DIR/ac-bulk.XXXXXX")
printf 'attachment-comment proxy bytes' >"$_AC_ATTACH_FILE"

test_begin "production-shaped-attachment-wire-variants" "production-shaped attachment wire variants"
export BZR_FUNC_REDHAT_MODE=attachment-comment
if redhat_shape_start "$BZ_PORT"; then
    unset BZR_FUNC_REDHAT_MODE
    export BZR_FUNC_INLINE_KEY="$API_KEY"
    _AC_ATTACH_OK=1

    run_bzr --api rest \
        --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
        --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
        attachment upload "$_AC_ATTACH_BUG" "$_AC_ATTACH_FILE" \
        --summary "proxy attachment" --comment "proxy upload comment" --comment-private
    if ! assert_success || ! assert_json_exists '.id'; then
        _AC_ATTACH_OK=0
    else
        _AC_ATTACH_ID=$(jq -r '.id' "$BZR_STDOUT")
    fi

    if [[ $_AC_ATTACH_OK -eq 1 ]]; then
        run_bzr --api rest \
            --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
            --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
            attachment view "$_AC_ATTACH_ID"
        if ! assert_success || ! assert_json '.summary' "proxy attachment"; then
            _AC_ATTACH_OK=0
        fi
    fi

    if [[ $_AC_ATTACH_OK -eq 1 ]]; then
        run_bzr --api rest \
            --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
            --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
            attachment download "$_AC_ATTACH_ID" --out "$_AC_ATTACH_DOWNLOAD"
        if ! assert_success ||
            ! assert_file_contains "$_AC_ATTACH_DOWNLOAD" "attachment-comment proxy bytes"; then
            _AC_ATTACH_OK=0
        fi
    fi

    if [[ $_AC_ATTACH_OK -eq 1 ]]; then
        run_bzr --api rest \
            --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
            --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
            attachment list "$_AC_ATTACH_BUG"
        if ! assert_success ||
            ! jq -e --argjson id "$_AC_ATTACH_ID" 'any(.[]; .id == $id)' \
                "$BZR_STDOUT" >/dev/null; then
            _AC_ATTACH_OK=0
        fi
    fi

    if [[ $_AC_ATTACH_OK -eq 1 ]]; then
        _AC_BODY_FETCH_BEFORE=$(awk \
            '/attachment-comment shaped route=attachment-by-id-body count=/ { count++ } END { print count + 0 }' \
            "$REDHAT_SHAPE_LOG")
        run_bzr --api rest \
            --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
            --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
            attachment download --bug "$_AC_ATTACH_BUG" --out-dir "$_AC_ATTACH_BULK"
        _AC_BODY_FETCH_AFTER=$(awk \
            '/attachment-comment shaped route=attachment-by-id-body count=/ { count++ } END { print count + 0 }' \
            "$REDHAT_SHAPE_LOG")
        _AC_BULK_FILE=""
        if [[ -d "$_AC_ATTACH_BULK/$_AC_ATTACH_BUG" ]]; then
            _AC_BULK_FILE=$(find "$_AC_ATTACH_BULK/$_AC_ATTACH_BUG" \
                -type f -print -quit)
        fi
        if ! assert_success || [[ $_AC_BODY_FETCH_AFTER -le $_AC_BODY_FETCH_BEFORE ]] ||
            [[ -z "$_AC_BULK_FILE" ]] ||
            ! assert_file_contains "$_AC_BULK_FILE" "attachment-comment proxy bytes"; then
            _AC_ATTACH_OK=0
        fi
    fi

    run_bzr config set-server attachment-comment-public \
        --url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" --api rest
    if ! assert_success; then _AC_ATTACH_OK=0; fi
    if [[ $_AC_ATTACH_OK -eq 1 ]]; then
        run_bzr --server attachment-comment-public attachment view "$_AC_ATTACH_ID"
        if ! assert_success || ! assert_json '.summary' "proxy attachment"; then
            _AC_ATTACH_OK=0
        fi
    fi
    run_bzr config remove-server attachment-comment-public
    if ! assert_success; then _AC_ATTACH_OK=0; fi

    for _AC_ATTACH_ROUTE in attachment-upload comment-privacy \
        attachment-by-id-metadata attachment-by-id-body \
        attachment-list-excludes-body; do
        if ! grep -Fq \
            "attachment-comment shaped route=${_AC_ATTACH_ROUTE} count=" \
            "$REDHAT_SHAPE_LOG"; then
            _AC_ATTACH_OK=0
        fi
    done
    redhat_shape_stop || _AC_ATTACH_OK=0
    unset BZR_FUNC_INLINE_KEY
    if [[ $_AC_ATTACH_OK -eq 1 ]]; then
        test_pass
    else
        test_fail "production-shaped attachment proof failed; proxy log: $REDHAT_SHAPE_LOG"
    fi
else
    unset BZR_FUNC_REDHAT_MODE
    test_fail "attachment-comment response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"
fi

rm -f "$_AC_ATTACH_FILE" "$_AC_ATTACH_DOWNLOAD"
rm -rf "$_AC_ATTACH_BULK"
unset _AC_ATTACH_BUG _AC_ATTACH_FILE _AC_ATTACH_DOWNLOAD _AC_ATTACH_BULK
unset _AC_ATTACH_ID _AC_ATTACH_OK _AC_ATTACH_ROUTE _AC_BULK_FILE
unset _AC_BODY_FETCH_BEFORE _AC_BODY_FETCH_AFTER
echo ""

# ── Several bugs (issue #1446) ───────────────────────────────────────
LIST_A=$(make_bug --product FuncTestProd --component Backend --op-sys All --platform All \
    --summary "attachment multi A" --description "Multi-bug attachment fixture")
LIST_B=$(make_bug --product FuncTestProd --component Backend --op-sys All --platform All \
    --summary "attachment multi B" --description "Multi-bug attachment fixture")
LIST_EMPTY=$(make_bug --product FuncTestProd --component Backend --op-sys All --platform All \
    --summary "attachment multi empty" --description "Never gets an attachment")

test_begin "fixture-multi-bug-attachments" "fixture: two bugs with one attachment each"
if [[ -n "$LIST_A" && -n "$LIST_B" && -n "$LIST_EMPTY" ]]; then
    run_bzr attachment upload "$LIST_A" "$FUNC_ATTACH_FILE" --summary "multi A file"
    if assert_success; then
        run_bzr attachment upload "$LIST_B" "$FUNC_ATTACH_FILE" --summary "multi B file"
        if assert_success; then test_pass; fi
    fi
else test_fail "could not create the attachment bugs"; fi

for _LIST_API in rest xmlrpc; do
    case "$_LIST_API" in
        rest)
            test_begin "multi-bug-attachment-list-rest" "multi-bug attachment list keeps order, duplicates and bug_id (REST)"
            ;;
        xmlrpc)
            test_begin "multi-bug-attachment-list-xmlrpc" "multi-bug attachment list keeps order, duplicates and bug_id (XML-RPC)"
            ;;
    esac
    run_bzr --api "$_LIST_API" attachment list "$LIST_B" "$LIST_EMPTY" "$LIST_A" "$LIST_B"
    if assert_success &&
        assert_json "map(.bug_id) == [$LIST_B, $LIST_A, $LIST_B]" "true" &&
        assert_json 'map(.summary) | join(",")' "multi B file,multi A file,multi B file"; then
        test_pass
    fi
done
unset _LIST_API

test_begin "multi-bug-attachment-list-fields-keep-bug-id" "multi-bug attachment list keeps bug_id through field selection"
run_bzr attachment list "$LIST_A" "$LIST_B" --fields summary
if assert_success && assert_json 'map(keys | join(",")) | unique | join(";")' "bug_id,summary" &&
    assert_stderr_contains "keeping bug_id"; then
    run_bzr attachment list "$LIST_A" "$LIST_B" --exclude-fields bug_id
    if assert_success && assert_json "map(.bug_id) == [$LIST_A, $LIST_B]" "true" &&
        assert_stderr_contains "keeping bug_id"; then test_pass; fi
fi

test_begin "multi-bug-attachment-list-ndjson" "multi-bug attachment list NDJSON carries bug_id"
run_bzr_raw --output ndjson attachment list "$LIST_A" "$LIST_B"
if assert_success && assert_ndjson_line_count 2; then
    if jq -se "map(.bug_id) == [$LIST_A, $LIST_B]" "$BZR_STDOUT" >/dev/null; then
        test_pass
    else test_fail "NDJSON records lack ordered bug_id"; fi
fi

test_begin "multi-bug-attachment-list-table" "multi-bug attachment list table groups by bug"
run_bzr_raw --output table attachment list "$LIST_A" "$LIST_EMPTY"
if assert_success && assert_stdout_contains "Bug #$LIST_A" &&
    assert_stdout_contains "multi A file" && assert_stdout_contains "Bug #$LIST_EMPTY" &&
    assert_stdout_contains "No attachments\."; then test_pass; fi

test_begin "attachment-list-bug-without-attachments" "attachment list of a bug without attachments succeeds"
run_bzr attachment list "$LIST_EMPTY"
if assert_success && assert_json '.' '[]'; then test_pass; fi

test_begin "multi-bug-attachment-list-missing-bug-aborts" "multi-bug attachment list aborts on a missing bug"
run_bzr_raw --json attachment list "$LIST_A" 99999999
if assert_exit_code 4 && assert_stderr_json '.error.api_code' "101" &&
    assert_stdout_empty; then test_pass; fi

test_begin "multi-bug-attachment-list-permissive-skips" "multi-bug attachment list --permissive skips a missing bug"
run_bzr attachment list 99999999 "$LIST_A" --permissive
if assert_success && assert_json "map(.bug_id) == [$LIST_A]" "true" &&
    assert_stderr_contains "bug 99999999: " &&
    assert_stderr_contains "1 of 2 bugs could not be read"; then test_pass; fi

test_begin "attachment-list-permissive-single-id-rejected" "attachment list --permissive with one ID exits 7"
run_bzr attachment list "$LIST_A" --permissive
if assert_exit_code 7; then test_pass; fi

test_begin "credentialless-multi-bug-attachment-list" "credentialless multi-bug attachment list"
run_bzr_raw --json --server public attachment list "$LIST_A" "$LIST_B"
if assert_success &&
    assert_json "map(.bug_id) == [$LIST_A, $LIST_B]" "true"; then test_pass; fi

# Stock Bugzilla always answers for the requested bug, so the proxy supplies the
# answers that do not (ADR 0256).
test_begin "attachment-list-missing-entry-exits-2" "attachment list exits 2 when the server returns no entry"
export BZR_FUNC_REDHAT_MODE=attachment-list-no-entry
if redhat_shape_start "$BZ_PORT"; then
    run_bzr --api rest --server-url "http://127.0.0.1:$REDHAT_SHAPE_PORT" attachment list "$LIST_A"
    if assert_exit_code 2 && assert_stderr_json '.error.type' "not_found" &&
        assert_stdout_empty; then
        run_bzr --api rest --server-url "http://127.0.0.1:$REDHAT_SHAPE_PORT" \
            attachment list "$LIST_A" "$LIST_B" --permissive
        if assert_success && assert_json '.' '[]' &&
            assert_stderr_contains "2 of 2 bugs could not be read"; then test_pass; fi
    fi
    redhat_shape_stop
else test_fail "response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"; fi

test_begin "attachment-list-other-bug-exits-10" "attachment list exits 10 when the server returns another bug's attachment"
export BZR_FUNC_REDHAT_MODE=attachment-list-other-bug
if redhat_shape_start "$BZ_PORT"; then
    run_bzr --api rest --server-url "http://127.0.0.1:$REDHAT_SHAPE_PORT" attachment list "$LIST_A"
    if assert_exit_code 10 && assert_stdout_empty; then
        run_bzr --api rest --server-url "http://127.0.0.1:$REDHAT_SHAPE_PORT" \
            attachment list "$LIST_A" "$LIST_B" --permissive
        if assert_exit_code 10 && assert_stdout_empty; then test_pass; fi
    fi
    redhat_shape_stop
else test_fail "response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"; fi
unset BZR_FUNC_REDHAT_MODE LIST_A LIST_B LIST_EMPTY

_assert_attachment_mutation_results() {
    local format="$1"
    # shellcheck disable=SC2034 # Failure rendering reads this dynamically scoped context.
    local BZR_ATTACHMENT_BATCH=1
    assert_exit_code 11 || return 1
    assert_json '[.resource, .action] | join(",")' attachment,downloaded || return 1
    assert_json '[.summary.succeeded, .summary.failed] | join(",")' 1,1 || return 1
    assert_json '[.attachment_results[].status] | sort | join(",")' error,ok || return 1
    if [[ "$format" == ndjson ]]; then
        assert_ndjson_line_count 1 || return 1
        assert_raw_json 'has("schema_version")' false || return 1
    fi
}

_check_attachment_mutation_results() {
    local server format directory
    for server in test public; do
        for format in json ndjson; do
            if ! directory=$(mktemp -d "$FUNC_CONFIG_DIR/attachment-markers.XXXXXX"); then
                # shellcheck disable=SC2034 # Allocation has no current CLI capture to render.
                local BZR_STDOUT="" BZR_STDERR="" BZR_ATTACHMENT_BATCH=0
                test_fail "cannot create attachment test directory; check permissions and space"
                return 1
            fi
            run_bzr_raw --server "$server" --output "$format" \
                attachment download "$ATTACH_ID" 999999 --out-dir "$directory"
            _assert_attachment_mutation_results "$format" || return 1
        done
    done
}
test_begin "attachment-mutation-results-partial-public" "bulk markers preserve partial results"
if [[ -n "${ATTACH_ID:-}" && "$ATTACH_ID" != null ]]; then
    if _check_attachment_mutation_results; then test_pass; fi
else
    test_fail "attachment fixture is required for mutation result coverage"
fi
unset -f _check_attachment_mutation_results _assert_attachment_mutation_results

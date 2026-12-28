# 11b-bug-verbs
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: none (creates its own bugs). Creates: none shared.
# shellcheck shell=bash
#
# Covers the convenience verbs added since v0.4.4 that work against stock
# Bugzilla 5.x: `bug resolve` and `bug dup`. `bug close`/`bug reopen` are NOT
# exercised for successful transitions here: the default container workflow has
# no CLOSED/REOPENED statuses (see verbs.rs and issue #349).

# ══════════════════════════════════════════════════════════════════════
# Phase 11b: Bug convenience verbs (resolve, dup)
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 11b: Bug verbs (resolve, dup) ─────────────────────"

_VERB_CREATE=(--product FuncTestProd --component Backend --op-sys Linux --platform PC --description d)

test_begin "bug-resolve-default-fixed" "bug resolve (default FIXED)"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb resolve default")
run_bzr bug resolve "$VID"
if assert_success && assert_json '.updates[0].outcome' confirmed &&
    assert_json '.updates[0].receipt.changes.status.added' RESOLVED; then
    run_bzr bug view "$VID"
    if assert_json '.status' "RESOLVED" && assert_json '.resolution' "FIXED"; then test_pass; fi
fi

test_begin "bug-resolve-explicit-verified-fixed" "bug resolve --status VERIFIED --as FIXED"
run_bzr bug resolve "$VID" --status VERIFIED --as FIXED
if assert_success; then
    run_bzr bug view "$VID"
    if assert_json '.status' "VERIFIED" && assert_json '.resolution' "FIXED"; then test_pass; fi
fi

test_begin "bug-resolve-invalid-status-exits-7" "bug resolve invalid --status exits 7"
run_bzr bug resolve "$VID" --status CUSTOM_RESOLVED
if assert_exit_code 7 && assert_stderr_contains "no status named"; then test_pass; fi

test_begin "bug-resolve-as-wontfix" "bug resolve --as WONTFIX"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb resolve wontfix")
run_bzr bug resolve "$VID" --as WONTFIX
if assert_success; then
    run_bzr bug view "$VID"
    if assert_json '.status' "RESOLVED" && assert_json '.resolution' "WONTFIX"; then test_pass; fi
fi

test_begin "bug-resolve-comment-lands-an-atomic-comment" "bug resolve --comment lands an atomic comment"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb resolve comment")
run_bzr bug resolve "$VID" --as FIXED --comment "resolved via verb"
if assert_success; then
    run_bzr comment list "$VID"
    if assert_stdout_contains "resolved via verb"; then test_pass; fi
fi

test_begin "bug-dup-marks-source-a-duplicate-of-target" "bug dup marks source a duplicate of target"
SRC=$(make_bug "${_VERB_CREATE[@]}" --summary "verb dup source")
TGT=$(make_bug "${_VERB_CREATE[@]}" --summary "verb dup target")
run_bzr bug dup "$SRC" "$TGT"
if assert_success; then
    run_bzr bug view "$SRC"
    if assert_json '.status' "RESOLVED" && assert_json '.resolution' "DUPLICATE" &&
        assert_json '.dupe_of' "$TGT"; then test_pass; fi
fi

test_begin "bug-resolve-batch-partial-failure-exit-11-commits-valid-leg" "bug resolve batch partial failure (exit 11) commits valid leg"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb resolve batch")
run_bzr bug resolve "$VID" 999999 --as FIXED
if assert_exit_code 11; then
    run_bzr bug view "$VID"
    if assert_json '.status' "RESOLVED"; then test_pass; fi
fi

test_begin "bug-resolve-expect-unchanged-since-happy-path" "bug resolve --expect-unchanged-since happy path"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb resolve guarded")
run_bzr bug view "$VID"
if assert_success; then
    LCT=$(jq -r '.last_change_time' "$BZR_STDOUT" 2>/dev/null || true)
    run_bzr bug resolve "$VID" --expect-unchanged-since "$LCT"
    if assert_success; then
        run_bzr bug view "$VID"
        if assert_json '.status' "RESOLVED"; then test_pass; fi
    fi
fi

test_begin "bug-dup-expect-unchanged-since-detects-collision" "bug dup --expect-unchanged-since detects collision"
SRC=$(make_bug "${_VERB_CREATE[@]}" --summary "verb dup guarded source")
TGT=$(make_bug "${_VERB_CREATE[@]}" --summary "verb dup guarded target")
run_bzr bug view "$SRC"
if assert_success; then
    LCT=$(jq -r '.last_change_time' "$BZR_STDOUT" 2>/dev/null || true)
    # last_change_time is second-granular: an update in the same second as the
    # create leaves it equal to $LCT, so cross a second boundary first.
    sleep 1
    run_bzr bug update "$SRC" --whiteboard "verb-guard-touch"
    if wait_for_changed "$SRC" "$LCT"; then
        run_bzr bug dup "$SRC" "$TGT" --expect-unchanged-since "$LCT"
        if assert_exit_code 14; then test_pass; fi
    else
        test_skip "last_change_time did not advance within retry budget"
    fi
fi

# Repeated IDs fail locally even when the default verb status is not configured.
test_begin "bug-close-duplicate-ids" "bug close rejects repeated mutation IDs"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb close duplicate IDs")
run_bzr bug view "$VID"
_VERB_STATUS=$(jq -r '.status' "$BZR_STDOUT")
run_bzr --yes bug close "$VID" "0$VID"
if assert_exit_code 7 && assert_stderr_json '.error.field' "ids" &&
    assert_stderr_json '.error.value' "$VID" && assert_stdout_empty; then
    run_bzr bug view "$VID"
    if assert_json '.status' "$_VERB_STATUS"; then test_pass; fi
fi

test_begin "bug-close-duplicate-ids-credentialless" "credentialless close repeats"
run_bzr --config "$FUNC_CONFIG_DIR/verbs-no-config.toml" bug close "$VID" "$VID"
if assert_exit_code 7 && assert_stderr_json '.error.value' "$VID" &&
    assert_stdout_empty; then test_pass; fi

test_begin "bug-close-duplicate-ids-preview" "credentialless close preview repeats"
run_bzr --config "$FUNC_CONFIG_DIR/verbs-no-config.toml" --dry-run bug close "$VID" "$VID"
if assert_exit_code 7 && assert_stderr_json '.error.value' "$VID" &&
    assert_stdout_empty; then test_pass; fi

test_begin "bug-resolve-duplicate-ids" "bug resolve rejects repeated mutation IDs"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb resolve duplicate IDs")
run_bzr bug view "$VID"
_VERB_STATUS=$(jq -r '.status' "$BZR_STDOUT")
run_bzr --yes bug resolve "$VID" "0$VID"
if assert_exit_code 7 && assert_stderr_json '.error.field' "ids" &&
    assert_stderr_json '.error.value' "$VID" && assert_stdout_empty; then
    run_bzr bug view "$VID"
    if assert_json '.status' "$_VERB_STATUS"; then test_pass; fi
fi

test_begin "bug-resolve-duplicate-ids-credentialless" "credentialless resolve repeats"
run_bzr --config "$FUNC_CONFIG_DIR/verbs-no-config.toml" bug resolve "$VID" "$VID"
if assert_exit_code 7 && assert_stderr_json '.error.value' "$VID" &&
    assert_stdout_empty; then test_pass; fi

test_begin "bug-resolve-duplicate-ids-preview" "credentialless resolve preview repeats"
run_bzr --config "$FUNC_CONFIG_DIR/verbs-no-config.toml" --dry-run bug resolve "$VID" "$VID"
if assert_exit_code 7 && assert_stderr_json '.error.value' "$VID" &&
    assert_stdout_empty; then test_pass; fi

test_begin "bug-reopen-duplicate-ids" "bug reopen rejects repeated mutation IDs"
VID=$(make_bug "${_VERB_CREATE[@]}" --summary "verb reopen duplicate IDs")
run_bzr bug view "$VID"
_VERB_STATUS=$(jq -r '.status' "$BZR_STDOUT")
run_bzr --yes bug reopen "$VID" "0$VID"
if assert_exit_code 7 && assert_stderr_json '.error.field' "ids" &&
    assert_stderr_json '.error.value' "$VID" && assert_stdout_empty; then
    run_bzr bug view "$VID"
    if assert_json '.status' "$_VERB_STATUS"; then test_pass; fi
fi

test_begin "bug-reopen-duplicate-ids-credentialless" "credentialless reopen repeats"
run_bzr --config "$FUNC_CONFIG_DIR/verbs-no-config.toml" bug reopen "$VID" "$VID"
if assert_exit_code 7 && assert_stderr_json '.error.value' "$VID" &&
    assert_stdout_empty; then test_pass; fi

test_begin "bug-reopen-duplicate-ids-preview" "credentialless reopen preview repeats"
run_bzr --config "$FUNC_CONFIG_DIR/verbs-no-config.toml" --dry-run bug reopen "$VID" "$VID"
if assert_exit_code 7 && assert_stderr_json '.error.value' "$VID" &&
    assert_stdout_empty; then test_pass; fi

unset _VERB_STATUS

unset _VERB_CREATE VID SRC TGT LCT
echo ""

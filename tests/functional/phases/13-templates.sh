# 13-templates
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

TMPL_BUG=''

# ══════════════════════════════════════════════════════════════════════
# Phase 13: Templates
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 13: Templates ───────────────────────────────────────"

test_begin "template-save" "template save"
run_bzr template save func-tmpl --product FuncTestProd --component Backend --priority Normal --severity normal --platform PC
if assert_success; then test_pass; fi

test_begin "template-list" "template list"
run_bzr_raw template list
if assert_success && assert_stdout_contains "func-tmpl"; then test_pass; fi

test_begin "template-show" "template show"
run_bzr template show func-tmpl
if assert_success && assert_json '.product' "FuncTestProd"; then test_pass; fi

test_begin "bug-create-template" "bug create --template"
run_bzr bug create --template func-tmpl --summary "Bug from template" \
    --description "Description from template test" --op-sys All
if assert_success && assert_json_exists '.id'; then
    TMPL_BUG=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-view-verify-template-fields" "bug view (verify template fields)"
if [[ -n "$TMPL_BUG" ]]; then
    run_bzr bug view "$TMPL_BUG"
    if assert_success && assert_json '.product' "FuncTestProd" && assert_json '.component[0]' "Backend" && assert_json '.priority' "Normal" && assert_json '.platform' "PC"; then
        test_pass
    fi
else test_skip "no TMPL_BUG"; fi

test_begin "template-save-metadata-fields" "template save metadata fields"
run_bzr template save meta-tmpl --product FuncTestProd --component Backend \
    --priority Normal --severity normal --url "http://example.com/template" \
    --whiteboard "template-wb" --target-milestone=--- --deadline 2026-12-27 \
    --cc "$ADMIN_EMAIL" --flag 'bzr_bug_review?'
if assert_success; then
    run_bzr template show meta-tmpl
    if assert_json '.url' "http://example.com/template" &&
        assert_json '.whiteboard' "template-wb" &&
        assert_json '.deadline' "2026-12-27"; then test_pass; fi
fi

test_begin "bug-create-template-metadata-applies" "bug create --template metadata applies"
run_bzr bug create --template meta-tmpl --summary "Bug from meta template" \
    --description "Description from meta template" --op-sys Linux --platform PC
if assert_success && assert_json_exists '.id'; then
    _TMETA_BUG=$(jq -r '.id' "$BZR_STDOUT")
    run_bzr bug view "$_TMETA_BUG"
    if assert_json '.url' "http://example.com/template" &&
        assert_json '.whiteboard' "template-wb" &&
        assert_json_contains '[.flags[].name] | join(",")' "bzr_bug_review"; then test_pass; fi
fi

test_begin "template-update-clear-metadata" "template update --clear metadata"
run_bzr template update meta-tmpl --clear url --clear whiteboard --cc "$ADMIN_EMAIL"
if assert_success; then
    run_bzr template show meta-tmpl
    if assert_json '.url' "null" &&
        assert_json '.whiteboard' "null" &&
        assert_json_contains '.cc | join(",")' "$ADMIN_EMAIL"; then test_pass; fi
fi

test_begin "template-delete-metadata-template" "template delete metadata template"
run_bzr template delete meta-tmpl
if assert_success; then
    run_bzr template show meta-tmpl
    if assert_failure; then test_pass; fi
fi
unset _TMETA_BUG

_FLAG_CONFIG="$FUNC_CONFIG_DIR/flag-validation.toml"
(umask 077; cat >"$_FLAG_CONFIG" <<TOML
[servers.public]
url = "$BZ_URL"

[templates.legacy-flags]
product = "FuncTestProd"
flags = ["bzr-bug-review-($ADMIN_EMAIL)"]
TOML
)

test_begin "template-save-rejects-requestee" "credentialless save rejects grant with requestee"
run_bzr --config "$_FLAG_CONFIG" --server public template save invalid-flags \
    --flag "bzr-bug-review+($ADMIN_EMAIL)"
if assert_exit_code 7 && assert_stderr_contains "requestee requires status '?'"; then test_pass; fi

test_begin "template-update-rejects-requestee" "credentialless update rejects clear with requestee"
run_bzr --config "$_FLAG_CONFIG" --server public template save valid-flags --flag 'bzr-bug-review?'
if assert_success; then
    run_bzr --config "$_FLAG_CONFIG" --server public template update valid-flags \
        --flag "bzr-bug-reviewX($ADMIN_EMAIL)"
    if assert_exit_code 7 && assert_stderr_contains "requestee requires status '?'"; then
        run_bzr --config "$_FLAG_CONFIG" template show valid-flags
        if assert_success && assert_json '.flags[0]' 'bzr-bug-review?'; then test_pass; fi
    fi
fi

test_begin "bug-create-rejects-legacy-requestee" "bug create rejects invalid legacy flag"
run_bzr --config "$_FLAG_CONFIG" --server public --dry-run bug create --template legacy-flags \
    --component Backend --summary "invalid template flag" --description d \
    --op-sys Linux --platform PC
if assert_exit_code 7 && assert_stderr_contains "requestee requires status '?'"; then test_pass; fi

test_begin "bug-create-overrides-legacy-requestee" "bug create can replace an invalid legacy flag"
run_bzr --config "$_FLAG_CONFIG" --server public --dry-run bug create --template legacy-flags \
    --component Backend --summary "override template flag" --description d \
    --op-sys Linux --platform PC --flag 'bzr_bug_review?'
if assert_success && assert_json '.changes.flags | length' '1' &&
    assert_json '.changes.flags[0].name' 'bzr_bug_review' &&
    assert_json '.changes.flags[0].status' '?'; then test_pass; fi

test_begin "template-update-clears-legacy-requestee" "template update can clear an invalid flag"
run_bzr --config "$_FLAG_CONFIG" --server public template update legacy-flags --clear flags
if assert_success; then
    run_bzr --config "$_FLAG_CONFIG" template show legacy-flags
    if assert_success && assert_json '.flags' 'null' &&
        assert_json '.product' 'FuncTestProd'; then test_pass; fi
fi
unset _FLAG_CONFIG

test_begin "template-delete" "template delete"
run_bzr template delete func-tmpl
if assert_success; then test_pass; fi

test_begin "template-show-deleted-expect-failure" "template show (deleted, expect failure)"
run_bzr template show func-tmpl
if assert_failure; then test_pass; fi

echo ""

test_begin "template-platform-aliases-stored-key" "template platform spellings preserve stored key without credentials"
_PLATFORM_CONFIG="$FUNC_CONFIG_DIR/platform-alias.toml"
run_bzr --config "$_PLATFORM_CONFIG" template save platform-alias --platform PC
if assert_success && assert_file_contains "$_PLATFORM_CONFIG" 'rep_platform = "PC"'; then
  run_bzr --config "$_PLATFORM_CONFIG" template update platform-alias --rep-platform All
  if assert_success && assert_file_contains "$_PLATFORM_CONFIG" 'rep_platform = "All"'; then
    run_bzr --config "$_PLATFORM_CONFIG" template update platform-alias --platform PC
    if assert_success && assert_file_contains "$_PLATFORM_CONFIG" 'rep_platform = "PC"'; then
      if grep -q '^platform =' "$_PLATFORM_CONFIG"; then test_fail "unexpected canonical template key"; else
        run_bzr --config "$_PLATFORM_CONFIG" template show platform-alias
        if assert_success && assert_json '.rep_platform' "PC"; then test_pass; fi
      fi
    fi
  fi
fi
unset _PLATFORM_CONFIG

_check_template_mutation_results() {
    local format config operation
    for format in json ndjson; do
        config="$FUNC_CONFIG_DIR/template-marker-$format.toml"
        for operation in saved updated deleted; do
            case "$operation" in
            saved)
                run_bzr_raw --config "$config" --output "$format" \
                    template save marker-contract --product FuncTestProd
                ;;
            updated)
                run_bzr_raw --config "$config" --output "$format" \
                    template update marker-contract --description changed
                ;;
            deleted)
                run_bzr_raw --config "$config" --output "$format" \
                    template delete marker-contract
                ;;
            esac
            assert_success || return 1
            assert_json '.resource' template || return 1
            assert_json '.action' "$operation" || return 1
            assert_json '.name' marker-contract || return 1
            assert_json 'keys | sort | join(",")' action,name,resource || return 1
            if [[ "$format" == ndjson ]]; then
                assert_ndjson_line_count 1 || return 1
                assert_raw_json 'has("schema_version")' false || return 1
            fi
        done
    done
}
test_begin "template-mutation-results-credentialless" "credentialless template result formats"
if _check_template_mutation_results; then test_pass; fi
unset -f _check_template_mutation_results

# ── Field selection (issue #1468), without a server or credentials ────
_TEMP_FIELDS_CONFIG="$FUNC_CONFIG_DIR/template-fields.toml"
cat >"$_TEMP_FIELDS_CONFIG" <<'TOML'
[templates.product]
product = "Fedora"
component = "kernel"
[templates.other]
priority = "high"
TOML

test_begin "credentialless-template-list-fields" "template list selects fields inside each entry and keeps the names"
run_bzr_raw --json --config "$_TEMP_FIELDS_CONFIG" template list --fields product
if assert_success && assert_json '. == {"product":{"product":"Fedora"},"other":{}}' 'true'; then
    run_bzr_raw --output ndjson --config "$_TEMP_FIELDS_CONFIG" template list --fields product
    if assert_success && assert_ndjson_line_count 1 &&
        assert_json '. == {"product":{"product":"Fedora"},"other":{}}' 'true'; then test_pass; fi
fi

test_begin "credentialless-template-list-fields-empty" "template list selects fields of no entries"
run_bzr_raw --json --config "$FUNC_CONFIG_DIR/template-fields-none.toml" template list --fields product
if assert_success && assert_json '. == {}' 'true'; then test_pass; fi

test_begin "credentialless-template-show-fields" "template show selects fields, name included"
run_bzr_raw --json --config "$_TEMP_FIELDS_CONFIG" template show product --fields name,component
if assert_success && assert_json '. == {"name":"product","component":"kernel"}' 'true'; then
    run_bzr_raw --output ndjson --config "$_TEMP_FIELDS_CONFIG" template show product --exclude-fields name
    if assert_success && assert_ndjson_line_count 1 && assert_json 'has("name")' 'false' &&
        assert_json 'has("product")' 'true'; then test_pass; fi
fi

test_begin "credentialless-template-fields-rejected" "template reads reject unknown and empty selections"
run_bzr_raw --json --config "$_TEMP_FIELDS_CONFIG" template list --fields name
if assert_exit_code 7 && assert_stderr_json '.error.field' "--fields" && assert_stdout_empty; then
    run_bzr_raw --json --config "$_TEMP_FIELDS_CONFIG" template show product --exclude-fields bogus
    if assert_exit_code 7 && assert_stderr_json '.error.field' "--exclude-fields"; then
        run_bzr_raw --json --config "$_TEMP_FIELDS_CONFIG" template list \
            --fields product --exclude-fields product
        if assert_exit_code 7 && assert_stdout_empty; then
            run_bzr_raw --json --config "$_TEMP_FIELDS_CONFIG" template show product \
                --fields product --exclude-fields product
            if assert_exit_code 7 && assert_stdout_empty; then test_pass; fi
        fi
    fi
fi

test_begin "credentialless-template-fields-table-warning" "template table output ignores --fields with a warning"
run_bzr_raw --output table --config "$_TEMP_FIELDS_CONFIG" template list --fields product
if assert_success && assert_stdout_contains "priority=high" && assert_stderr_contains "--fields"; then
    run_bzr_raw --output table --config "$_TEMP_FIELDS_CONFIG" template show product --fields name
    if assert_success && assert_stdout_contains "Fedora" &&
        assert_stderr_contains "--fields"; then test_pass; fi
fi
unset _TEMP_FIELDS_CONFIG

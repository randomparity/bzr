# 18-completion-schema
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: BUG1 and the test/public servers. Creates: none.
# shellcheck shell=bash
# shellcheck disable=SC2016

# ══════════════════════════════════════════════════════════════════════
# Phase 18: Completion & Schema
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 18: Completion & Schema ───────────────────────────"

# completion: each shell emits a non-empty, shell-appropriate script.
test_begin "completion-bash" "completion bash"
run_bzr_raw completion bash
if assert_success && assert_stdout_contains "_bzr()"; then test_pass; fi

test_begin "completion-zsh" "completion zsh"
run_bzr_raw completion zsh
if assert_success && assert_stdout_contains "#compdef bzr"; then test_pass; fi

test_begin "completion-fish" "completion fish"
run_bzr_raw completion fish
if assert_success && assert_stdout_contains "complete -c bzr"; then test_pass; fi

test_begin "completion-powershell" "completion powershell"
run_bzr_raw completion powershell
if assert_success && assert_stdout_contains "Register-ArgumentCompleter"; then test_pass; fi

test_begin "completion-elvish" "completion elvish"
run_bzr_raw completion elvish
if assert_success && assert_stdout_contains "edit:completion"; then test_pass; fi

test_begin "completion-invalid-shell-clap-rejects-exit-2" "completion invalid shell (clap rejects, exit 2)"
run_bzr_raw completion notashell
if assert_exit_code 2 && assert_stderr_contains "invalid value"; then test_pass; fi

# schema: list mode + per-name schema is valid JSON (draft 2020-12).
test_begin "schema-list" "schema (list)"
run_bzr schema
if assert_success && assert_json_valid &&
    assert_schema_list_contains "bug" &&
    assert_schema_list_contains "bug-web-url" &&
    assert_schema_list_contains "bug-create-input" &&
    assert_schema_list_contains "bug-update-input" &&
    assert_schema_list_contains "product-create-input" &&
    assert_schema_list_contains "product-update-input" &&
    assert_schema_list_contains "component-create-input" &&
    assert_schema_list_contains "component-update-input" &&
    assert_schema_list_contains "user-create-input" &&
    assert_schema_list_contains "user-update-input" &&
    assert_schema_list_contains "group-create-input" &&
    assert_schema_list_contains "group-update-input" &&
    assert_schema_list_contains "server-capabilities" &&
    assert_schema_list_contains "attachment-download-batch-result" &&
    assert_schema_list_contains "attachment-upload-batch-result" &&
    assert_schema_list_contains "attachment-update-input" &&
    assert_schema_list_contains "batch-bug-dry-run-result" &&
    assert_schema_list_contains "component-update-dry-run-result" &&
    assert_schema_list_contains "component-update-result" &&
    assert_schema_list_contains "external-bug-result" &&
    assert_schema_list_contains "auth-result" &&
    assert_schema_list_contains "saved-result" &&
    assert_schema_list_contains "config-import-result" &&
    assert_schema_list_contains "skills-install-preview" &&
    assert_schema_list_contains "skills-install-result" &&
    assert_schema_list_contains "bug-tag-result" &&
    assert_schema_list_contains "error"; then test_pass; fi

test_begin "schema-bug-valid-draft-2020-12-schema" "schema bug (valid draft 2020-12 schema)"
run_bzr schema bug
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema"; then test_pass; fi

test_begin "schema-bug-nullable-resource-output" "schema bug admits live bug output and nullable summary/status"
run_bzr_raw schema bug
if [[ -z "$BUG1" ]]; then
    test_fail "public bug fixture was not created"
elif assert_success &&
    assert_json '.properties.summary.type | sort | join(",")' "null,string" &&
    assert_json '.properties.status.type | sort | join(",")' "null,string"; then
    _SCHEMA_BUG_DOC="$FUNC_CONFIG_DIR/bug-schema.json"
    cp "$BZR_STDOUT" "$_SCHEMA_BUG_DOC"
    _SCHEMA_BUG_OK=1
    for _SCHEMA_BUG_SERVER in test public; do
        run_bzr --server "$_SCHEMA_BUG_SERVER" bug view "$BUG1" --fields id,summary,status,dupe_of
        if ! { assert_success && assert_json '.id' "$BUG1" &&
            assert_json 'has("dupe_of") and .dupe_of == null' "true"; }; then
            _SCHEMA_BUG_OK=0
            break
        fi
        if ! jq -e --slurpfile schema "$_SCHEMA_BUG_DOC" '
            . as $bug | all("summary", "status", "dupe_of";
                . as $field | ($bug[$field] | type) as $kind
                | ($schema[0].properties[$field].type | index($kind)) != null)
        ' "$BZR_STDOUT" >/dev/null; then
            test_fail "bug types from $_SCHEMA_BUG_SERVER do not match the published schema"
            _SCHEMA_BUG_OK=0
            break
        fi
    done
    if [[ $_SCHEMA_BUG_OK == 1 ]]; then test_pass; fi
    unset _SCHEMA_BUG_DOC _SCHEMA_BUG_OK _SCHEMA_BUG_SERVER
fi

test_begin "schema-bug-update-input-valid-draft-2020-12-schema" "schema bug-update-input (valid draft 2020-12 schema)"
run_bzr schema bug-update-input
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema" &&
    assert_json '.["$defs"].bugUpdateInputObject.additionalProperties' "false"; then test_pass; fi

test_begin "schema-product-create-input" "schema product-create-input"
run_bzr schema product-create-input
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema"; then test_pass; fi

test_begin "schema-component-update-input" "component update input schema is closed"
run_bzr --server public schema component-update-input
if assert_success && assert_json_valid &&
  assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema" &&
  assert_json '.additionalProperties' false && assert_json '.properties | keys | length' 5 &&
  assert_json '.required | length' 0 &&
  assert_json '.properties.product.type | sort | join(",")' "null,string" &&
  assert_json '.properties.is_active.type | sort | join(",")' "boolean,null"; then test_pass; fi

test_begin "schema-attachment-update-input" "attachment update input schema is closed"
run_bzr schema attachment-update-input
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema" &&
    assert_json '.additionalProperties' false &&
    assert_json '.properties | keys | join(",")' \
        "content_type,file_name,flags,id,is_obsolete,is_patch,is_private,summary"; then test_pass; fi

test_begin "schema-user-update-input" "schema user-update-input"
run_bzr schema user-update-input
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema"; then test_pass; fi

test_begin "schema-group-update-input" "schema group-update-input"
run_bzr schema group-update-input
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema"; then test_pass; fi

test_begin "schema-server-capabilities-closed-draft-2020-12-schema" "schema server-capabilities (closed draft 2020-12 schema)"
run_bzr schema server-capabilities
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema" &&
    assert_json '.additionalProperties' "false"; then test_pass; fi

test_begin "schema-error-valid-error-envelope-schema" "schema error (valid error envelope schema)"
run_bzr schema error
if assert_success && assert_json_valid &&
    assert_json '.["$schema"]' "https://json-schema.org/draft/2020-12/schema" &&
    assert_json '.properties.error.type' "object" &&
    assert_json '.properties.error.properties.transient.type' "boolean" &&
    assert_json '.properties.error.properties.retryable.type' "boolean" &&
    assert_json '.properties.error.properties.api_code_status.enum | join(",")' "missing,malformed" &&
    assert_json '.properties.error.required | sort | join(",")' "exit_code,message,type" &&
    assert_json '.properties.error.properties.api_code.description |
        contains("including XML-RPC faults") and
        contains("REST errors without a code and XML-RPC fault structs " +
            "without an integer faultCode use -1.") and contains("protocol errors omit")' "true"; then test_pass; fi

# Error JSON routes to stderr even under --json, so assert there.
test_begin "schema-unknown-name-input-error-exit-7" "schema unknown name (input error, exit 7)"
run_bzr schema nosuchschema
if assert_exit_code 7 && assert_stderr_contains '"type":"input"'; then test_pass; fi

test_begin "schema-component-update-preview" "component preview uses names without IDs"
run_bzr --server public --dry-run component update --product FuncTestProd \
  --component Backend --is-active false
if assert_success &&
  assert_json '. == {resource:"component", action:"dry-run", product:"FuncTestProd",
    component:"Backend",
    changes:{description:null, default_assignee:null, is_active:false}}' true; then
  test_pass
fi

test_begin "schema-batch-create-preview" "batch create previews an array without target IDs"
run_bzr --server public --dry-run bug create --from-json - <<'JSON'
[{"product":"FuncTestProd","component":"Backend","summary":"create preview"}]
JSON
if assert_success &&
  assert_json '.resource == "bug" and .action == "dry-run" and .ids == []
    and .changes[0].summary == "create preview"' true; then test_pass; fi

test_begin "schema-batch-update-preview" "batch update previews requests and target IDs"
run_bzr --server public --dry-run bug update --from-json - <<JSON
[{"id":$BUG1,"summary":"update preview"}]
JSON
if assert_success &&
  assert_json '.resource == "bug" and .action == "dry-run"
    and .ids == [.changes[].id] and .changes[0].summary == "update preview"' true &&
  assert_json '.ids[0]' "$BUG1"; then test_pass; fi

echo ""

run_bzr_startup_auto() {
  local -x BZR_OUTPUT
  unset BZR_OUTPUT
  RUST_LOG=off run_bzr_raw "$@"
}

# Startup failures share the published error schema and keep stdout empty.
test_begin "startup-error-schema-contract" "load startup error contract"
run_bzr_startup_auto schema error
_STARTUP_ERROR_SCHEMA="$FUNC_CONFIG_DIR/startup-error-schema.json"
if assert_success && assert_json_valid; then
  cp "$BZR_STDOUT" "$_STARTUP_ERROR_SCHEMA"
  test_pass
fi

assert_startup_error_envelope() {
  local kind="$1" code="$2" versioned="$3"
  if ! assert_exit_code "$code"; then return 1; fi
  if [[ -s "$BZR_STDOUT_RAW" ]]; then
    test_fail "startup error wrote stdout"
    return 1
  fi
  if ! jq -se --arg kind "$kind" --argjson code "$code" \
    --argjson versioned "$versioned" --slurpfile schema "$_STARTUP_ERROR_SCHEMA" '
      length == 1 and (.[0] as $body |
          ($body | keys | sort) ==
              (if $versioned then ["error", "schema_version"] else ["error"] end) and
          ($body.error.type == $kind) and ($body.error.exit_code == $code) and
          ($body.error.message | type == "string") and
          ($body.error.transient == false) and ($body.error.retryable == false) and
          ($schema[0].properties.error.required | sort) == ["exit_code", "message", "type"] and
          ($body.error | keys | sort) == ["exit_code", "message", "retryable", "transient", "type"] and
          all($body.error | keys[]; . as $key |
              $schema[0].properties.error.properties | has($key)) and
          (if $versioned then $body.schema_version | test("^[0-9]+\\.[0-9]+\\.[0-9]+$")
           else true end))' "$BZR_STDERR" >/dev/null; then
    test_fail "stderr is not one error document matching the published contract"
    return 1
  fi
}

test_begin "startup-usage-envelope-json" "startup usage JSON envelope"
RUST_LOG=off run_bzr_raw --json --unknown
if assert_startup_error_envelope usage 2 true; then test_pass; fi

test_begin "startup-usage-envelope-ndjson" "startup usage NDJSON envelope"
RUST_LOG=off run_bzr_raw schema --output=ndjson --unknown
if assert_startup_error_envelope usage 2 false; then test_pass; fi

test_begin "startup-usage-envelope-auto" "startup usage automatic piped JSON"
run_bzr_startup_auto --unknown
if assert_startup_error_envelope usage 2 true; then test_pass; fi

test_begin "startup-invalid-output-environment" "invalid BZR_OUTPUT gets a structured input error"
BZR_OUTPUT=invalid RUST_LOG=off run_bzr_raw schema
if assert_startup_error_envelope input 7 true; then test_pass; fi

test_begin "startup-json-precedes-output-and-env" "startup JSON flag precedence"
BZR_OUTPUT=ndjson RUST_LOG=off run_bzr_raw --json --output table --unknown
if assert_startup_error_envelope usage 2 true; then test_pass; fi

test_begin "startup-cross-level-server-conflict" "global server conflict remains usage exit 2"
RUST_LOG=off run_bzr_raw --server test schema --server-url https://example.test --json
if assert_startup_error_envelope usage 2 true; then test_pass; fi

test_begin "startup-skills-scope-envelope-json" "credentialless missing skills scope JSON"
RUST_LOG=off run_bzr_raw --json skills install --agent codex
if assert_startup_error_envelope input 7 true; then test_pass; fi

test_begin "startup-skills-scope-envelope-ndjson" "credentialless missing skills scope NDJSON"
BZR_OUTPUT=ndjson RUST_LOG=off run_bzr_raw skills install --agent codex
if assert_startup_error_envelope input 7 false; then test_pass; fi

test_begin "startup-skills-scope-envelope-auto" "credentialless missing skills scope automatic JSON"
run_bzr_startup_auto --config "$FUNC_CONFIG_DIR/absent.toml" skills install --agent codex
if assert_startup_error_envelope input 7 true; then test_pass; fi

test_begin "startup-skills-progress-keeps-error-event" "explicit skills progress keeps event then one envelope"
RUST_LOG=off run_bzr_raw --json --progress ndjson skills install --agent codex
if assert_exit_code 7; then
  if jq -se 'length == 2 and .[0].event == "error" and .[0].exit_code == 7
      and .[1].error.type == "input" and .[1].error.exit_code == 7
      and ([.[] | select(has("error"))] | length) == 1' "$BZR_STDERR" >/dev/null; then
    test_pass
  else
    test_fail "explicit progress must precede exactly one error envelope"
  fi
fi

test_begin "startup-non-unicode-joined-output" "invalid joined output uses automatic JSON"
BZR_OUTPUT=table RUST_LOG=off run_bzr_raw --output=$'\xff' schema
if assert_startup_error_envelope usage 2 true; then test_pass; fi
unset _STARTUP_ERROR_SCHEMA

test_begin "schema-bug-web-url" "web URL record schema is closed"
run_bzr schema bug-web-url
if assert_success && assert_json '.type' object &&
  assert_json '.required | sort | join(",")' "id,url" &&
  assert_json '.properties.id.type' string && assert_json '.properties.url.type' string &&
  assert_json '.additionalProperties' false; then test_pass; fi

_check_typed_mutation_schemas() {
    local schema
    for schema in auth-result saved-result config-import-result \
        skills-install-preview skills-install-result bug-tag-result; do
        run_bzr_raw schema "$schema"
        assert_success || return 1
        assert_json '.["$schema"]' https://json-schema.org/draft/2020-12/schema || return 1
        assert_json '.required | index("resource") != null' true || return 1
        assert_json '.required | index("action") != null' true || return 1
        assert_json '.additionalProperties' false || return 1
    done
}
test_begin "schema-typed-mutation-results" "typed result schemas require markers"
if _check_typed_mutation_schemas; then test_pass; fi
unset -f _check_typed_mutation_schemas

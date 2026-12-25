# 18-completion-schema
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: BUG1 and the test/public servers. Creates: two linked bugs.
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
    assert_schema_list_contains "config" &&
    assert_schema_list_contains "field-alias" &&
    assert_schema_list_contains "query" &&
    assert_schema_list_contains "query-list" &&
    assert_schema_list_contains "template" &&
    assert_schema_list_contains "template-list" &&
    assert_schema_list_contains "bug-link" &&
    assert_schema_list_contains "server-info" &&
    assert_schema_list_contains "progress-event" &&
    assert_schema_list_contains "command-schemas" &&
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

# ── Live output against its schemas (issues #1469 and #1470) ──
# The harness has no JSON Schema validator, so this covers the keywords that
# the schemas checked below use and fails on any other one.
_SCHEMA_CHECK='
def valid($schema; $root):
    . as $value
    | ($schema | keys - ["$defs", "$id", "$ref", "$schema", "additionalProperties", "allOf",
        "const", "description", "else", "enum", "if", "items", "maxItems", "maximum", "minItems",
        "minimum", "oneOf", "properties", "required", "then", "title", "type"]) as $other
    | if $other != [] then error("unsupported keyword: \($other)") else . end
    | (if $schema | has("$ref")
        then valid($root["$defs"][$schema["$ref"] | ltrimstr("#/$defs/")]; $root) else true end)
    and ($schema.type // null | . == null or
        ([.] | flatten | index($value | type | if . == "number" then "integer" else . end)) != null)
    and (($schema | has("const") | not) or $schema.const == $value)
    and ($schema.enum == null or ($schema.enum | index([$value])) != null)
    and all($schema.allOf[]?; . as $member | $value | valid($member; $root))
    and ($schema.oneOf == null or
        ([$schema.oneOf[] as $member | select(valid($member; $root))] | length) == 1)
    and (if $schema.if == null then true
        elif valid($schema.if; $root) then valid($schema.then // {}; $root)
        else valid($schema.else // {}; $root) end)
    and (type != "number" or (. >= ($schema.minimum // .) and . <= ($schema.maximum // .)))
    and (type != "array" or (length >= ($schema.minItems // 0)
        and length <= ($schema.maxItems // length)
        and all(.[]; valid($schema.items // {}; $root))))
    and (type != "object" or (($schema.required // []) - keys == []
        and all(to_entries[]; .key as $key
            | (if $schema.properties // {} | has($key) then $schema.properties[$key]
                else $schema.additionalProperties end) as $rule
            | if $rule == false then false
              elif $rule == null or $rule == true then true
              else .value | valid($rule; $root) end)));
$schema[0] as $root
'

_SCHEMA_DOC="$FUNC_CONFIG_DIR/checked-schema.json"
_SCHEMA_RECORDS="$FUNC_CONFIG_DIR/checked-records.json"

# _check_schema_records <schema> <records filter> <jq edit that must be rejected> <file>
# Leaves the schema document in BZR_STDOUT, so <file> must be a different file.
_check_schema_records() {
    local schema="$1" records="$2" edit="$3" file="$4"
    run_bzr_raw schema "$schema"
    assert_success || return 1
    cp "$BZR_STDOUT" "$_SCHEMA_DOC"
    if ! jq -e --slurpfile schema "$_SCHEMA_DOC" \
        "$_SCHEMA_CHECK | all($records; valid(\$root; \$root))" "$file" >/dev/null; then
        test_fail "output does not match schema $schema: $(head -c 300 "$file")"
        return 1
    fi
    if ! jq -e --slurpfile schema "$_SCHEMA_DOC" \
        "$_SCHEMA_CHECK | $edit | any($records; valid(\$root; \$root) | not)" \
        "$file" >/dev/null; then
        test_fail "schema $schema accepts the output after the edit $edit"
        return 1
    fi
}

# _check_read <schema> <records filter> <jq edit that must be rejected> <bzr args...>
_check_read() {
    local schema="$1" records="$2" edit="$3"
    shift 3
    run_bzr_raw --json "$@"
    assert_success || return 1
    cp "$BZR_STDOUT" "$_SCHEMA_RECORDS"
    _check_schema_records "$schema" "$records" "$edit" "$_SCHEMA_RECORDS"
}

_LOCAL_READ_CONFIG="$FUNC_CONFIG_DIR/local-read-schemas.toml"
cat >"$_LOCAL_READ_CONFIG" <<'TOML'
default_server = "plain"
[servers.plain]
url = "https://plain.example"
[servers.stored]
url = "https://stored.example"
email = "user@example.com"
api_key = "local-read-stored-key"
auth_method = "header"
auth_method_source = "pinned"
tls_insecure = true
[servers.token]
url = "https://token.example"
token = "local-read-stored-token"
[servers.command]
url = "https://command.example"
api_key_command = ["pass", "show", "bugzilla"]
[servers.keyring]
url = "https://keyring.example"
api_key_keyring = {}
[templates.product]
[templates.full]
product = "Fedora"
deadline = "someday"
cc = ["a@example.com"]
flags = ["review?"]
[queries.product]
[queries.full]
product = ["Fedora"]
quicksearch = "crash"
limit = 10
fields = "id,summary"
raw_params = [["f1", "bug_id"]]
last_change_time = "someday"
TOML

_check_local_reads() {
    local none="$FUNC_CONFIG_DIR/local-read-schemas-none.toml" key='.servers.stored.api_key'
    # `field-alias` describes one element of the printed array.
    _check_read config . "$key = \"local-read-stored-key\"" \
        --config "$_LOCAL_READ_CONFIG" config show || return 1
    if grep -q "local-read-stored" "$_SCHEMA_RECORDS" ||
        ! jq -e "$key == \"***\"" "$_SCHEMA_RECORDS" >/dev/null; then
        test_fail "config show does not hide the stored credentials"
        return 1
    fi
    _check_read config . '.servers.token.extra = 1' \
        --config "$_LOCAL_READ_CONFIG" config show &&
        _check_read config . 'del(.default_server)' --config "$none" config show &&
        _check_read field-alias '.[]' '.[0].alias = 1' --config "$none" field aliases &&
        _check_read template-list . '.full.cc = []' \
            --config "$_LOCAL_READ_CONFIG" template list &&
        _check_read template-list . '.x = []' --config "$none" template list &&
        _check_read template . 'del(.name)' \
            --config "$_LOCAL_READ_CONFIG" template show full &&
        _check_read template . '.kind = "list"' \
            --config "$_LOCAL_READ_CONFIG" template show product &&
        _check_read query-list . 'del(.product.kind)' \
            --config "$_LOCAL_READ_CONFIG" query list &&
        _check_read query-list . '.x = {}' --config "$none" query list &&
        _check_read query . '.raw_params[0] += ["x"]' \
            --config "$_LOCAL_READ_CONFIG" query show full &&
        _check_read query . '.kind = "filter"' \
            --config "$_LOCAL_READ_CONFIG" query show product
}
test_begin "credentialless-local-read-schemas" "local read output matches its published schemas"
if _check_local_reads; then test_pass; fi
unset -f _check_local_reads
unset _LOCAL_READ_CONFIG

# ── Schemas of a command (issue #1384), without a config file ──
_NO_CONFIG="$FUNC_CONFIG_DIR/absent.toml"

_check_command_schemas() {
    local all="$FUNC_CONFIG_DIR/command-schemas.json" command count=0
    _check_read command-schemas '.[]' '.[0].output = "bug"' \
        --config "$_NO_CONFIG" schema --commands || return 1
    cp "$_SCHEMA_RECORDS" "$all"
    run_bzr --config "$_NO_CONFIG" schema
    assert_success || return 1
    if ! jq -e --slurpfile names "$BZR_STDOUT" \
        '[.[] | .input, .output, .dry_run, .progress | .[]] - $names[0] == []' \
        "$all" >/dev/null; then
        test_fail "the mapping names a schema that is not published"
        return 1
    fi
    while IFS= read -r command; do
        run_bzr --config "$_NO_CONFIG" schema --for "$command"
        assert_success || return 1
        if ! jq -e --arg command "$command" --slurpfile one "$BZR_STDOUT" \
            '[.[] | select(.command == $command)] == $one' "$all" >/dev/null; then
            test_fail "--for and --commands differ for $command"
            return 1
        fi
        count=$((count + 1))
    done < <(jq -r '.[].command' "$all")
    if [[ $count -eq 0 ]]; then
        test_fail "the mapping is empty"
        return 1
    fi
    run_bzr_raw --config "$_NO_CONFIG" --output ndjson schema --commands
    assert_success && assert_ndjson_line_count "$count"
}
test_begin "credentialless-schema-commands" "schema --commands and --for agree"
if _check_command_schemas; then test_pass; fi

test_begin "credentialless-schema-for-roles" "schema --for names the schema of each role"
run_bzr --config "$_NO_CONFIG" schema --for "component update"
if assert_success &&
    assert_json '. == {command:"component update", input:["component-update-input"],
      output:["component-update-result"], dry_run:["component-update-dry-run-result"],
      progress:[], note:null}' true; then test_pass; fi

test_begin "credentialless-schema-for-table" "schema --for table output and a command without a schema"
run_bzr_raw --config "$_NO_CONFIG" --output table schema --for completion
if assert_success && assert_stdout_contains "note: prints a shell script, not JSON"; then
    run_bzr_raw --config "$_NO_CONFIG" --output table schema --for "bug create"
    if assert_success && assert_stdout_contains "input: bug-create-input"; then test_pass; fi
fi

test_begin "credentialless-schema-for-unknown" "schema --for rejects an unknown command and a group"
run_bzr --config "$_NO_CONFIG" schema --for "bug nosuch"
if assert_exit_code 7 && assert_stderr_json '.error.type' input &&
    assert_stderr_json '.error.field' "--for" &&
    assert_stderr_contains "bzr schema --commands"; then
    run_bzr --config "$_NO_CONFIG" schema --for bug
    if assert_exit_code 7 && assert_stderr_contains "bug update"; then test_pass; fi
fi

test_begin "credentialless-schema-option-conflicts" "schema modes exclude each other"
run_bzr --config "$_NO_CONFIG" schema --commands --for "bug view"
if assert_exit_code 2; then
    run_bzr --config "$_NO_CONFIG" schema bug --commands
    if assert_exit_code 2; then
        run_bzr --config "$_NO_CONFIG" schema bug --for "bug view"
        if assert_exit_code 2; then test_pass; fi
    fi
fi
unset -f _check_command_schemas
unset _NO_CONFIG

_SCHEMA_MARKER=$(unique_name schema-links)
_SCHEMA_BUG_A=$(make_bug --marker "$_SCHEMA_MARKER" --product FuncTestProd --component Backend \
    --summary "schema link source" --description "schema links" --op-sys All --platform All)
_SCHEMA_BUG_B=$(make_bug --marker "$_SCHEMA_MARKER" --product FuncTestProd --component Backend \
    --summary "schema link target" --description "schema links" --op-sys All --platform All \
    --blocks "$_SCHEMA_BUG_A")

_check_link_server_schemas() {
    if [[ -z "$_SCHEMA_BUG_A" || -z "$_SCHEMA_BUG_B" ]]; then
        test_fail "the linked bugs were not created"
        return 1
    fi
    _check_read bug-link '.[]' '.[0].direction = "in"' \
        --server public bug links "$_SCHEMA_BUG_A" &&
        _check_read bug-link '.[]' '.[0].relation = "depends_on"' \
            --server public bug links "$_SCHEMA_BUG_B" &&
        _check_read server-info . 'del(.extensions)' \
            --server-url "$BZ_URL" --api rest server info &&
        _check_read server-info . '.version = null' \
            --server-url "$BZ_URL" --api xmlrpc server info || return 1
    if ! BZR_FUNC_REDHAT_MODE=server-capabilities redhat_shape_start "$BZ_PORT"; then
        test_fail "extension fixture did not become ready: $REDHAT_SHAPE_LOG"
        return 1
    fi
    if ! _check_read server-info . '.extensions.AlphaOrder.version = 1' \
        --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" server info; then
        redhat_shape_stop
        return 1
    fi
    if ! redhat_shape_stop; then
        test_fail "extension fixture did not stop: $REDHAT_SHAPE_LOG"
        return 1
    fi
}
test_begin "credentialless-link-server-schemas" "links and server info match their published schemas"
if _check_link_server_schemas; then test_pass; fi

# _check_events <events in order> <jq edit that must be rejected> <exit code> <bzr args...>
# Reads stderr as a consumer does: only the lines that are objects with `event`.
_check_events() {
    local expected="$1" edit="$2" code="$3"
    shift 3
    run_bzr_raw "$@"
    assert_exit_code "$code" || return 1
    jq -Rn '[inputs | fromjson? | select(type == "object" and has("event"))]' \
        "$BZR_STDERR" >"$_SCHEMA_RECORDS"
    if ! jq -e --arg expected "$expected" \
        '(map(.event) | join(",")) == $expected' "$_SCHEMA_RECORDS" >/dev/null; then
        test_fail "expected events $expected, got $(jq -c 'map(.event)' "$_SCHEMA_RECORDS")"
        return 1
    fi
    _check_schema_records progress-event '.[]' "$edit" "$_SCHEMA_RECORDS"
}

_check_public_progress_events() {
    _check_events page,page,page,done '.[0].n = 0' 0 \
        --server public --progress ndjson bug list --whiteboard "$_SCHEMA_MARKER" \
        --paginate --limit 1 &&
        _check_events truncated 'del(.[0].next_offset)' 0 \
            --server public --output ndjson bug list --whiteboard "$_SCHEMA_MARKER" --limit 1 &&
        _check_events error '.[0].event = "failed"' 3 \
            --server public --progress ndjson whoami
}
test_begin "credentialless-progress-event-schema" "public progress events match their published schema"
if _check_public_progress_events; then test_pass; fi

_check_progress_events() {
    local batch="$FUNC_CONFIG_DIR/progress-event-batch.json"
    printf '[{"id":%s,"priority":"High"},{"id":%s,"priority":"High"}]' \
        "$_SCHEMA_BUG_A" "$_SCHEMA_BUG_B" >"$batch"
    _check_events batch,batch,done 'del(.[0].failed)' 0 \
        --progress ndjson bug update --from-json "$batch" &&
        _check_events truncated '.[0].categories.reported = {}' 0 \
            --output ndjson bug my --created --cc --limit 1
}
test_begin "progress-event-schema" "batch and category events match their published schema"
if _check_progress_events; then test_pass; fi
unset -f _check_link_server_schemas _check_public_progress_events _check_progress_events
unset -f _check_events _check_read _check_schema_records
unset _SCHEMA_CHECK _SCHEMA_DOC _SCHEMA_RECORDS _SCHEMA_MARKER _SCHEMA_BUG_A _SCHEMA_BUG_B

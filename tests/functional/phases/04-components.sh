# 04-components
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 4: Components
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 4: Components ─────────────────────────────────────"

test_begin "component-create" "component create"
run_bzr component create --product FuncTestProd --name Backend --description "Backend component" --default-assignee "$ADMIN_EMAIL"
if [[ $BZR_EXIT -eq 0 ]]; then
    test_pass
elif grep -q "already" "$BZR_STDERR" 2>/dev/null; then
    test_pass # idempotent
else
    assert_success
fi

test_begin "component-update-requires-change" "component update requires a mutable field"
run_bzr_raw component update --product FuncTestProd --component Backend
if assert_exit_code 7 && assert_stderr_contains "no fields to update"; then
    test_pass
fi

test_begin "component-update-stock-refused" "component update refuses stock capability"
run_bzr_raw component update --product FuncTestProd --component Backend \
    --description "must not be sent"
if assert_exit_code 15 && assert_stderr_contains "does not implement the Bugzilla 'RedHat' extension"; then
    test_pass
fi

test_begin "component-list-product" "component list --product"
run_bzr component list --product FuncTestProd
if assert_success && assert_json_array_min_length '.' 1 &&
    assert_json_contains '[.[].name] | join(",")' "Backend"; then test_pass; fi

test_begin "component-view-product-component" "component view <product> <component>"
run_bzr component view FuncTestProd Backend
if assert_success && assert_json '.name' "Backend" &&
    assert_json '.default_assignee' "$ADMIN_EMAIL"; then test_pass; fi

test_begin "component-list-fields-projects-keys" "component list --fields projects keys"
run_bzr component list --product FuncTestProd --fields id,name
if assert_success && assert_json '.[0] | keys | length' 2 &&
    assert_json_exists '.[0].name'; then test_pass; fi

test_begin "component-view-fields-unknown-exits-7" "component view --fields unknown exits 7"
run_bzr component view FuncTestProd Backend --fields bogus_xyz
if assert_exit_code 7; then test_pass; fi

_CJSON_DIR=$(mktemp -d /tmp/bzr-func-component-json.XXXXXX)
_CJ_NAME=$(unique_name compjson)
write_json_fixture "$_CJSON_DIR/create.json" \
    "{\"product\":\"FuncTestProd\",\"name\":\"$_CJ_NAME\",\"description\":\"component json\",\"default_assignee\":\"$ADMIN_EMAIL\"}"

test_begin "component-create-from-json" "component create --from-json"
run_bzr component create --from-json "$_CJSON_DIR/create.json"
if assert_success; then
    run_bzr component view FuncTestProd "$_CJ_NAME"
    if assert_json '.name' "$_CJ_NAME"; then test_pass; fi
fi

write_json_fixture "$_CJSON_DIR/update.json" \
  '{"product":"FuncTestProd","component":"Backend","is_active":true}'

test_begin "component-update-json-public-dry-run" "JSON targets agree; CLI false wins"
run_bzr --server public --dry-run component update --from-json "$_CJSON_DIR/update.json" \
  --product FuncTestProd --component Backend --is-active false
if assert_success && assert_json '.product' "FuncTestProd" &&
  assert_json '.component' "Backend" &&
  assert_json '.changes == {description:null, default_assignee:null, is_active:false}' true; then
  test_pass
fi

test_begin "component-update-json-stdin-targets" "component JSON stdin permits mixed target sources"
run_bzr --server public --dry-run component update --from-json - --product FuncTestProd <<'JSON'
{"component":"Backend","description":"stdin description"}
JSON
if assert_success && assert_json '.product' "FuncTestProd" &&
  assert_json '.component' "Backend" &&
  assert_json '.changes == {
    description:"stdin description", default_assignee:null, is_active:null
  }' true; then
  test_pass
fi

test_begin "component-update-json-product-conflict" "component JSON product conflict exits 7"
run_bzr --server public --dry-run component update --from-json "$_CJSON_DIR/update.json" \
  --product Other
if assert_exit_code 7 && assert_stderr_contains "--product conflicts"; then test_pass; fi

test_begin "component-update-json-component-conflict" "component JSON component conflict exits 7"
run_bzr --server public --dry-run component update --from-json "$_CJSON_DIR/update.json" \
  --component Other
if assert_exit_code 7 && assert_stderr_contains "--component conflicts"; then test_pass; fi

test_begin "component-update-json-invalid-inputs" "component JSON rejects bad inputs"
_CJSON_INVALID_OK=1
for _CJSON_INPUT in \
  '{' '[]' 'null' \
  '{"product":"FuncTestProd","component":"Backend","is_active":false,"unknown":true}' \
  '{"product":"FuncTestProd","component":"Backend","is_active":"false"}' \
  '{"component":"Backend","is_active":false}' \
  '{"product":"FuncTestProd","is_active":false}' \
  '{"product":" ","component":"Backend","is_active":false}' \
  '{"product":"FuncTestProd","component":" ","is_active":false}' \
  '{"product":"FuncTestProd","component":"Backend"}'; do
  run_bzr --server public --dry-run component update --from-json - <<<"$_CJSON_INPUT"
  if ! assert_exit_code 7; then
    _CJSON_INVALID_OK=0
    break
  fi
done
if [[ $_CJSON_INVALID_OK == 1 ]]; then test_pass; fi

test_begin "component-update-json-stock-refused" "JSON update keeps stock refusal"
run_bzr_raw component update --from-json "$_CJSON_DIR/update.json"
if assert_exit_code 15 &&
  assert_stderr_contains "does not implement the Bugzilla 'RedHat' extension"; then
  test_pass
fi

rm -r "$_CJSON_DIR"
unset _CJSON_DIR _CJ_NAME _CJSON_INVALID_OK _CJSON_INPUT

echo ""

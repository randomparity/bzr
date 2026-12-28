# 14-queries
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 13.5: Saved Queries
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 13.5: Saved Queries ─────────────────────────────────"

# ── CRUD lifecycle ───────────────────────────────────────────────────

test_begin "query-save-list-kind" "query save (list kind)"
run_bzr query save prod-bugs --product FuncTestProd --status NEW --status CONFIRMED --limit 10
if assert_success && assert_json '.action' "saved"; then test_pass; fi

test_begin "query-save-search-kind" "query save (search kind)"
run_bzr query save search-bugs --search "Bug one" --limit 5
if assert_success && assert_json '.action' "saved"; then test_pass; fi

test_begin "query-save-multi-filter" "query save (multi-filter)"
run_bzr query save complex --product FuncTestProd --component Backend --priority Normal --severity normal --status NEW --status CONFIRMED --limit 20
if assert_success && assert_json '.action' "saved"; then test_pass; fi

test_begin "query-list" "query list"
run_bzr_raw query list
if assert_success && assert_stdout_contains "prod-bugs" && assert_stdout_contains "search-bugs" && assert_stdout_contains "complex"; then test_pass; fi

test_begin "query-show" "query show"
run_bzr query show complex
if assert_success && assert_json '.kind' "list" && assert_json '.product[0]' "FuncTestProd" && assert_json '.priority[0]' "Normal"; then test_pass; fi

test_begin "query-save-update-existing" "query save (update existing)"
run_bzr query save prod-bugs --product FuncTestProd --status NEW --limit 5
if assert_success && assert_json '.action' "updated"; then test_pass; fi

# ── Run queries against real Bugzilla ────────────────────────────────

test_begin "query-run-product-status-filter" "query run (product+status filter)"
run_bzr query run prod-bugs
if assert_success && assert_json_array_min_length '.' 1; then test_pass; fi

test_begin "query-run-quicksearch" "query run (quicksearch)"
run_bzr query run search-bugs
if assert_success && assert_json_array_min_length '.' 1; then test_pass; fi

test_begin "query-run-multi-filter-complex" "query run (multi-filter complex)"
run_bzr query run complex
if assert_success; then test_pass; fi

test_begin "query-run-with-limit-override" "query run with limit override"
run_bzr query run prod-bugs --limit 1
if assert_success && assert_json_array_length '.' 1; then test_pass; fi

test_begin "query-run-nonzero-offset" "query run honors a nonzero offset"
run_bzr query run prod-bugs --limit 1 --offset 0
if assert_success && assert_json_array_length '.' 1; then
    _Q_FIRST_ID=$(jq -r '.[0].id' "$BZR_STDOUT")
    run_bzr query run prod-bugs --limit 1 --offset 1
    if assert_success && assert_json_array_length '.' 1; then
        _Q_OFFSET_ID=$(jq -r '.[0].id' "$BZR_STDOUT")
        if [[ "$_Q_OFFSET_ID" != "$_Q_FIRST_ID" ]]; then
            test_pass
        else
            test_fail "nonzero offset returned the first query result again"
        fi
    fi
fi
unset _Q_FIRST_ID _Q_OFFSET_ID

test_begin "query-run-with-fields-override" "query run with fields override"
run_bzr query run prod-bugs --fields id,summary,status
if assert_success && assert_json_array_min_length '.' 1; then test_pass; fi

test_begin "query-run-count" "query run --count"
_QCOUNT_MARK=$(unique_name query-count)
make_bug --marker "$_QCOUNT_MARK" --product FuncTestProd --component Backend \
    --op-sys Linux --platform PC --description d --summary "query count 1" >/dev/null
make_bug --marker "$_QCOUNT_MARK" --product FuncTestProd --component Backend \
    --op-sys Linux --platform PC --description d --summary "query count 2" >/dev/null
run_bzr query save count-bugs --product FuncTestProd --whiteboard "$_QCOUNT_MARK" --limit 1
if assert_success && assert_json '.action' "saved"; then
    run_bzr query run count-bugs --count
    if assert_success && assert_count 2; then test_pass; fi
fi
# Clamp the checkout's disposable server and verify the ordinary single-page
# read really sees the cap before testing both complete scans.
query_search_cap() {
  with_runtime_environment "$(container_runtime)" exec -w /var/www/html/bugzilla \
    "$(bugzilla_container_name)" perl -I. -MBugzilla -MBugzilla::Config -e '
      print Bugzilla->params->{max_search_results};
      if (@ARGV) {
        Bugzilla->params->{max_search_results} = shift;
        Bugzilla::Config::write_params();
      }
    ' "$@"
}
_Q_ORIGINAL_CAP=$(query_search_cap)
[[ $_Q_ORIGINAL_CAP =~ ^[0-9]+$ ]]
trap 'query_search_cap "$_Q_ORIGINAL_CAP" >/dev/null; phase_cleanup' EXIT
query_search_cap 1 >/dev/null
test_begin "query-snapshot-cap" "server returns only one row for a larger request"
run_bzr query run count-bugs --limit 100
if assert_success && assert_json_array_length '.' 1; then test_pass; fi

_Q_BASE="$FUNC_CONFIG_DIR/baseline.json"
_Q_PUBLIC="$FUNC_CONFIG_DIR/public.json"
test_begin "query-snapshot" "snapshot reads beyond a saved limit"
run_bzr --api xmlrpc query snapshot count-bugs "$_Q_BASE"
if assert_success && assert_count 2; then test_pass; fi

test_begin "credentialless-query-snapshot" "public snapshot reads every visible match"
run_bzr --server public --api rest query snapshot count-bugs "$_Q_PUBLIC"
if assert_success && assert_count 2; then test_pass; fi

set_query_departure() {
  if [[ $BZ_VERSION == bz53 ]]; then
    # Bugzilla 5.3 double-encodes literal UTF-8 on write. Seed the history with a JSON escape.
    if ! curl --disable --noproxy '*' --max-time 30 -fsS -X PUT \
      -H "X-BUGZILLA-API-KEY: $API_KEY" -H 'Content-Type: application/json' \
      --data-binary '{"whiteboard":"caf\u00e9"}' "$BZ_URL/rest/bug/$_Q_LEFT" \
      >"$BZR_STDOUT" 2>"$BZR_STDERR"; then
      test_fail "could not update the whiteboard for bug $_Q_LEFT"
      return 1
    fi
    assert_json '.bugs[0].id' "$_Q_LEFT"
  else
    run_bzr bug update "$_Q_LEFT" --whiteboard "café"
    assert_success
  fi
}

test_begin "query-compare" "report exact arrivals, departures and a comment-only change"
if [[ -s $_Q_BASE ]]; then
  _Q_LEFT=$(jq -r '.bugs[0].id' "$_Q_BASE")
  _Q_EDIT=$(jq -r '.bugs[1].id' "$_Q_BASE")
  _Q_TIME=$(jq -r '.bugs[1].last_change_time' "$_Q_BASE")
  _Q_NEW=$(make_bug --marker "$_QCOUNT_MARK" --product FuncTestProd --component Backend \
    --op-sys Linux --platform PC --description d --summary "query new match")
  # The departure edit must be newer than the snapshot's one-second timestamp.
  sleep 1
  if set_query_departure; then
    run_bzr comment add "$_Q_EDIT" --body "Only a comment"
    if assert_success && wait_for_changed "$_Q_EDIT" "$_Q_TIME"; then
      _Q_AFTER=$(jq -r '.last_change_time' "$BZR_STDOUT")
      run_bzr query compare count-bugs "$_Q_BASE"
      if assert_success && assert_json ". == {entered:[$_Q_NEW],left:[$_Q_LEFT],
          changed:[{id:$_Q_EDIT,before:\"$_Q_TIME\",after:\"$_Q_AFTER\"}]}" true; then test_pass; fi
    else
      test_fail "expected a new timestamp after the comment"
    fi
  fi
else
  test_fail "missing snapshot"
fi

test_begin "credentialless-query-compare" "public comparison sees all three groups"
run_bzr --server public --api rest query compare count-bugs "$_Q_PUBLIC"
if assert_success && assert_json '[.entered, .left, .changed] | map(length) == [1,1,1]' true; then
  test_pass
fi

assert_query_departure() {
  assert_success || return 1
  if ! jq -e --argjson id "$_Q_LEFT" --arg marker "$_QCOUNT_MARK" '
    .departure_limit_reached == false and (.departures | length) == 1 and
    (.departures[0] | .id == $id and .outcome == "visible" and
      .current.product == "FuncTestProd" and (.current.status | length) > 0 and
      any(.history.recorded[]; (.who | length) > 0 and (.when | length) > 0 and
        any(.changes[]; .removed == $marker and .added == "café")))' "$BZR_STDOUT"; then
    test_fail "expected the current bug and recorded whiteboard edit"
    return 1
  fi
}

test_begin "query-explain-left" "show recorded changes for a departed bug"
run_bzr --api rest query compare count-bugs "$_Q_BASE" --explain-left
if assert_query_departure; then test_pass; fi

test_begin "credentialless-query-explain-left" "explain a public departure"
run_bzr --server public --api rest query compare count-bugs "$_Q_PUBLIC" --explain-left
if assert_query_departure; then test_pass; fi

test_begin "query-compare-incomplete" "refuse an incomplete file with no comparison"
write_json_fixture "$_Q_BASE.bad" '{"version":1,"complete":false}'
run_bzr query compare count-bugs "$_Q_BASE.bad"
if assert_exit_code 7 && assert_stdout_empty; then test_pass; fi

query_search_cap "$_Q_ORIGINAL_CAP" >/dev/null
trap phase_cleanup EXIT

# The restricted account joined the group for RESTRICTED_BUG in phase 08e.
# Use a different group to deny both readers access to the departed bug.
test_begin "query-restrict-departure" "restrict the bug after saving the snapshot"
if [[ -n ${_Q_LEFT:-} ]]; then
  run_bzr bug update "$_Q_LEFT" --groups-add functest-grp
  if assert_success; then test_pass; fi
else
  test_fail "missing departed bug"
fi

assert_query_denial() {
  local args=(--server "$1" --api rest query compare count-bugs "$_Q_BASE" --explain-left)
  run_bzr_raw --output table "${args[@]}"
  assert_success && assert_stdout_contains '^  Bugzilla denied access to this bug\.$' || return 1
  run_bzr "${args[@]}"
  assert_success && assert_json ".departures == [{id:$_Q_LEFT,outcome:\"inaccessible\"}]" true
}

test_begin "credentialless-query-denial" "report a denial to an anonymous reader"
if assert_query_denial public; then test_pass; fi

test_begin "query-denial" "report a denial to a verified account"
if assert_query_denial restricted; then test_pass; fi

unset _Q_BASE _Q_PUBLIC _Q_ORIGINAL_CAP _Q_LEFT _Q_EDIT _Q_TIME _Q_AFTER _Q_NEW

test_begin "query-run-truncation-metadata" "saved query exposes structured continuation"
run_bzr query save count-bugs \
    --from-url "$BZ_URL/buglist.cgi?product=FuncTestProd&status_whiteboard=$_QCOUNT_MARK&offset=1" \
    --limit 1
if assert_success; then
    run_bzr query run count-bugs --limit 1 --offset 0
    if assert_success && assert_raw_json '.meta.truncated' true &&
        assert_raw_json '.meta.offset' 0 && assert_raw_json '.meta.next_offset' 1 &&
        assert_stderr_contains 'Showing first 1 result(s)' &&
        assert_stderr_contains 'remove --offset and any saved or URL offset' &&
        assert_stderr_contains '--offset 1 for the next page'; then test_pass; fi
fi
run_bzr query save count-bugs --product FuncTestProd --whiteboard "$_QCOUNT_MARK" --limit 1
[[ "$BZR_EXIT" -eq 0 ]] || test_fail "query offset fixture restore failed"

test_begin "query-run-public-complete-metadata" "credentialless query pagination reports complete"
run_bzr --server public query run count-bugs --limit 1 --paginate
if assert_success && assert_json_array_length '.' 2 &&
    assert_raw_json '.meta.truncated' false && assert_raw_json '.meta | has("next_offset")' false; then test_pass; fi

unset _QCOUNT_MARK

test_begin "query-update-from-url" "query update --from-url"
_Q_URL="${BZ_URL}/buglist.cgi?product=FuncTestProd&component=Backend&bug_status=NEW&query_format=advanced"
run_bzr query update complex --from-url "$_Q_URL" --limit 2
if assert_success; then
    run_bzr query show complex
    if assert_json '.product[0]' "FuncTestProd" &&
        assert_json '.component[0]' "Backend" &&
        assert_json '.limit' "2"; then test_pass; fi
fi
unset _Q_URL

test_begin "weekly-status-query-collection-shape" "weekly-status query collection shape"
_Q_WEEKLY_URL="${BZ_URL}/buglist.cgi?product=FuncTestProd&query_format=advanced"
run_bzr query save weekly-status-fixture --from-url "$_Q_WEEKLY_URL"
if assert_success; then
    run_bzr query run weekly-status-fixture \
        --fields id,summary,status,resolution,assigned_to,priority,severity,target_milestone,deadline,last_change_time,whiteboard,blocks,depends_on \
        --paginate
    if assert_success && assert_json_array_min_length '.' 1 &&
        assert_json '.[0] | has("id")' "true" &&
        assert_json '.[0] | has("last_change_time")' "true" &&
        assert_json '.[0] | has("blocks")' "true" &&
        assert_json '.[0] | has("depends_on")' "true"; then
        run_bzr bug history "$BUG1"
        if assert_success && assert_json_array_min_length '.' 1 &&
            assert_json '.[0] | has("field")' "true" &&
            assert_json '.[0] | has("when")' "true"; then test_pass; fi
    fi
fi
unset _Q_WEEKLY_URL

# ── Cleanup and error handling ───────────────────────────────────────

test_begin "query-delete" "query delete"
run_bzr query delete search-bugs
if assert_success && assert_json '.action' "deleted"; then test_pass; fi

test_begin "query-show-deleted-expect-failure" "query show (deleted, expect failure)"
run_bzr query show search-bugs
if assert_failure; then test_pass; fi

test_begin "query-run-deleted-expect-failure" "query run (deleted, expect failure)"
run_bzr query run search-bugs
if assert_failure; then test_pass; fi

test_begin "query-save-empty-expect-failure" "query save (empty, expect failure)"
run_bzr query save empty-q
if assert_failure; then test_pass; fi

test_begin "query-delete-remaining" "query delete remaining"
run_bzr query delete prod-bugs
if assert_success; then
    run_bzr query delete count-bugs
    if assert_success; then
        run_bzr query delete complex
        if assert_success; then test_pass; fi
    fi
fi
run_bzr query delete weekly-status-fixture
[[ "$BZR_EXIT" -eq 0 ]] || test_fail "weekly-status fixture query cleanup failed"

echo ""

_parser_query_dates() {
  local action mode value created changed
  for mode in --search --from-url; do
    value='Bug one'
    [[ $mode != --from-url ]] || value="$BZ_URL/buglist.cgi?product=FuncTestProd"
    for action in save update; do
      created=2020-01-01
      changed=2021-01-01
      if [[ $action == update ]]; then
        created=2022-01-01
        changed=2023-01-01
      fi
      run_bzr query "$action" parser-dates "$mode" "$value" \
        --created-since "$created" --changed-since "$changed"
      assert_success || return 1
      run_bzr query show parser-dates
      assert_success && assert_json '.creation_time' "${created}T00:00:00Z" &&
        assert_json '.last_change_time' "${changed}T00:00:00Z" || return 1
    done
  done
  run_bzr query delete parser-dates
  assert_success
}
test_begin "parser-query-dates-remain-modifiers" "search and URL modes retain date modifiers on save and update"
if _parser_query_dates; then test_pass; fi
unset -f _parser_query_dates

_parser_query_server_selection() {
  local config="$FUNC_CONFIG_DIR/parser-server.toml"
  run_bzr --config "$config" config set-server selected --url "$BZ_URL"
  assert_success || return 1
  run_bzr --config "$config" query save parser-server --from-url "$BZ_URL/buglist.cgi?product=FuncTestProd" --limit 1
  assert_success || return 1
  run_bzr --config "$config" config set-server wrong --url http://127.0.0.1:1
  assert_success || return 1
  run_bzr --config "$config" config set-default wrong
  assert_success || return 1
  run_bzr --config "$config" query run parser-server
  assert_success && assert_json_array_length '.' 1 || return 1
  run_bzr --config "$config" --server missing query run parser-server
  assert_exit_code 3 && assert_stderr_contains 'missing' || return 1
  run_bzr --config "$config" query run parser-server --server missing
  assert_exit_code 3 && assert_stderr_contains 'missing' || return 1
  run_bzr --config "$config" query run parser-server --server selected
  assert_success && assert_json_array_length '.' 1
}
test_begin "parser-query-global-server-and-fallback" "query run honors global selection over saved server and saved server over default"
if _parser_query_server_selection; then test_pass; fi
unset -f _parser_query_server_selection

_check_query_mutation_results() {
    local format config operation
    for format in json ndjson; do
        config="$FUNC_CONFIG_DIR/query-marker-$format.toml"
        for operation in saved updated deleted; do
            case "$operation" in
            saved)
                run_bzr_raw --config "$config" --output "$format" \
                    query save marker-contract --product FuncTestProd
                ;;
            updated)
                run_bzr_raw --config "$config" --output "$format" \
                    query update marker-contract --limit 2
                ;;
            deleted)
                run_bzr_raw --config "$config" --output "$format" \
                    query delete marker-contract
                ;;
            esac
            assert_success || return 1
            assert_json '.resource' query || return 1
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
test_begin "query-mutation-results-credentialless" "credentialless query result formats"
if _check_query_mutation_results; then test_pass; fi
unset -f _check_query_mutation_results

_query_override_fixtures() {
  _Q_OVERRIDE_MARK=$(unique_name query-override)
  _Q_OVERRIDE_TAG=$(unique_name query-tag)
  _Q_OVERRIDE_CONFIRMED=$(make_bug --marker "$_Q_OVERRIDE_MARK" --product FuncTestProd \
    --component Backend --summary "queryoverridekeep confirmed" --description d \
    --op-sys Linux --platform PC --priority Normal --severity normal --assignee "$ADMIN_EMAIL")
  _Q_OVERRIDE_KEEP=$(make_bug --marker "$_Q_OVERRIDE_MARK" --product FuncTestProd \
    --component Backend --summary "queryoverridekeep in progress" --description d \
    --op-sys Linux --platform PC --priority Normal --severity normal --assignee "$ADMIN_EMAIL")
  _Q_OVERRIDE_OTHER=$(make_bug --marker "$_Q_OVERRIDE_MARK" --product FuncTestProd \
    --component Backend --summary "queryoverridediscard in progress" --description d \
    --op-sys Linux --platform PC --priority Normal --severity normal --assignee "$ADMIN_EMAIL")
  [[ -n "$_Q_OVERRIDE_CONFIRMED" && -n "$_Q_OVERRIDE_KEEP" && -n "$_Q_OVERRIDE_OTHER" ]] || return 1
  run_bzr bug update "$_Q_OVERRIDE_CONFIRMED" --status CONFIRMED
  assert_success || return 1
  run_bzr bug update "$_Q_OVERRIDE_KEEP" "$_Q_OVERRIDE_OTHER" --status IN_PROGRESS
  assert_success || return 1
  run_bzr bug tag "$_Q_OVERRIDE_KEEP" --add "$_Q_OVERRIDE_TAG"
  assert_success
}
test_begin "query-run-shared-override-fixtures" "query override fixtures"
if _query_override_fixtures; then test_pass; fi
unset -f _query_override_fixtures

_query_override_lists() {
  run_bzr query save "$_Q_OVERRIDE_MARK-list" --product FuncTestProd --component Backend \
    --whiteboard "$_Q_OVERRIDE_MARK" --status CONFIRMED --fields id,summary,status \
    --exclude-fields priority
  assert_success || return 1
  run_bzr query show "$_Q_OVERRIDE_MARK-list"
  assert_success || return 1
  cp "$BZR_STDOUT" "$FUNC_CONFIG_DIR/query-override-before.json"
  run_bzr query run "$_Q_OVERRIDE_MARK-list" --status IN_PROGRESS --status RESOLVED \
    --fields id,summary --exclude-fields status
  assert_success && assert_json_array_length '.' 2 &&
    assert_json '.[0].id' "$_Q_OVERRIDE_KEEP" && assert_json '.[1].id' "$_Q_OVERRIDE_OTHER" &&
    assert_json '.[0] | (keys | sort) == ["id","summary"]' true
}
test_begin "query-run-shared-override-lists" "replace lists and retain omitted filters"
if _query_override_lists; then test_pass; fi
unset -f _query_override_lists

_query_override_actors_tags() {
  run_bzr query save "$_Q_OVERRIDE_MARK-actors" --product FuncTestProd \
    --whiteboard "$_Q_OVERRIDE_MARK" --assignee nobody --creator nobody --tag missing
  assert_success || return 1
  run_bzr query run "$_Q_OVERRIDE_MARK-actors" --product FuncTestProd --component Backend \
    --priority Normal --severity normal --assignee "$ADMIN_EMAIL" --creator "$ADMIN_EMAIL" \
    --tag missing --tag "$_Q_OVERRIDE_TAG" --fields id
  assert_success && assert_json_array_length '.' 1 && assert_json '.[0].id' "$_Q_OVERRIDE_KEEP"
}
test_begin "query-run-shared-override-actors-tags" "replace actors and personal tags"
if _query_override_actors_tags; then test_pass; fi
unset -f _query_override_actors_tags

_query_override_search() {
  run_bzr query save "$_Q_OVERRIDE_MARK-search" --search queryoverridekeep
  assert_success || return 1
  run_bzr query run "$_Q_OVERRIDE_MARK-search" --product FuncTestProd \
    --whiteboard "$_Q_OVERRIDE_MARK" --status IN_PROGRESS --fields id
  assert_success && assert_json_array_length '.' 1 && assert_json '.[0].id' "$_Q_OVERRIDE_KEEP"
}
test_begin "query-run-shared-override-search" "preserve saved free text"
if _query_override_search; then test_pass; fi
unset -f _query_override_search

_Q_OVERRIDE_URL="$BZ_URL/buglist.cgi?product=FuncTestProd&bug_status=CONFIRMED&status=CONFIRMED"
_Q_OVERRIDE_URL="${_Q_OVERRIDE_URL}&short_desc=queryoverridekeep&short_desc_type=substring"
_query_override_url() {
  run_bzr query save "$_Q_OVERRIDE_MARK-url" --from-url "$_Q_OVERRIDE_URL"
  assert_success || return 1
  run_bzr query run "$_Q_OVERRIDE_MARK-url" --whiteboard "$_Q_OVERRIDE_MARK" \
    --status IN_PROGRESS --fields id
  assert_success && assert_json_array_length '.' 1 && assert_json '.[0].id' "$_Q_OVERRIDE_KEEP"
}
test_begin "query-run-shared-override-url" "replace URL aliases, retain other filters"
if _query_override_url; then test_pass; fi
unset -f _query_override_url

_query_override_public() {
  local config="$FUNC_CONFIG_DIR/query-override-public.toml"
  run_bzr --config "$config" config set-server public --url "$BZ_URL"
  assert_success || return 1
  run_bzr --config "$config" query save anonymous --from-url "$_Q_OVERRIDE_URL"
  assert_success || return 1
  run_bzr --config "$config" query run anonymous --whiteboard "$_Q_OVERRIDE_MARK" \
    --status IN_PROGRESS --fields id
  assert_success && assert_json_array_length '.' 1 && assert_json '.[0].id' "$_Q_OVERRIDE_KEEP"
}
test_begin "query-run-shared-override-credentialless" "credentialless filter overrides"
if _query_override_public; then test_pass; fi
unset -f _query_override_public

test_begin "query-run-shared-override-preserves-saved" "leave saved query unchanged"
run_bzr query show "$_Q_OVERRIDE_MARK-list"
if assert_success && assert_stdout_equals_file "$FUNC_CONFIG_DIR/query-override-before.json"; then
  test_pass
fi

unset _Q_OVERRIDE_MARK _Q_OVERRIDE_TAG _Q_OVERRIDE_CONFIRMED _Q_OVERRIDE_KEEP \
  _Q_OVERRIDE_OTHER _Q_OVERRIDE_URL

# ── Field selection (issue #1468), without a server or credentials ────
_QUER_FIELDS_CONFIG="$FUNC_CONFIG_DIR/query-fields.toml"
cat >"$_QUER_FIELDS_CONFIG" <<'TOML'
[queries.product]
product = ["Fedora"]
fields = "id,summary"
[queries.other]
quicksearch = "crash"
TOML

test_begin "credentialless-query-list-fields" "query list selects fields inside each entry and keeps the names"
run_bzr_raw --json --config "$_QUER_FIELDS_CONFIG" query list --fields kind,product
if assert_success && assert_json '. == {"product":{"kind":"list","product":["Fedora"]},"other":{"kind":"search"}}' 'true'; then
    run_bzr_raw --output ndjson --config "$_QUER_FIELDS_CONFIG" query list --fields kind,product
    if assert_success && assert_ndjson_line_count 1 &&
        assert_json '. == {"product":{"kind":"list","product":["Fedora"]},"other":{"kind":"search"}}' 'true'; then test_pass; fi
fi

test_begin "credentialless-query-list-fields-empty" "query list selects fields of no entries"
run_bzr_raw --json --config "$FUNC_CONFIG_DIR/query-fields-none.toml" query list --fields kind,product
if assert_success && assert_json '. == {}' 'true'; then test_pass; fi

test_begin "credentialless-query-show-fields" "query show selects fields, name included"
run_bzr_raw --json --config "$_QUER_FIELDS_CONFIG" query show product --fields name,fields
if assert_success && assert_json '. == {"name":"product","fields":"id,summary"}' 'true'; then
    run_bzr_raw --output ndjson --config "$_QUER_FIELDS_CONFIG" query show product --exclude-fields name
    if assert_success && assert_ndjson_line_count 1 && assert_json 'has("name")' 'false' &&
        assert_json 'has("product")' 'true'; then test_pass; fi
fi

test_begin "credentialless-query-fields-rejected" "query reads reject unknown and empty selections"
run_bzr_raw --json --config "$_QUER_FIELDS_CONFIG" query list --fields name
if assert_exit_code 7 && assert_stderr_json '.error.field' "--fields" && assert_stdout_empty; then
    run_bzr_raw --json --config "$_QUER_FIELDS_CONFIG" query show product --exclude-fields bogus
    if assert_exit_code 7 && assert_stderr_json '.error.field' "--exclude-fields"; then
        run_bzr_raw --json --config "$_QUER_FIELDS_CONFIG" query list \
            --fields product --exclude-fields product
        if assert_exit_code 7 && assert_stdout_empty; then
            run_bzr_raw --json --config "$_QUER_FIELDS_CONFIG" query show product \
                --fields product --exclude-fields product
            if assert_exit_code 7 && assert_stdout_empty; then test_pass; fi
        fi
    fi
fi

test_begin "credentialless-query-fields-table-warning" "query table output ignores --fields with a warning"
run_bzr_raw --output table --config "$_QUER_FIELDS_CONFIG" query list --fields product
if assert_success && assert_stdout_contains "kind=search" && assert_stderr_contains "--fields"; then
    run_bzr_raw --output table --config "$_QUER_FIELDS_CONFIG" query show product --fields name
    if assert_success && assert_stdout_contains "Fedora" &&
        assert_stderr_contains "--fields"; then test_pass; fi
fi
unset _QUER_FIELDS_CONFIG

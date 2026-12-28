# 08-bugs
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants and shared fixture inputs).
# shellcheck shell=bash

BUG_DUP_SOURCE=''
BUG_DUP_TARGET=''

# ══════════════════════════════════════════════════════════════════════
# Phase 8: Bugs
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 8: Bugs ───────────────────────────────────────────"

_QS_MARKER="qs$$x${RANDOM}"
_QS_EARLIER=""
test_begin "bug-quicksearch-earlier-unrelated" "create an unrelated bug before quicksearch targets"
run_bzr --api rest bug create --product FuncTestProd --component Backend \
    --summary "Earlier unrelated bug" --description "Quicksearch negative fixture" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then
    _QS_EARLIER=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-create-bug-one" "bug create (bug one)"
run_bzr bug create --product FuncTestProd --component Backend --summary "Bug one" --description "Description of bug one" --priority Normal --severity normal --op-sys Linux --platform PC
if assert_success && assert_json_exists '.id'; then
    BUG1=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-create-bug-two" "bug create (bug two)"
run_bzr bug create --product FuncTestProd --component Backend \
    --summary "Bug two searchable $_QS_MARKER" --description "Description of bug two" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then
    BUG2=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-quicksearch-exact-and-empty" "quicksearch preserves REST results in every API mode"
if [[ -n "$BUG1" && -n "$BUG2" && -n "$_QS_EARLIER" ]]; then
    _QS_OK=1
    if [[ $_QS_EARLIER -ge $BUG1 ]]; then
        test_fail "unrelated fixture must precede the target"
        _QS_OK=0
    fi
    for _QS_API in rest xmlrpc hybrid; do
        for _QS_SERVER in test public; do
            for _QS_QUERY in "$BUG2" "$_QS_MARKER" "summary:$_QS_MARKER" \
                "$BZ_URL/buglist.cgi?quicksearch=$_QS_MARKER"; do
                if [[ $_QS_QUERY == "$BZ_URL/"* ]]; then
                    _QS_ARGS=(--from-url "$_QS_QUERY")
                else
                    _QS_ARGS=("$_QS_QUERY")
                fi
                run_bzr -vv --api "$_QS_API" --server "$_QS_SERVER" bug search \
                    "${_QS_ARGS[@]}" --fields id
                if ! { assert_success && assert_json "map(.id) == [$BUG2]" true; }; then
                    _QS_OK=0
                fi
                if ! observe_bzr_transport || [[ $BZR_TRANSPORT != REST ]]; then
                    test_fail "quicksearch transport was not REST ($_QS_API, $_QS_SERVER)"
                    _QS_OK=0
                fi
                if [[ $_QS_API == xmlrpc ]]; then
                    if ! assert_stderr_contains "quicksearch requires REST API"; then _QS_OK=0; fi
                elif ! assert_stderr_not_contains "quicksearch requires REST API"; then _QS_OK=0; fi
            done
            run_bzr --api "$_QS_API" --server "$_QS_SERVER" bug search \
                "${_QS_MARKER}missing" --fields id
            if ! { assert_success && assert_json '.' '[]'; }; then _QS_OK=0; fi
            run_bzr --api "$_QS_API" --server "$_QS_SERVER" bug search "" --fields id
            if ! { assert_exit_code 4 && assert_stderr_json '.error.api_code' 1000; }; then
                _QS_OK=0
            fi
            run_bzr --api "$_QS_API" --server "$_QS_SERVER" bug search "$BUG1,$BUG2" \
                --fields id --limit 1 --offset 1
            if ! { assert_success && assert_json "map(.id) == [$BUG2]" true; }; then _QS_OK=0; fi
            run_bzr --api "$_QS_API" --server "$_QS_SERVER" bug search "$BUG1,$BUG2" \
                --fields id --limit 1 --paginate
            if ! { assert_success && assert_json "map(.id) == [$BUG1,$BUG2]" true; }; then
                _QS_OK=0
            fi
            if [[ $_QS_API == xmlrpc ]]; then
                if [[ $(grep -c 'quicksearch requires REST API' "$BZR_STDERR") != 1 ]]; then
                    test_fail "paginated quicksearch must warn exactly once"
                    _QS_OK=0
                fi
            fi
        done
    done
    if [[ $_QS_OK -eq 1 ]]; then test_pass; fi
else test_skip "quicksearch fixtures unavailable"; fi
test_begin "bug-quicksearch-open-default-and-all" "quicksearch defaults to open and ALL includes closed"
if [[ -n "$_QS_EARLIER" ]]; then
    _QS_CLOSED="${_QS_MARKER}closed"
    run_bzr --api rest bug update "$_QS_EARLIER" --summary "$_QS_CLOSED" \
        --status RESOLVED --resolution FIXED
    if assert_success; then
        _QS_OK=1
        for _QS_API in rest xmlrpc hybrid; do
            for _QS_SERVER in test public; do
                run_bzr --api "$_QS_API" --server "$_QS_SERVER" bug search "$_QS_CLOSED" \
                    --fields id
                if ! { assert_success && assert_json '.' '[]'; }; then _QS_OK=0; fi
                run_bzr --api "$_QS_API" --server "$_QS_SERVER" bug search "ALL $_QS_CLOSED" \
                    --fields id
                if ! { assert_success && assert_json "map(.id) == [$_QS_EARLIER]" true; }; then
                    _QS_OK=0
                fi
            done
        done
        if [[ $_QS_OK -eq 1 ]]; then test_pass; fi
    fi
else test_skip "no unrelated fixture"; fi
unset _QS_API _QS_SERVER _QS_QUERY _QS_ARGS _QS_OK _QS_EARLIER _QS_MARKER _QS_CLOSED

test_begin "bug-list-assignee-substring-positive" "bug list assignee substring includes its match"
if [[ -n "$BUG1" ]]; then
    run_bzr bug list --id "$BUG1" --assignee admin
    if assert_success && assert_json "[.[] | select(.id == $BUG1)] | length" "1"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-list-assignee-substring-negated-complement" "bug list negated assignee substring excludes its match"
if [[ -n "$BUG1" ]]; then
    run_bzr bug list --id "$BUG1" --assignee '!admin'
    if assert_success && assert_json "[.[] | select(.id == $BUG1)] | length" "0"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-create-platform" "bug create canonical --platform"
run_bzr bug create --product FuncTestProd --component Backend \
    --summary "Deprecated platform alias" --description "Alias transition coverage" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then test_pass; fi

test_begin "bug-create-duplicate-target" "bug create (duplicate target)"
run_bzr bug create --product FuncTestProd --component Backend \
    --summary "Duplicate target" --description "Duplicate target description" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then
    BUG_DUP_TARGET=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

_DUP_MARKER="duplicatebridge$$x${RANDOM}"
test_begin "bug-create-duplicate-source" "bug create (duplicate source)"
run_bzr bug create --product TestProduct --component TestComponent \
    --summary "$_DUP_MARKER" --description "Duplicate source description" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then
    BUG_DUP_SOURCE=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-update-dupe-of" "bug update --dupe-of"
if [[ -n "$BUG_DUP_SOURCE" ]] && [[ -n "$BUG_DUP_TARGET" ]]; then
    run_bzr bug update "$BUG_DUP_SOURCE" --dupe-of "$BUG_DUP_TARGET"
    if assert_success; then test_pass; fi
else test_skip "no duplicate source/target"; fi

test_begin "bug-view-verifies-duplicate-transition" "bug view verifies duplicate transition"
if [[ -n "$BUG_DUP_SOURCE" ]] && [[ -n "$BUG_DUP_TARGET" ]]; then
    run_bzr bug view "$BUG_DUP_SOURCE" --json
    if assert_success &&
        assert_json '.status' "RESOLVED" &&
        assert_json '.resolution' "DUPLICATE" &&
        assert_json '.dupe_of' "$BUG_DUP_TARGET"; then
        test_pass
    fi
else test_skip "no duplicate source/target"; fi

test_begin "bug-possible-duplicates-original" "find original across products by summary and ID"
if [[ -n "$BUG_DUP_SOURCE" && -n "$BUG_DUP_TARGET" ]]; then
  run_bzr bug view "$BUG_DUP_TARGET"
  if assert_success && assert_json_exists '.status'; then
    _DUP_STATUS=$(jq -r .status "$BZR_STDOUT")
    _DUP_OK=1
    for _DUP_SERVER in test public; do
      for _DUP_INPUT in summary id; do
        if [[ $_DUP_INPUT == summary ]]; then
          _DUP_ARGS=(--summary "$_DUP_MARKER")
        else
          _DUP_ARGS=(--id "$BUG_DUP_SOURCE")
        fi
        run_bzr --server "$_DUP_SERVER" --api rest bug possible-duplicates \
          "${_DUP_ARGS[@]}" --product TestProduct
        if ! {
          assert_success &&
            assert_json "any(.[]; .id == $BUG_DUP_TARGET and .summary == \"Duplicate target\" and
              .status == \"$_DUP_STATUS\" and .resolution == \"\")" true &&
            assert_json "all(.[]; .id != $BUG_DUP_SOURCE)" true
        }; then
          _DUP_OK=0
        fi
      done
    done
    if [[ $_DUP_OK == 1 ]]; then test_pass; fi
  fi
else
  test_fail "missing duplicate fixture"
fi

test_begin "bug-possible-duplicates-exclude-self" "exclude the matching source bug"
run_bzr --server public --api xmlrpc bug possible-duplicates --id "$BUG_DUP_TARGET"
if assert_success && assert_json "all(.[]; .id != $BUG_DUP_TARGET)" true; then test_pass; fi

test_begin "bug-possible-duplicates-no-match" "only search matches in the selected product"
run_bzr --api hybrid bug possible-duplicates --summary "$_DUP_MARKER" --product FuncTestProd
if assert_success && assert_json '.' '[]'; then test_pass; fi

test_begin "bug-possible-duplicates-too-short" "distinguish an unsearchable summary"
run_bzr --server public bug possible-duplicates --summary 'ab xy!'
if assert_exit_code 7 && assert_stderr_contains 'not searchable'; then test_pass; fi

test_begin "bug-possible-duplicates-schema" "publish candidate fields"
run_bzr_raw schema duplicate-candidate
if assert_success &&
  assert_json '.required | sort | join(",")' 'id,resolution,status,summary'; then test_pass; fi
test_begin "bug-view" "bug view"
if [[ -n "$BUG1" ]]; then
    run_bzr bug view "$BUG1"
    if assert_success &&
        assert_json '.summary' "Bug one" &&
        assert_json '.platform' "PC" &&
        assert_json '.rep_platform' "null"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-view-help-matches-output" "bug view --help matches view_single output"
run_bzr bug view --help
if assert_success &&
    assert_stdout_contains "assignee, priority, depends-on, and blocks" &&
    assert_stdout_not_contains "CC list" &&
    assert_stdout_contains "bzr comment list <id>" &&
    assert_stdout_not_contains "recent comments"; then
    test_pass
fi

test_begin "bug-update-platform-round-trip" "bug update --platform round-trip"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --platform All
    if assert_success; then
        run_bzr bug view "$BUG1"
        if assert_success && assert_json '.platform' "All"; then test_pass; fi
    fi
else test_skip "no BUG1"; fi

test_begin "credentialless-named-bug-view" "credentialless named bug view"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --json --server public bug view "$BUG1"
    if assert_success && assert_json '.summary' "Bug one"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "inline-credentialless-bug-list" "inline credentialless bug list"
run_bzr_raw --json --server-url "$BZ_URL" bug list --product FuncTestProd --limit 1
if assert_success && assert_json_array_min_length '.' 1; then test_pass; fi

test_begin "stateless-inline-from-url-search" "stateless inline from-url search"
if [[ -n "$BUG1" ]]; then
    _INLINE_SEARCH_CONFIG="$FUNC_CONFIG_DIR/inline-search-empty.toml"
    run_bzr_raw --json --config "$_INLINE_SEARCH_CONFIG" --server-url "$BZ_URL" \
        bug search --from-url "${BZ_URL}/buglist.cgi?bug_id=${BUG1}"
    if assert_success && assert_json_array_min_length '.' 1 &&
        assert_stderr_not_contains "does not match inline server hostname"; then
        test_pass
    fi
    unset _INLINE_SEARCH_CONFIG
else
    test_skip "no BUG1"
fi

test_begin "stateless-inline-from-url-mismatch-guidance" "stateless inline from-url mismatch guidance"
if [[ -n "$BUG1" ]]; then
    _INLINE_SEARCH_CONFIG="$FUNC_CONFIG_DIR/inline-search-empty.toml"
    run_bzr_raw --json --config "$_INLINE_SEARCH_CONFIG" --server-url "$BZ_URL" \
        bug search --from-url "http://localhost:${BZ_PORT}/buglist.cgi?bug_id=${BUG1}"
    if assert_success && assert_json_array_min_length '.' 1 &&
        assert_stderr_contains "URL hostname 'localhost'" &&
        assert_stderr_contains "inline server hostname '127.0.0.1'" &&
        assert_stderr_contains "using inline server"; then
        test_pass
    fi
    unset _INLINE_SEARCH_CONFIG
else
    test_skip "no BUG1"
fi

test_begin "bug-view-fields" "bug view --fields"
if [[ -n "$BUG1" ]]; then
    run_bzr bug view "$BUG1" --fields id,summary
    if assert_success && assert_json_exists '.id' && assert_json_exists '.summary'; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-qa-contact-fixture" "set populated QA contact for projection"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --field "qa_contact=$ADMIN_EMAIL"
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-search-qa-contact-projection" "from-URL QA contact in REST/XML-RPC table and JSON"
if [[ -n "$BUG1" ]]; then
    _QA_OK=1
    for _QA_API in rest xmlrpc; do
        for _QA_SERVER in test public; do
            _QA_EXPECT="$ADMIN_EMAIL"
            # bz53 is built from bugzilla/bugzilla master, whose
            # Bugzilla::Util::email_filter strips the domain from every user
            # field for logged-out callers, with no param to disable it.
            if [[ "$_QA_SERVER" == public && "$BZ_VERSION" == bz53 ]]; then
                _QA_EXPECT="${ADMIN_EMAIL%@*}"
            fi
            run_bzr --api "$_QA_API" --server "$_QA_SERVER" bug search \
                --from-url "${BZ_URL}/buglist.cgi?bug_id=${BUG1}" --fields qa_contact
            if ! { assert_success &&
                assert_json '.[0].qa_contact' "$_QA_EXPECT" &&
                assert_json '.[0] | keys == ["qa_contact"]' true; }; then _QA_OK=0; fi
            run_bzr_raw --output table --api "$_QA_API" --server "$_QA_SERVER" bug search \
                --from-url "${BZ_URL}/buglist.cgi?bug_id=${BUG1}" --fields qa_contact
            if ! { assert_success && assert_stdout_contains "QA_CONTACT" &&
                assert_stdout_contains "admin"; }; then _QA_OK=0; fi
        done
    done
    if [[ $_QA_OK -eq 1 ]]; then test_pass; fi
    unset _QA_OK _QA_API _QA_SERVER _QA_EXPECT
else test_skip "no BUG1"; fi

test_begin "bug-view-default-qa-contact" "default REST and XML-RPC view retain QA contact"
if [[ -n "$BUG1" ]]; then
    _QA_OK=1
    for _QA_API in rest xmlrpc; do
        run_bzr --api "$_QA_API" bug view "$BUG1"
        if ! { assert_success && assert_json '.qa_contact' "$ADMIN_EMAIL"; }; then _QA_OK=0; fi
    done
    if [[ $_QA_OK -eq 1 ]]; then test_pass; fi
    unset _QA_OK _QA_API
else test_skip "no BUG1"; fi

test_begin "bug-view-unset-qa-contact" "unset QA contact remains a selectable optional value"
if [[ -n "$BUG2" ]]; then
    _QA_OK=1
    for _QA_API in rest xmlrpc; do
        run_bzr --api "$_QA_API" --server public bug view "$BUG2" --fields qa_contact
        if ! { assert_success && assert_json 'keys == ["qa_contact"]' true &&
            assert_json '.qa_contact == null or .qa_contact == ""' true; }; then _QA_OK=0; fi
    done
    if [[ $_QA_OK -eq 1 ]]; then test_pass; fi
    unset _QA_OK _QA_API
else test_skip "no BUG2"; fi

test_begin "bug-alias-see-also-mutation-fixture" "set alias and see-also for read round trips"
if [[ -n "$BUG1" ]]; then
    _AS_ALIAS="projection-$BUG1"
    _AS_URL="https://bugzilla.mozilla.org/show_bug.cgi?id=1"
    run_bzr --api rest bug update "$BUG1" --alias "$_AS_ALIAS" --see-also-add "$_AS_URL"
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-view-rest-alias" "REST alias lookup returns the fixture bug with or without credentials"
if [[ -n "$BUG1" ]]; then
    _AS_OK=1
    for _AS_SERVER in test public; do
        run_bzr -vv --api rest --server "$_AS_SERVER" bug view "$_AS_ALIAS" --fields id
        if ! { assert_success && assert_json '.id' "$BUG1" &&
            assert_stderr_contains "REST bug lookup" &&
            assert_stderr_not_contains "$_AS_ALIAS" &&
            assert_stderr_not_contains "projection%2D$BUG1"; }; then _AS_OK=0; fi
    done
    if [[ $_AS_OK -eq 1 ]]; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-view-rest-ambiguous-alias" "REST rejects an ambiguous alias with its original value"
run_bzr --api rest --server public bug view .
if assert_exit_code 7 && assert_stderr_json '.error.field' id &&
    assert_stderr_json '.error.value' .; then test_pass; fi

test_begin "bug-alias-see-also-read-projection" "REST/XML-RPC public and authenticated alias/see-also reads"
if [[ -n "$BUG1" ]]; then
    _AS_OK=1
    for _AS_API in rest xmlrpc hybrid; do
        _AS_TRANSPORT=REST
        for _AS_SERVER in test public; do
            run_bzr --api "$_AS_API" --server "$_AS_SERVER" bug view "$BUG1"
            if ! { assert_success && assert_json ".alias == [\"$_AS_ALIAS\"]" true &&
                assert_json ".see_also == [\"$_AS_URL\"]" true; }; then _AS_OK=0; fi
            run_bzr -vv --api "$_AS_API" --server "$_AS_SERVER" bug search \
                "$BUG1" --fields alias,see_also
            if ! { assert_success && assert_json "map(.alias) == [[\"$_AS_ALIAS\"]]" true &&
                assert_json "map(.see_also) == [[\"$_AS_URL\"]]" true &&
                assert_json 'map(keys) == [["alias","see_also"]]' true; }; then _AS_OK=0; fi
            if ! observe_bzr_transport || [[ $BZR_TRANSPORT != "$_AS_TRANSPORT" ]]; then
                test_fail "quicksearch did not use REST"
                _AS_OK=0
            fi
            run_bzr_raw --output table --api "$_AS_API" --server "$_AS_SERVER" bug search \
                "$BUG1" --fields alias,see_also
            if ! { assert_success && assert_stdout_contains "ALIAS" &&
                assert_stdout_contains "SEE_ALSO" && assert_stdout_contains "$_AS_ALIAS" &&
                assert_stdout_contains "$_AS_URL"; }; then _AS_OK=0; fi
            run_bzr --api "$_AS_API" --server "$_AS_SERVER" bug list --id "$BUG1" \
                --fields id,alias,see_also --exclude-fields alias,see_also
            if ! { assert_success && assert_json '.[0] | keys == ["id"]' true; }; then _AS_OK=0; fi
        done
    done
    if [[ $_AS_OK -eq 1 ]]; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-alias-see-also-clear" "clear alias and remove see-also through existing mutations"
if [[ -n "$BUG1" ]]; then
    run_bzr --api xmlrpc bug update "$BUG1" --alias "" --see-also-remove "$_AS_URL"
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-alias-see-also-empty" "empty alias and see-also remain projected arrays"
if [[ -n "$BUG1" ]]; then
    _AS_OK=1
    for _AS_API in rest xmlrpc; do
        run_bzr --api "$_AS_API" --server public bug view "$BUG1" --fields alias,see_also
        if ! { assert_success && assert_json '.alias' '[]' && assert_json '.see_also' '[]' &&
            assert_json 'keys == ["alias","see_also"]' true; }; then _AS_OK=0; fi
    done
    if [[ $_AS_OK -eq 1 ]]; then test_pass; fi
else test_skip "no BUG1"; fi
unset _AS_ALIAS _AS_URL _AS_API _AS_SERVER _AS_OK _AS_TRANSPORT

# Personal tags are only mutated through XML-RPC. Exercise the live server's
# request and response shapes, then prove the tag is projected and searchable.
test_begin "bug-tag-xmlrpc-round-trip" "bug tag XML-RPC mutation, projection, and filtering"
if [[ -n "$BUG1" ]]; then
    _BUG_TAG="functional-tag-${BUG1}"
    run_bzr --api xmlrpc bug tag "$BUG1" --add "$_BUG_TAG"
    if assert_success && assert_json '.resource' bug && assert_json '.action' updated &&
        assert_json '.bug_id' "$BUG1" && assert_json '.added | length' 1 &&
        assert_json '.removed | length' 0; then
        run_bzr --api xmlrpc bug view "$BUG1" --fields tags
        if assert_success &&
            jq -e --arg tag "$_BUG_TAG" '.tags | index($tag) != null' "$BZR_STDOUT" >/dev/null; then
            run_bzr --api xmlrpc bug list --tag "$_BUG_TAG" --fields id,tags
            if assert_success &&
                [[ "$(jq --argjson id "$BUG1" '[.[] | select(.id == $id)] | length' "$BZR_STDOUT")" == 1 ]]; then
                run_bzr --api xmlrpc bug tag "$BUG1" --remove "$_BUG_TAG"
                if assert_success && assert_json '.resource' bug &&
                    assert_json '.action' updated && assert_json '.added | length' 0 &&
                    assert_json '.removed | length' 1; then test_pass; fi
            else
                test_fail "tag filter did not return the tagged bug"
            fi
        else
            test_fail "tag projection did not include the added tag"
        fi
    else
        test_fail "XML-RPC tag addition failed"
    fi
    unset _BUG_TAG
else test_skip "no BUG1"; fi

test_begin "bug-tag-dry-run-writes-nothing" "bug tag --dry-run leaves the tags unchanged"
if [[ -n "$BUG1" ]]; then
    _BUG_TAG="functional-dry-run-${BUG1}"
    run_bzr --api xmlrpc --dry-run bug tag "$BUG1" --add "$_BUG_TAG"
    if assert_success && assert_json '.action' dry-run && assert_json '.ids[0]' "$BUG1" &&
        assert_json '.changes.add[0]' "$_BUG_TAG"; then
        run_bzr --api xmlrpc bug view "$BUG1" --fields tags
        if assert_success && assert_stdout_not_contains "$_BUG_TAG"; then test_pass; fi
    fi
    unset _BUG_TAG
else test_skip "no BUG1"; fi

test_begin "bug-tag-no-changes-exit-7" "bug tag requires an add or remove value"
if [[ -n "$BUG1" ]]; then
    run_bzr bug tag "$BUG1"
    if assert_exit_code 7 && assert_stderr_contains "no bug tag changes"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-tag-login-token-rejected" "bug tag rejects REST-only login tokens locally"
if [[ -n "$BUG1" ]]; then
    _TAG_TOKEN_SERVER="tag-login-token"
    run_bzr config set-server "$_TAG_TOKEN_SERVER" --url "$BZ_URL"
    if assert_success; then
        run_bzr --server "$_TAG_TOKEN_SERVER" auth login --email "$ADMIN_EMAIL" --password "$ADMIN_PASSWORD"
        if assert_success; then
            run_bzr --server "$_TAG_TOKEN_SERVER" bug tag "$BUG1" --add token-rejected
            if assert_exit_code 9 && assert_stderr_contains "requires an API key"; then test_pass; fi
        fi
    fi
    unset _TAG_TOKEN_SERVER
else test_skip "no BUG1"; fi

test_begin "bug-view-time-fields-round-trip" "bug update/view time fields round-trip"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --estimated-time 8 --remaining-time 5
    if assert_success; then
        run_bzr bug view "$BUG1"
        if assert_success &&
            assert_json '.groups | length' "0" &&
            assert_json '.estimated_time' "8.0" &&
            assert_json '.remaining_time' "5.0"; then test_pass; fi
    fi
else test_skip "no BUG1"; fi

test_begin "bug-view-read-fields-project" "bug view projects groups and time fields"
if [[ -n "$BUG1" ]]; then
    run_bzr bug view "$BUG1" --fields groups,estimated_time,remaining_time
    if assert_success &&
        assert_json 'keys == ["estimated_time", "groups", "remaining_time"]' "true" &&
        assert_json '.estimated_time' "8.0" &&
        assert_json '.remaining_time' "5.0"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "credentialless-bug-view-omits-time-fields" "credentialless bug view omits permission-gated time fields"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --json --server public bug view "$BUG1"
    if assert_success &&
        assert_json 'has("estimated_time")' "false" &&
        assert_json 'has("remaining_time")' "false"; then test_pass; fi
else test_skip "no BUG1"; fi

# The contrast with the case above: the `auto` server's auth method is detected
# rather than pinned, so a read through it proves detection resolved to a method
# the server actually authenticates. Under issue #713 the header-auth probe
# confirmed on any 2xx, detection persisted `header`, and these permission-gated
# fields went missing exactly as they do for the credentialless read.
test_begin "auto-server-read-includes-time-fields" "auto-detected server read includes permission-gated time fields"
if [[ -n "$BUG1" ]]; then
    run_bzr --server auto bug view "$BUG1"
    if assert_success &&
        assert_json '.estimated_time' "8.0" &&
        assert_json '.remaining_time' "5.0"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-view-groups-round-trip-and-project" "bug update/view groups round-trip and project"
_READ_FIELDS_BUG=$(make_bug --product FuncTestProd --component Backend \
    --summary "Read fields group round-trip" --description "read fields" \
    --op-sys All --platform All)
if [[ -n "$_READ_FIELDS_BUG" ]]; then
    run_bzr bug update "$_READ_FIELDS_BUG" --groups-add functest-grp
    if assert_success; then
        run_bzr bug view "$_READ_FIELDS_BUG"
        if assert_success &&
            assert_json '.groups | index("functest-grp") != null' "true"; then
            run_bzr bug view "$_READ_FIELDS_BUG" --fields groups
            if assert_success &&
                assert_json 'keys == ["groups"]' "true" &&
                assert_json '.groups | index("functest-grp") != null' "true"; then test_pass; fi
        fi
    fi
else test_skip "group round-trip bug was not created"; fi
unset _READ_FIELDS_BUG

# Exercise the Red Hat `cc` wire shape through the public REST command path.
# bugzilla.redhat.com serves the `cc` list to authenticated REST clients as
# user objects (the same data as `cc_detail`) instead of login-name strings.
# The proxy mode is opt-in so the default functional consumers continue to
# see the container's native response.
_CC_SHAPE_BUG=$(make_bug --product FuncTestProd --component Backend \
    --summary "cc shape proxy bug" --description "cc objects conformance" \
    --op-sys Linux --platform PC --cc "$ADMIN_EMAIL")
if [[ -n "$_CC_SHAPE_BUG" ]]; then
    test_begin "redhat-shaped-cc-objects" "Red Hat shaped cc objects deserialize"
    export BZR_FUNC_REDHAT_MODE=cc-objects
    if redhat_shape_start "$BZ_PORT"; then
        unset BZR_FUNC_REDHAT_MODE
        export BZR_FUNC_INLINE_KEY="$API_KEY"
        run_bzr --api rest \
            --server-url "http://127.0.0.1:${REDHAT_SHAPE_PORT}" \
            --server-api-key-env BZR_FUNC_INLINE_KEY --server-email "$ADMIN_EMAIL" \
            bug view "$_CC_SHAPE_BUG"
        _CC_SHAPE_OK=1
        if ! assert_success ||
            ! assert_json '.cc | index("admin@test.bzr") != null' "true" ||
            ! grep -Fq "cc-objects shaped route=" \
                "$REDHAT_SHAPE_LOG"; then
            _CC_SHAPE_OK=0
        fi
        redhat_shape_stop || _CC_SHAPE_OK=0
        unset BZR_FUNC_INLINE_KEY
        if [[ $_CC_SHAPE_OK -eq 1 ]]; then
            test_pass
        else
            test_fail "Red Hat cc shape proof failed; proxy log: $REDHAT_SHAPE_LOG"
        fi
    else
        unset BZR_FUNC_REDHAT_MODE
        test_fail "cc-objects response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"
    fi
    unset _CC_SHAPE_BUG _CC_SHAPE_OK
else
    test_skip "cc shape bug was not created"
fi

test_begin "bug-list-product" "bug list --product"
run_bzr bug list --product FuncTestProd
if assert_success && assert_json_array_min_length '.' 2; then test_pass; fi

test_begin "bug-list-status-new-limit-1" "bug list --status NEW --limit 1"
run_bzr bug list --product FuncTestProd --status NEW --limit 1
if assert_success && assert_json_array_length '.' 1; then test_pass; fi

test_begin "bug-list-id-multiple" "bug list --id multiple"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    run_bzr bug list --id "$BUG1" --id "$BUG2"
    if assert_success && assert_json_array_length '.' 2; then test_pass; fi
else test_skip "no BUG1/BUG2"; fi

test_begin "bug-search" "bug search"
run_bzr bug search "Bug two searchable"
if assert_success && assert_json_array_min_length '.' 1; then test_pass; fi

test_begin "bug-search-zero-offset" "bug search preserves a valid zero-offset window"
run_bzr bug search "Bug two searchable" --limit 1 --offset 0
if assert_success && assert_json_array_length '.' 1; then test_pass; fi

test_begin "bug-list-status-multiple-or" "bug list --status multiple (OR)"
run_bzr bug list --product FuncTestProd --status NEW --status CONFIRMED
if assert_success; then test_pass; fi

test_begin "bug-list-status-negation-not" "bug list --status negation (NOT)"
run_bzr bug list --product FuncTestProd --status '!CONFIRMED'
if assert_success; then test_pass; fi

test_begin "bug-list-product-multiple-or" "bug list --product multiple (OR)"
run_bzr bug list --product FuncTestProd --product TestProduct
if assert_success; then test_pass; fi

test_begin "bug-update-priority-severity-whiteboard" "bug update (priority/severity/whiteboard)"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --priority Highest --severity major --whiteboard "wip"
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

# #1053: an explicit match-type chart and a negation on an earlier field are
# numbered identically by every transport. The hybrid arm takes the REST path
# here (non-empty result); its XML-RPC retry is covered by unit tests.
test_begin "bug-list-mixed-charts-all-api-modes" "explicit and negated charts agree across API modes"
if [[ -n "$BUG1" && -n "$BUG2" ]]; then
    _MC_OK=1
    for _MC_API in rest xmlrpc hybrid; do
        run_bzr --api "$_MC_API" bug list --id "$BUG1" --id "$BUG2" --status '!CLOSED' \
            --whiteboard wip --status-whiteboard-type substring --fields id
        if ! { assert_success && assert_json "[.[].id] == [$BUG1]" true; }; then
            _MC_OK=0
            break
        fi
    done
    if [[ $_MC_OK -eq 1 ]]; then test_pass; fi
    unset _MC_OK _MC_API
else test_skip "no BUG1/BUG2"; fi

# #1496: every search also matches bugs outside --id, so a transport that drops
# the ID filter returns extra rows. Hybrid retries an empty REST result over
# XML-RPC, which must apply the same restriction.
_IDF_MARK="idfilter$$x${RANDOM}"
_IDF_CREATE=(--product FuncTestProd --component Backend --op-sys Linux --platform PC --description d)
_IDF1=$(make_bug --marker "$_IDF_MARK" "${_IDF_CREATE[@]}" --priority High --summary "id filter 1")
_IDF2=$(make_bug --marker "$_IDF_MARK" "${_IDF_CREATE[@]}" --priority Low --summary "id filter 2")
_IDF3=$(make_bug --marker "$_IDF_MARK" "${_IDF_CREATE[@]}" --priority Low --summary "id filter 3")

# _idf_list <expected-ids> <bug list args...> — exact IDs in every API mode.
_idf_list() {
    local expected="$1" api
    shift
    for api in rest xmlrpc hybrid; do
        run_bzr -v --api "$api" bug list --whiteboard "$_IDF_MARK" --fields id "$@"
        assert_success && assert_json 'map(.id) | tojson' "$expected" || return 1
        if [[ $api == hybrid && $expected == "[]" ]]; then
            assert_stderr_contains "retrying via XML-RPC" || return 1
        fi
    done
}

test_begin "bug-list-id-exact-all-api-modes" "bug list --id excludes other matching bugs"
if [[ -n "$_IDF1" && -n "$_IDF2" && -n "$_IDF3" ]]; then
    if _idf_list "[$_IDF1]" --id "$_IDF1" &&
        _idf_list "[$_IDF1,$_IDF3]" --id "$_IDF1" --id "$_IDF3"; then test_pass; fi
else test_fail "ID filter fixtures were not created"; fi

test_begin "bug-list-id-missing-all-api-modes" "bug list --id with a missing ID is empty"
if [[ -n "$_IDF1" && -n "$_IDF2" && -n "$_IDF3" ]]; then
    if _idf_list "[]" --id 999999999; then test_pass; fi
else test_fail "ID filter fixtures were not created"; fi

test_begin "bug-list-id-excluded-all-api-modes" "bug list --id excluded by another filter is empty"
if [[ -n "$_IDF1" && -n "$_IDF2" && -n "$_IDF3" ]]; then
    if _idf_list "[]" --id "$_IDF1" --priority Low; then test_pass; fi
else test_fail "ID filter fixtures were not created"; fi

test_begin "bug-list-id-paging-all-api-modes" "bug list --id applies to every page"
if [[ -n "$_IDF1" && -n "$_IDF2" && -n "$_IDF3" ]]; then
    if _idf_list "[$_IDF3]" --id "$_IDF1" --id "$_IDF3" --limit 1 --offset 1 &&
        _idf_list "[]" --id "$_IDF1" --id "$_IDF3" --limit 1 --offset 2 &&
        _idf_list "[$_IDF1,$_IDF3]" --id "$_IDF1" --id "$_IDF3" --limit 1 --paginate; then
        test_pass
    fi
else test_fail "ID filter fixtures were not created"; fi

test_begin "bug-list-id-count-all-api-modes" "bug list --id --count counts only requested bugs"
if [[ -n "$_IDF1" && -n "$_IDF2" && -n "$_IDF3" ]]; then
    _IDF_OK=1
    for _IDF_API in rest xmlrpc hybrid; do
        run_bzr --api "$_IDF_API" bug list --whiteboard "$_IDF_MARK" \
            --id "$_IDF1" --id "$_IDF3" --count
        if ! { assert_success && assert_count 2; }; then _IDF_OK=0; break; fi
        run_bzr --api "$_IDF_API" bug list --whiteboard "$_IDF_MARK" --id 999999999 --count
        if ! { assert_success && assert_count 0; }; then _IDF_OK=0; break; fi
    done
    if [[ $_IDF_OK -eq 1 ]]; then test_pass; fi
else test_fail "ID filter fixtures were not created"; fi
unset -f _idf_list
unset _IDF_MARK _IDF_CREATE _IDF1 _IDF2 _IDF3 _IDF_OK _IDF_API

test_begin "bug-view-verify-update" "bug view (verify update)"
if [[ -n "$BUG1" ]]; then
    run_bzr bug view "$BUG1"
    if assert_success && assert_json '.priority' "Highest"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-update-deadline" "bug update --deadline"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --deadline 2026-12-31
    if assert_success; then
        run_bzr bug view "$BUG1" --json
        if assert_success && assert_json '.deadline' "2026-12-31"; then
            test_pass
        fi
    fi
else test_skip "no BUG1"; fi

test_begin "bug-update-url-and-target-milestone" "bug update --url and --target-milestone"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --url "http://example.com/updated-$BUG1" \
        --target-milestone=---
    if assert_success; then
        run_bzr bug view "$BUG1"
        if assert_json '.url' "http://example.com/updated-$BUG1" &&
            assert_json '.target_milestone' "---"; then test_pass; fi
    fi
else test_skip "no BUG1"; fi

test_begin "bug-update-reset-assignee-and-qa-contact" "bug update reset assignee and QA contact"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --reset-assigned-to --reset-qa-contact
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-update-resolve" "bug update (resolve)"
if [[ -n "$BUG1" ]]; then
    run_bzr bug update "$BUG1" --status RESOLVED --resolution FIXED
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-history-flattened-json-change-records" "bug history (flattened JSON change records)"
if [[ -n "$BUG1" ]]; then
    # BUG1 has been mutated by earlier tests, so its history is non-empty. The
    # --json body must be a flat array of per-field records — never the grouped
    # {who, when, changes:[...]} wire shape.
    run_bzr bug history "$BUG1"
    if assert_success &&
        assert_json_array_min_length '.' 1 &&
        assert_json '.[0] | has("field")' "true" &&
        assert_json '.[0] | has("who")' "true" &&
        assert_json '.[0] | has("old_value")' "true" &&
        assert_json '.[0] | has("new_value")' "true" &&
        assert_json '.[0] | has("comment_id")' "true" &&
        assert_json '[.[] | has("changes")] | any' "false"; then
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "credentialless-bug-history-public-server" "credentialless bug history (public server)"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --json --server public bug history "$BUG1"
    if assert_success &&
        assert_json '[.[] | has("field")] | all' "true" &&
        assert_json '[.[] | has("changes")] | any' "false"; then
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "bug-history-since" "bug history --since"
if [[ -n "$BUG1" ]]; then
    run_bzr bug history "$BUG1" --since 2020-01-01
    if assert_success; then test_pass; fi
else test_skip "no BUG1"; fi

# ── Several bugs and --field (issue #1445) ───────────────────────────
HISTORY_A=$(make_bug --product FuncTestProd --component Backend --op-sys All --platform All \
    --summary "history multi A" --description "Multi-bug history fixture")
HISTORY_B=$(make_bug --product FuncTestProd --component Backend --op-sys All --platform All \
    --summary "history multi B" --description "Multi-bug history fixture")

test_begin "fixture-multi-bug-history" "fixture: two bugs with status and severity changes"
if [[ -n "$HISTORY_A" && -n "$HISTORY_B" ]]; then
    run_bzr bug update "$HISTORY_A" --status IN_PROGRESS --severity major
    if assert_success; then
        run_bzr bug update "$HISTORY_B" --status IN_PROGRESS --severity minor
        if assert_success; then test_pass; fi
    fi
else test_fail "could not create the history bugs"; fi

test_begin "bug-history-unchanged-bug-succeeds" "history of a bug without changes is a successful empty read"
HISTORY_NEW=$(make_bug --product FuncTestProd --component Backend --op-sys All --platform All \
    --summary "history unchanged" --description "Never changed")
run_bzr bug history "$HISTORY_NEW"
if assert_success && assert_json '.' '[]'; then
    run_bzr_raw --output table bug history "$HISTORY_NEW" "$HISTORY_A"
    if assert_success && assert_stdout_contains "No history for bug #$HISTORY_NEW\."; then
        test_pass
    fi
fi

# Stock Bugzilla faults on a missing bug, so the proxy supplies the answer that
# has no row for the requested bug (ADR 0255).
test_begin "bug-history-missing-row-exits-2" "bug history exits 2 when the server returns no record"
export BZR_FUNC_REDHAT_MODE=empty-history-rows
if redhat_shape_start "$BZ_PORT"; then
    run_bzr --api rest --server-url "http://127.0.0.1:$REDHAT_SHAPE_PORT" bug history "$HISTORY_A"
    if assert_exit_code 2 && assert_stderr_json '.error.type' "not_found" &&
        assert_stdout_empty; then
        run_bzr --api rest --server-url "http://127.0.0.1:$REDHAT_SHAPE_PORT" \
            bug history "$HISTORY_A" "$HISTORY_B" --permissive
        if assert_success && assert_json '.' '[]' &&
            assert_stderr_contains "2 of 2 bugs could not be read"; then test_pass; fi
    fi
    redhat_shape_stop
else test_fail "response-shape proxy did not become ready: $REDHAT_SHAPE_LOG"; fi
unset BZR_FUNC_REDHAT_MODE

test_begin "multi-bug-history-json-order-and-attribution" "multi-bug history keeps order, duplicates and bug_id"
run_bzr bug history "$HISTORY_B" "$HISTORY_A" "$HISTORY_B" --field status
if assert_success &&
    assert_json "map(.bug_id) == [$HISTORY_B, $HISTORY_A, $HISTORY_B]" "true" &&
    assert_json 'map(.field) | unique == ["status"]' "true"; then
    test_pass
fi

test_begin "multi-bug-history-ndjson-attribution" "multi-bug history NDJSON carries bug_id"
run_bzr_raw --output ndjson bug history "$HISTORY_A" "$HISTORY_B" --field status
if assert_success && assert_ndjson_line_count 2; then
    if jq -se "map(.bug_id) == [$HISTORY_A, $HISTORY_B]" "$BZR_STDOUT" >/dev/null; then
        test_pass
    else test_fail "NDJSON records lack ordered bug_id"; fi
fi

test_begin "multi-bug-history-table-groups-by-bug" "multi-bug history table groups by bug"
run_bzr_raw --output table bug history "$HISTORY_A" "$HISTORY_B"
if assert_success && assert_stdout_contains "Bug #$HISTORY_A" &&
    assert_stdout_contains "Bug #$HISTORY_B"; then test_pass; fi

test_begin "bug-history-field-aliases" "bug history --field resolves aliases and keeps server names"
run_bzr bug history "$HISTORY_A" --field BUG_STATUS --field bug_severity
if assert_success &&
    assert_json 'map(.field) | sort == ["severity", "status"]' "true" &&
    assert_json 'any(.[]; has("bug_id"))' "false"; then
    test_pass
fi

test_begin "bug-history-field-without-match" "bug history --field without a match is empty"
run_bzr bug history "$HISTORY_A" --field cf_not_in_history
if assert_success && assert_json_array_length '.' 0; then test_pass; fi

test_begin "multi-bug-history-missing-bug-aborts" "multi-bug history aborts on a missing bug"
run_bzr_raw --json bug history "$HISTORY_A" 99999999
if assert_exit_code 4 && assert_stderr_json '.error.api_code' "101" &&
    assert_stdout_empty; then test_pass; fi

test_begin "multi-bug-history-permissive-skips" "multi-bug history --permissive skips a missing bug"
run_bzr bug history 99999999 "$HISTORY_A" --field status --permissive
if assert_success && assert_json "map(.bug_id) == [$HISTORY_A]" "true" &&
    assert_stderr_contains "bug 99999999: " &&
    assert_stderr_contains "1 of 2 bugs could not be read"; then test_pass; fi

test_begin "bug-history-permissive-single-id-rejected" "bug history --permissive with one ID exits 7"
run_bzr bug history "$HISTORY_A" --permissive
if assert_exit_code 7; then test_pass; fi

test_begin "credentialless-multi-bug-history" "credentialless multi-bug history"
run_bzr_raw --json --server public bug history "$HISTORY_A" "$HISTORY_B" --field status
if assert_success &&
    assert_json "map(.bug_id) == [$HISTORY_A, $HISTORY_B]" "true"; then test_pass; fi

# ── Field selection (issue #1466) ────────────────────────────────────
test_begin "bug-history-fields-json" "bug history --fields keeps the named keys after --field"
run_bzr bug history "$HISTORY_A" --field status --fields field,new_value
if assert_success &&
    assert_json '. == [{"field": "status", "new_value": "IN_PROGRESS"}]' "true"; then
    run_bzr bug history "$HISTORY_A" --exclude-fields bug_id,comment_id
    if assert_success && assert_json 'map(keys | join(",")) | unique | join(";")' \
        "field,new_value,old_value,when,who"; then test_pass; fi
fi

test_begin "multi-bug-history-fields-keep-bug-id" "multi-bug history keeps bug_id through field selection"
run_bzr bug history "$HISTORY_A" "$HISTORY_B" --field status --fields new_value
if assert_success && assert_json 'map(keys | join(",")) | unique | join(";")' "bug_id,new_value" &&
    assert_stderr_contains "keeping bug_id"; then
    run_bzr_raw --output ndjson bug history "$HISTORY_A" "$HISTORY_B" --field status \
        --exclude-fields bug_id
    if assert_success && assert_ndjson_line_count 2 && assert_stderr_contains "keeping bug_id"; then
        if jq -se "map(.bug_id) == [$HISTORY_A, $HISTORY_B]" "$BZR_STDOUT" >/dev/null; then
            test_pass
        else test_fail "NDJSON records lack ordered bug_id"; fi
    fi
fi

test_begin "multi-bug-history-fields-permissive" "multi-bug history --permissive with field selection"
run_bzr bug history 99999999 "$HISTORY_A" --field status --fields bug_id,new_value --permissive
if assert_success &&
    assert_json ". == [{\"bug_id\": $HISTORY_A, \"new_value\": \"IN_PROGRESS\"}]" "true" &&
    assert_stderr_contains "1 of 2 bugs could not be read"; then test_pass; fi

test_begin "bug-history-fields-rejected" "bug history rejects unknown and empty field selections"
run_bzr_raw --json bug history "$HISTORY_A" --fields bogus
if assert_exit_code 7 && assert_stderr_json '.error.field' "--fields" && assert_stdout_empty; then
    run_bzr_raw --json bug history "$HISTORY_A" --fields who --exclude-fields who
    if assert_exit_code 7 && assert_stdout_empty; then test_pass; fi
fi

test_begin "bug-history-fields-table-warning" "bug history table output ignores --fields with a warning"
run_bzr_raw --output table bug history "$HISTORY_A" --fields new_value
if assert_success && assert_stdout_contains "IN_PROGRESS" && assert_stdout_contains "status" &&
    assert_stderr_contains "--fields"; then test_pass; fi

test_begin "credentialless-bug-history-fields" "credentialless bug history --fields"
run_bzr_raw --json --server public bug history "$HISTORY_A" --field status --fields new_value
if assert_success && assert_json '. == [{"new_value": "IN_PROGRESS"}]' "true"; then test_pass; fi

# ── comment_id is a likely match, and null when ambiguous (issue #1487) ──
_HC_BUG=$(make_bug --product FuncTestProd --component Backend --op-sys All --platform All \
    --summary "history comment match" --description "Comment match fixture")
_HC_SQL="$FUNC_CONFIG_DIR/history-comment.sql"
_HC_ID=""

test_begin "bug-history-combined-change-comment-id" "a change and comment from one update share comment_id"
if [[ $_HC_BUG =~ ^[0-9]+$ ]]; then
    # The description must not fall into the same second as the update.
    printf 'UPDATE longdescs SET bug_when = bug_when - INTERVAL 1 HOUR WHERE bug_id = %s;\n' \
        "$_HC_BUG" >"$_HC_SQL"
    if ! run_bugzilla_sql_file "$_HC_SQL"; then
        test_fail "could not move the description's timestamp"
    else
        run_bzr bug update "$_HC_BUG" --severity major --priority High --comment "history match one"
        if assert_success; then
            run_bzr comment list "$_HC_BUG"
            _HC_ID=$(jq -r '.[] | select(.text == "history match one") | .id' \
                "$BZR_STDOUT" 2>/dev/null) || _HC_ID=""
            if [[ ! $_HC_ID =~ ^[0-9]+$ ]]; then
                test_fail "the update's comment is not in the comment list"
            elif run_bzr bug history "$_HC_BUG" &&
                assert_success &&
                assert_json "length == 2 and all(.[]; .comment_id == $_HC_ID)" "true"; then
                test_pass
            fi
        fi
    fi
else test_fail "could not create the comment match bug"; fi

# With use_email_as_login on, Bugzilla 5.3 removes the email domain from comment
# authors for anonymous callers, but not from history. Then nothing matches.
test_begin "credentialless-bug-history-comment-id" "credentialless comment_id follows the visible author names"
if [[ $_HC_ID =~ ^[0-9]+$ ]]; then
    run_bzr_raw --json --server public comment list "$_HC_BUG"
    _HC_AUTHOR=$(jq -r --argjson id "$_HC_ID" '.[] | select(.id == $id) | .creator' \
        "$BZR_STDOUT" 2>/dev/null) || _HC_AUTHOR=""
    if [[ -z $_HC_AUTHOR ]]; then
        test_fail "the anonymous comment list has no author for the update's comment"
    else
        run_bzr_raw --json --server public bug history "$_HC_BUG"
        if assert_success && assert_json "length == 2 and all(.[]; .comment_id ==
            (if .who == \"$_HC_AUTHOR\" then $_HC_ID else null end))" "true"; then
            test_pass
        fi
    fi
else test_fail "the combined change left no comment ID"; fi

test_begin "bug-history-ambiguous-comment-id-null" "several matching comments give a null comment_id"
if [[ $_HC_ID =~ ^[0-9]+$ ]]; then
    run_bzr comment add "$_HC_BUG" --body "history match two"
    # Two live requests cannot be made to share a second reliably, so give the
    # second comment the timestamp of the recorded change.
    cat >"$_HC_SQL" <<SQL
UPDATE longdescs l
JOIN (SELECT MAX(bug_when) AS changed FROM bugs_activity WHERE bug_id = $_HC_BUG) a
SET l.bug_when = a.changed
WHERE l.bug_id = $_HC_BUG AND l.thetext = 'history match two';
SQL
    if ! assert_success; then
        :
    elif ! run_bugzilla_sql_file "$_HC_SQL"; then
        test_fail "could not align the second comment's timestamp"
    else
        run_bzr comment list "$_HC_BUG"
        if assert_json '[.[] | select(.text | startswith("history match")) | .creation_time]
            | length == 2 and (unique | length) == 1' "true"; then
            run_bzr bug history "$_HC_BUG"
            if assert_success &&
                assert_json 'length == 2 and all(.[]; .comment_id == null)' "true"; then
                run_bzr_raw --output ndjson bug history "$_HC_BUG" "$_HC_BUG"
                if assert_success && jq -e -s \
                    'length == 4 and all(.[]; has("comment_id") and .comment_id == null)' \
                    "$BZR_STDOUT" >/dev/null; then
                    test_pass
                else test_fail "NDJSON does not report null for an ambiguous match"; fi
            fi
        fi
    fi
else test_fail "the combined change left no comment ID"; fi
unset _HC_BUG _HC_SQL _HC_ID _HC_AUTHOR

test_begin "bug-list-changed-since-recent-activity" "bug list --changed-since (recent activity)"
if [[ -n "$BUG2" ]]; then
    run_bzr bug view "$BUG2"
    if assert_success; then
        SINCE_TS=$(jq -r '.last_change_time // empty' "$BZR_STDOUT" 2>/dev/null)
        if [[ $SINCE_TS =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ ]]; then
            echo "    changed-since boundary: bug=$BUG2 timestamp=$SINCE_TS"
            run_bzr bug list --product FuncTestProd --changed-since "$SINCE_TS"
            if assert_success &&
                assert_json "[.[] | select(.id == $BUG2)] | length" "1"; then
                test_pass
            fi
        else
            test_fail "bug #$BUG2 returned invalid last_change_time '$SINCE_TS'"
        fi
    fi
else test_skip "no BUG2"; fi

test_begin "bug-list-changed-since-malformed-exit-7" "bug list --changed-since (malformed -> exit 7)"
run_bzr bug list --product FuncTestProd --changed-since "tomorrow"
if assert_exit_code 7; then test_pass; fi

test_begin "bug-list-whiteboard-substring-positive-includes-bug" "bug list --whiteboard (substring positive includes bug)"
if [[ -n "$BUG1" ]]; then
    # BUG1 had --whiteboard "wip" set in test 41.
    run_bzr bug list --id "$BUG1" --product FuncTestProd --whiteboard wip
    if assert_success && assert_stdout_contains "$BUG1"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-list-whiteboard-notsubstring-excludes-bug" "bug list --whiteboard (notsubstring excludes bug)"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    # BUG1 has whiteboard "wip"; BUG2 does not. Negation must exclude BUG1
    # and include BUG2.
    run_bzr bug list --id "$BUG1" --id "$BUG2" --product FuncTestProd --whiteboard '!wip'
    if assert_success &&
        assert_stdout_not_contains "\"id\":$BUG1" &&
        assert_stdout_contains "$BUG2"; then
        test_pass
    fi
else test_skip "no BUG1/BUG2"; fi

test_begin "bug-list-resolution-fixed-positive" "bug list --resolution FIXED (positive)"
if [[ -n "$BUG1" ]]; then
    # BUG1 was resolved FIXED in test 43.
    run_bzr bug list --id "$BUG1" --product FuncTestProd --resolution FIXED
    if assert_success && assert_stdout_contains "$BUG1"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-list-resolution-fixed-notequals-excludes-resolved" "bug list --resolution '!FIXED' (notequals excludes resolved)"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    # BUG1 is FIXED; BUG2 is open (empty resolution). The notequals filter
    # must exclude BUG1 and include BUG2 (empty resolution !=
    # "FIXED" by Bugzilla's notequals semantics).
    run_bzr bug list --id "$BUG1" --id "$BUG2" --product FuncTestProd --resolution '!FIXED'
    if assert_success &&
        assert_stdout_not_contains "\"id\":$BUG1" &&
        assert_stdout_contains "$BUG2"; then
        test_pass
    fi
else test_skip "no BUG1/BUG2"; fi

test_begin "bug-view-999999-negative-test" "bug view 999999 (negative test)"
run_bzr bug view 999999
if assert_failure; then test_pass; fi

test_begin "bug-view-multi-id-all-succeed-json-wrapped-shape" "bug view multi-ID (all succeed, JSON wrapped shape)"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    run_bzr bug view "$BUG1" "$BUG2"
    if assert_success &&
        assert_json_array_length '.bugs' 2 &&
        assert_json_array_length '.failed' 0; then
        test_pass
    fi
else test_skip "no BUG1/BUG2"; fi

test_begin "bug-view-multi-id-strict-bails-on-inaccessible-bug" "bug view multi-ID strict bails on inaccessible bug"
if [[ -n "$BUG1" ]]; then
    run_bzr bug view 999999 "$BUG1"
    if assert_failure; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "bug-view-multi-id-permissive-surfaces-per-bug-error" "bug view multi-ID --permissive surfaces per-bug error"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    run_bzr bug view "$BUG1" "$BUG2" 999999 --permissive
    if assert_success &&
        assert_json_array_length '.bugs' 2 &&
        assert_json_array_length '.failed' 1 &&
        assert_json '.failed[0].id' "999999" &&
        assert_json '.failed[0].error_type' "api" &&
        assert_json '.failed[0].exit_code' "4"; then
        test_pass
    fi
else test_skip "no BUG1/BUG2"; fi

test_begin "batch-view-public-typed-json" "credentialless projected batch view keeps typed errors"
if [[ -n "$BUG1" ]]; then
  run_bzr_raw --json --server-url "$BZ_URL" --api rest \
    bug view "$BUG1" 999999 --permissive --fields id
  if assert_success &&
    assert_raw_json '.data.failed[0].id' "999999" &&
    assert_raw_json '.data.failed[0].error_type' "api" &&
    assert_raw_json '.data.failed[0].exit_code' "4" &&
    assert_raw_json '.data.bugs[0] | keys == ["id"]' "true"; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "batch-view-public-typed-ndjson" "credentialless NDJSON batch view keeps typed errors"
if [[ -n "$BUG1" ]]; then
  run_bzr_raw --output ndjson --server-url "$BZ_URL" --api rest \
    bug view "$BUG1" 999999 --permissive
  if assert_success &&
    assert_raw_json '.failed[0].error_type' "api" &&
    assert_raw_json '.failed[0].exit_code' "4" &&
    assert_raw_json 'has("schema_version")' "false"; then test_pass; fi
else test_skip "no BUG1"; fi
test_begin "bug-create-bug-three-clone-source" "bug create (bug three — clone source)"
run_bzr bug create --product FuncTestProd --component Backend --summary "Clone source bug" --description "Description for cloning" --priority Highest --severity critical --op-sys Linux --platform PC
if assert_success && assert_json_exists '.id'; then
    # shellcheck disable=SC2034 # consumed by later sourced phases
    BUG3=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-create-bug-four-with-relationships" "bug create (bug four — with relationships)"
if [[ -n "$BUG1" ]] && [[ -n "$BUG2" ]]; then
    run_bzr bug create --product FuncTestProd --component Backend \
        --summary "Bug with relationships" --description "Relationship test description" \
        --blocks "$BUG1" --depends-on "$BUG2" --op-sys All --platform All
    if assert_success && assert_json_exists '.id'; then
        # shellcheck disable=SC2034 # consumed by later sourced phases
        BUG4=$(jq -r '.id' "$BZR_STDOUT")
        test_pass
    fi
else test_skip "no BUG1/BUG2"; fi

# ── Bug create: description-source precedence ────────────────────────
test_begin "bug-create-description-file" "bug create --description-file"
DESC_FILE=$(mktemp /tmp/bzr-func-desc.XXXXXX)
echo "description from file" >"$DESC_FILE"
run_bzr bug create --product FuncTestProd --component Backend \
    --summary "From file" --description-file "$DESC_FILE" \
    --op-sys All --platform All
if assert_success; then test_pass; fi
rm -f "$DESC_FILE"

test_begin "bug-create-description-and-description-file-conflict-clap-exit-2" "bug create --description and --description-file conflict (clap exit 2)"
DESC_FILE=$(mktemp /tmp/bzr-func-desc.XXXXXX)
echo "should-not-appear" >"$DESC_FILE"
run_bzr_raw bug create --product FuncTestProd --component Backend \
    --summary "Conflict test" --description literal \
    --description-file "$DESC_FILE" --op-sys All --platform All
if assert_exit_code 2; then test_pass; fi
rm -f "$DESC_FILE"

test_begin "bug-create-stdin-description-piped" "bug create stdin description (piped)"
run_bzr bug create \
    --product FuncTestProd --component Backend \
    --summary "From stdin" --op-sys All --platform All \
    <<<"description from stdin"
if assert_success; then test_pass; fi

test_begin "bug-create-description-file-wins-over-piped-stdin" "bug create --description-file wins over piped stdin"
DESC_FILE=$(mktemp /tmp/bzr-func-desc.XXXXXX)
echo "from file" >"$DESC_FILE"
run_bzr bug create \
    --product FuncTestProd --component Backend \
    --summary "Precedence file>stdin" --description-file "$DESC_FILE" \
    --op-sys All --platform All \
    <<<"from stdin"
if assert_success; then
    BUG_ID=$(jq -r '.id' "$BZR_STDOUT")
    # Verify the description that landed is from the file, not stdin
    run_bzr comment list "$BUG_ID"
    if assert_stdout_contains "from file"; then test_pass; fi
fi
rm -f "$DESC_FILE"

test_begin "bug-create-description-file-missing-path-exit-7" "bug create --description-file missing path → exit 7"
run_bzr_raw bug create --product FuncTestProd --component Backend \
    --summary "Missing file" --description-file /nonexistent-bzr-path-xyz-123 \
    --op-sys All --platform All
if assert_exit_code 7; then test_pass; fi

test_begin "bug-create-empty-piped-stdin-without-explicit-description-exit-7" "bug create empty piped stdin without explicit description → exit 7"
run_bzr_raw bug create \
    --product FuncTestProd --component Backend \
    --summary "Empty stdin" --op-sys All --platform All \
    </dev/null
if assert_exit_code 7; then test_pass; fi

test_begin "bug-create-empty-fake-editor-exit-7-tty-conditional" "bug create empty fake-editor → exit 7 (TTY-conditional)"
EDITOR_SCRIPT=$(mktemp /tmp/bzr-empty-editor-XXXXXX)
cat >"$EDITOR_SCRIPT" <<'SH'
#!/bin/sh
: > "$1"
SH
chmod +x "$EDITOR_SCRIPT"
# Note: this exercises the editor branch only when stdin is a TTY.
# Under non-TTY (most CI), stdin is piped (empty here from < /dev/null)
# so the empty-stdin branch fires first — also exit 7. Either way, the
# expected exit code is 7.
EDITOR="$EDITOR_SCRIPT" run_bzr_raw bug create \
    --product FuncTestProd --component Backend \
    --op-sys All --platform All </dev/null
if assert_exit_code 7; then test_pass; fi
rm -f "$EDITOR_SCRIPT"

echo ""

test_begin "bug-list-id-comma-public" "comma and mixed ID syntax returns the requested public bugs without credentials"
if [[ -n "$BUG1" && -n "$BUG2" ]]; then
  run_bzr --server-url "$BZ_URL" bug list --id "$BUG1,$BUG2"
  if assert_success && assert_json_array_length '.' 2; then
    run_bzr --server-url "$BZ_URL" bug list --id "$BUG1" --id "$BUG2"
    if assert_success && assert_json_array_length '.' 2; then
      run_bzr --server-url "$BZ_URL" bug list --id "$BUG1,$BUG2" --id "$BUG1"
      if assert_success && assert_json_array_length '.' 2; then test_pass; fi
    fi
  fi
else test_skip "no BUG1/BUG2"; fi

# Saved URL searches keep stdout homogeneous while still saving on both servers.
test_begin "bug-search-save-machine-output" "saved URL search machine output"
_SAVE_MACHINE_OK=1
for _SAVE_SERVER in test public; do
  for _SAVE_FORMAT in json ndjson; do
    _SAVE_NAME="machine-${_SAVE_SERVER}-${_SAVE_FORMAT}"
    for _SAVE_COUNT in list count; do
      _SAVE_ID="$BUG1"
      [[ $_SAVE_COUNT != count ]] || _SAVE_ID="$BUG2"
      _SAVE_URL="${BZ_URL}/buglist.cgi?bug_id=${_SAVE_ID}"
      _SAVE_ARGS=(--from-url "$_SAVE_URL" --save-as "$_SAVE_NAME")
      [[ $_SAVE_COUNT != count ]] || _SAVE_ARGS+=(--count)
      run_bzr_raw --server "$_SAVE_SERVER" --output "$_SAVE_FORMAT" bug search "${_SAVE_ARGS[@]}"
      if ! assert_success; then
        _SAVE_MACHINE_OK=0
      elif ! jq -e -s --arg mode "$_SAVE_FORMAT" \
        --arg kind "$_SAVE_COUNT" --argjson id "$_SAVE_ID" '
                length == 1 and (.[0] | if $mode == "json" then .data else . end |
                    if $kind == "count" then . == {count:1}
                    elif $mode == "json" then length == 1 and .[0].id == $id
                    else .id == $id and (has("action") | not) end)
                ' "$BZR_STDOUT_RAW"; then
        test_fail "invalid saved search machine output"
        _SAVE_MACHINE_OK=0
      fi
      if ! assert_stderr_not_contains "Saved query" ||
        ! assert_stderr_not_contains "Updated query"; then _SAVE_MACHINE_OK=0; fi
      run_bzr query show "$_SAVE_NAME"
      if ! assert_success || ! assert_json '.source_url' "$_SAVE_URL"; then _SAVE_MACHINE_OK=0; fi
      run_bzr --server "$_SAVE_SERVER" query run "$_SAVE_NAME" --fields id
      if ! assert_success || ! assert_json_array_length '.' 1 ||
        ! assert_json '.[0].id' "$_SAVE_ID"; then _SAVE_MACHINE_OK=0; fi
    done
  done
done
if [[ $_SAVE_MACHINE_OK -eq 1 ]]; then test_pass; fi

# Web records require no bug lookup or credentials, including aliases.
test_begin "bug-web-machine-records" "web URLs are ordered machine records"
_WEB_MACHINE_OK=1
for _WEB_SERVER in test public; do
  for _WEB_FORMAT in json ndjson; do
    run_bzr_raw --server "$_WEB_SERVER" --output "$_WEB_FORMAT" bug view --web \
      'alias&value' "$BUG1" 'alias&value'
    if ! assert_success; then
      _WEB_MACHINE_OK=0
    elif ! jq -e -s --arg format "$_WEB_FORMAT" --arg base "$BZ_URL" --arg id "$BUG1" '
      (if $format == "json" then
        if length == 1 and .[0].schema_version == "4.0.27" then .[0].data else null end
       else . end) == [
        {id:"alias&value",url:($base+"/show_bug.cgi?id=alias%26value")},
        {id:$id,url:($base+"/show_bug.cgi?id="+$id)},
        {id:"alias&value",url:($base+"/show_bug.cgi?id=alias%26value")}
       ]' "$BZR_STDOUT_RAW"; then
      test_fail "web output did not preserve ordered URL records"
      _WEB_MACHINE_OK=0
    fi
    run_bzr_raw --server "$_WEB_SERVER" --output "$_WEB_FORMAT" --quiet bug view --web "$BUG1"
    if ! assert_success || ! assert_stdout_empty; then _WEB_MACHINE_OK=0; fi
  done
done
if [[ $_WEB_MACHINE_OK -eq 1 ]]; then test_pass; fi

# Selection fixtures are credentialless and deliberately avoid duplicate hostnames.
_ENV_CONFIG="$FUNC_CONFIG_DIR/environment-server.toml"
_ENV_UNMATCHED_URL='https://unmatched.example.test/buglist.cgi?product=FuncTestProd&limit=1'
_ENV_SELECTED_OK=1
test_begin "server-environment-selection" "environment selection, inference and explicit overrides"
for _ENV_DEFAULT in none decoy; do
  : >"$_ENV_CONFIG"
  if [[ $_ENV_DEFAULT == decoy ]]; then printf 'default_server="decoy"\n' >"$_ENV_CONFIG"; fi
  cat >>"$_ENV_CONFIG" <<EOF_ENV
[servers.decoy]
url="http://127.0.0.2:1"
api_mode="rest"
[servers.work]
url="$BZ_URL"
api_mode="rest"
[queries.bound]
server="work"
product=["FuncTestProd"]
limit=1
[queries.unbound]
product=["FuncTestProd"]
limit=1
EOF_ENV
  BZR_SERVER=work run_bzr --config "$_ENV_CONFIG" bug list --product FuncTestProd --limit 1
  if ! assert_success; then _ENV_SELECTED_OK=0; fi
  BZR_SERVER=work run_bzr --config "$_ENV_CONFIG" query run unbound
  if ! assert_success; then _ENV_SELECTED_OK=0; fi
  for _ENV_FALLBACK in unknown $'\xff'; do
    BZR_SERVER="$_ENV_FALLBACK" run_bzr --config "$_ENV_CONFIG" query run bound
    if ! assert_success; then _ENV_SELECTED_OK=0; fi
    BZR_SERVER="$_ENV_FALLBACK" run_bzr --config "$_ENV_CONFIG" bug search \
      --from-url "$BZ_URL/buglist.cgi?product=FuncTestProd&limit=1"
    if ! assert_success || ! assert_stderr_not_contains "does not match"; then
      _ENV_SELECTED_OK=0
    fi
    BZR_SERVER="$_ENV_FALLBACK" run_bzr --config "$_ENV_CONFIG" --server work \
      bug search --from-url "$_ENV_UNMATCHED_URL"
    if ! assert_success || ! assert_stderr_contains "unmatched.example.test" ||
      ! assert_stderr_contains "selected server 'work'" ||
      ! assert_stderr_not_contains "using default server"; then
      _ENV_SELECTED_OK=0
    fi
    BZR_SERVER="$_ENV_FALLBACK" run_bzr --config "$_ENV_CONFIG" --server-url "$BZ_URL" \
      --api rest bug search --from-url "$_ENV_UNMATCHED_URL"
    if ! assert_success || ! assert_stderr_contains "unmatched.example.test" ||
      ! assert_stderr_contains "using inline server" ||
      ! assert_stderr_not_contains "using default server"; then
      _ENV_SELECTED_OK=0
    fi
  done
  BZR_SERVER=work run_bzr --config "$_ENV_CONFIG" bug search --from-url "$_ENV_UNMATCHED_URL"
  if ! assert_success || ! assert_stderr_contains "unmatched.example.test" ||
    ! assert_stderr_contains "selected server 'work'" ||
    ! assert_stderr_not_contains "using default server"; then
    _ENV_SELECTED_OK=0
  fi
  BZR_SERVER=unknown run_bzr --config "$_ENV_CONFIG" bug list --limit 1
  if ! assert_exit_code 3; then _ENV_SELECTED_OK=0; fi
  BZR_SERVER=$'\xff' run_bzr --config "$_ENV_CONFIG" bug view --web "$BUG1"
  if ! assert_exit_code 7 || ! assert_stderr_contains BZR_SERVER; then _ENV_SELECTED_OK=0; fi
  BZR_SERVER='' run_bzr --config "$_ENV_CONFIG" bug view --web "$BUG1"
  if [[ $_ENV_DEFAULT == decoy ]]; then
    if ! assert_success ||
      ! assert_json '.[0].url' "http://127.0.0.2:1/show_bug.cgi?id=$BUG1"; then
      _ENV_SELECTED_OK=0
    fi
  elif ! assert_exit_code 3; then _ENV_SELECTED_OK=0; fi
done
if [[ $_ENV_SELECTED_OK -eq 1 ]]; then test_pass; fi

test_begin "server-inline-web-profile-bypass" "inline web bypasses profile and environment"
_ENV_WEB_CONFIG="$FUNC_CONFIG_DIR/inline-web-missing.toml"
_ENV_WEB_OK=1
for _ENV_PROFILE in missing broken; do
  if [[ $_ENV_PROFILE == broken ]]; then printf '[broken\n' >"$_ENV_WEB_CONFIG"; fi
  BZR_SERVER=unknown run_bzr --config "$_ENV_WEB_CONFIG" --server-url "$BZ_URL" \
    --server-api-key-env ABSENT_WEB_KEY bug view --web 'alias&value' "$BUG1" 'alias&value'
  if ! assert_success || ! assert_json '.[0].url' "$BZ_URL/show_bug.cgi?id=alias%26value" ||
    ! assert_json '.[1].id' "$BUG1" || ! assert_json '.[2].id' 'alias&value'; then
    _ENV_WEB_OK=0
  fi
  if [[ $_ENV_PROFILE == missing && -e $_ENV_WEB_CONFIG ]]; then
    test_fail "inline web created a profile"
    _ENV_WEB_OK=0
  fi
done
if [[ $_ENV_WEB_OK -eq 1 ]]; then test_pass; fi

test_begin "server-inline-web-base-validation" "inline web validates bases and preserves subpaths"
_ENV_BASE_OK=1
for _ENV_BAD_BASE in "$BZ_URL?x=1" "$BZ_URL#home" relative 'file:///synthetic' 'https://'; do
  run_bzr --config "$FUNC_CONFIG_DIR/web-base-missing.toml" --server-url "$_ENV_BAD_BASE" \
    bug view --web "$BUG1"
  if ! assert_exit_code 7 || ! assert_stderr_contains "base URL"; then _ENV_BASE_OK=0; fi
done
run_bzr --config "$FUNC_CONFIG_DIR/web-base-missing.toml" --server-url "$BZ_URL/bugzilla/" \
  --server-api-key-env ABSENT_WEB_KEY bug view --web 'alias&value' "$BUG1" 'alias&value'
if ! assert_success ||
  ! assert_json '.[0].url' "$BZ_URL/bugzilla/show_bug.cgi?id=alias%26value" ||
  ! assert_json '.[1].id' "$BUG1" || ! assert_json '.[2].id' 'alias&value'; then
  _ENV_BASE_OK=0
fi
for _ENV_WEB_BASE in "$BZ_URL " $'\t'"$BZ_URL"$'\n'; do
  run_bzr --config "$FUNC_CONFIG_DIR/web-base-missing.toml" --server-url "$_ENV_WEB_BASE" \
    bug view --web 'alias%2Fvalue'
  if ! assert_success ||
    ! assert_json '.[0].url' "$BZ_URL/show_bug.cgi?id=alias%252Fvalue"; then _ENV_BASE_OK=0; fi
done
run_bzr --config "$FUNC_CONFIG_DIR/web-base-missing.toml" \
  --server-url 'HTTP://INLINE.EXAMPLE.TEST:80/bug%20zilla/' bug view --web 'alias%2Fvalue'
if ! assert_success ||
  ! assert_json '.[0].url' 'http://inline.example.test/bug%20zilla/show_bug.cgi?id=alias%252Fvalue'; then
  _ENV_BASE_OK=0
fi
if [[ $_ENV_BASE_OK -eq 1 ]]; then test_pass; fi

test_begin "server-warning-before-connection" "URL mismatch survives failed connection setup"
_ENV_WARNING_OK=1
_ENV_BAD_CA="$FUNC_CONFIG_DIR/ca-directory"
mkdir "$_ENV_BAD_CA"
run_bzr --config "$FUNC_CONFIG_DIR/warning-inline-missing.toml" --server-url "$BZ_URL" \
  --server-tls-ca-cert "$_ENV_BAD_CA" bug search --from-url "$_ENV_UNMATCHED_URL"
if ! assert_failure || ! assert_stderr_contains "using inline server" ||
  ! assert_stderr_contains "failed to read CA certificate file"; then _ENV_WARNING_OK=0; fi
cat >"$FUNC_CONFIG_DIR/warning-default.toml" <<EOF_WARNING
default_server="work"
[servers.work]
url="$BZ_URL"
tls_ca_cert="$_ENV_BAD_CA"
EOF_WARNING
BZR_SERVER='' run_bzr --config "$FUNC_CONFIG_DIR/warning-default.toml" bug search \
  --from-url "$_ENV_UNMATCHED_URL"
if ! assert_failure || ! assert_stderr_contains "using default server" ||
  ! assert_stderr_contains "failed to read CA certificate file"; then _ENV_WARNING_OK=0; fi
if [[ $_ENV_WARNING_OK -eq 1 ]]; then test_pass; fi

test_begin "server-environment-serverless" "malformed fallback does not reject serverless commands"
BZR_SERVER=$'\xff' run_bzr --config "$_ENV_CONFIG" schema bug
if assert_success; then test_pass; fi

test_begin "server-environment-help" "root help exposes environment settings"
run_bzr_raw --help
if assert_success && assert_stdout_contains BZR_SERVER && assert_stdout_contains BZR_OUTPUT &&
  assert_stdout_contains BZR_CONFIG && assert_stdout_contains BZR_TIMEOUT; then test_pass; fi

# Local web uses the selected server spelling without touching credentials.
test_begin "shared-url-web-spelling" "named and inline links retain distinct URL spelling"
_URL_WEB_OK=1
_URL_WEB_CONFIG="$FUNC_CONFIG_DIR/shared-url-web.toml"
for _URL_WEB_BASE in 'HTTPS://EXAMPLE.TEST:443/bz///' 'https://[::1]:8443/bz%20one/'; do
  cat >"$_URL_WEB_CONFIG" <<EOF_URL_WEB
[servers.named]
url="$_URL_WEB_BASE"
api_key_env="ABSENT_SHARED_URL_KEY"
EOF_URL_WEB
  run_bzr --config "$_URL_WEB_CONFIG" --server named bug view --web 'alias%2F& value'
  case $_URL_WEB_BASE in
  HTTPS:*) _URL_WEB_RAW='HTTPS://EXAMPLE.TEST:443/bz' ;;
  *) _URL_WEB_RAW='https://[::1]:8443/bz%20one' ;;
  esac
  if ! assert_success || ! assert_json '.[0].url' \
    "$_URL_WEB_RAW/show_bug.cgi?id=alias%252F%26%20value"; then _URL_WEB_OK=0; fi
  case $_URL_WEB_BASE in
  HTTPS:*) _URL_WEB_EXPECTED='https://example.test/bz' ;;
  *) _URL_WEB_EXPECTED='https://[::1]:8443/bz%20one' ;;
  esac
  run_bzr --config "$FUNC_CONFIG_DIR/shared-url-missing.toml" \
    --server-url "$_URL_WEB_BASE" --server-api-key-env ABSENT_SHARED_URL_KEY \
    bug view --web 'alias%2F& value'
  if ! assert_success || ! assert_json '.[0].url' \
    "$_URL_WEB_EXPECTED/show_bug.cgi?id=alias%252F%26%20value"; then _URL_WEB_OK=0; fi
done
if [[ $_URL_WEB_OK -eq 1 ]]; then test_pass; fi

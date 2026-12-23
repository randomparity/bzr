# 08b-bugs-paging
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: none. Creates: marker-isolated fixtures only.
# shellcheck shell=bash
#
# Exercises --count / --limit / --offset / --paginate / --sort against a
# per-run-unique, marker-isolated fixture set (Test-Design Contract): exact
# counts and ordering are asserted only over this run's own bugs, never the
# shared corpus, and a foreign-marker bug proves the filter discriminates.

# ══════════════════════════════════════════════════════════════════════
# Phase 8b: Bug paging, counting & sorting (marker-isolated)
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 8b: Bug paging / count / sort ─────────────────────"

# Per-run-unique markers (PID + $RANDOM); the two must not be substrings of
# each other, since --whiteboard matches by substring.
_PGMARK="pgtest$$x${RANDOM}"
_PGOTHER="pgother$$x${RANDOM}"
_PG_CREATE=(--product FuncTestProd --component Backend --op-sys Linux --platform PC --description d)

P1=$(make_bug --marker "$_PGMARK" "${_PG_CREATE[@]}" --summary "paging 1")
make_bug --marker "$_PGMARK" "${_PG_CREATE[@]}" --summary "paging 2" >/dev/null
P3=$(make_bug --marker "$_PGMARK" "${_PG_CREATE[@]}" --summary "paging 3")
PX=$(make_bug --marker "$_PGOTHER" "${_PG_CREATE[@]}" --summary "paging foreign")

test_begin "bug-list-paging-help-describes-empty-page" "paging help describes the limit and empty-page rules"
run_bzr_raw query run -h
if assert_success && assert_stdout_contains "Fetch successive pages when the effective limit is positive"; then
    run_bzr_raw bug list --help
    if assert_success &&
        assert_stdout_contains "An empty page means there are no more matches" &&
        assert_stdout_contains "server returns an empty page" &&
        assert_stdout_contains "A zero or unset effective limit uses a single unbounded request per search"; then
        test_pass
    fi
fi

test_begin "bug-list-count-exact-marker-isolated" "bug list --count (exact, marker-isolated)"
run_bzr bug list --whiteboard "$_PGMARK" --count
if assert_success && assert_count 3; then test_pass; fi

test_begin "bug-list-limit-caps-results" "bug list --limit caps results"
run_bzr bug list --whiteboard "$_PGMARK" --limit 2
if assert_success && assert_json_array_length '.' 2; then test_pass; fi

test_begin "bug-list-offset-skips-into-the-page" "bug list --offset skips into the page"
run_bzr bug list --whiteboard "$_PGMARK" --limit 2 --offset 2
if assert_success && assert_json_array_length '.' 1; then test_pass; fi

test_begin "bug-list-zero-limit-rejects-nonzero-offset" "bug list rejects --limit 0 with nonzero --offset"
run_bzr bug list --whiteboard "$_PGMARK" --limit 0 --offset 1
if assert_exit_code 7 &&
    assert_stderr_contains "limit 0 cannot be combined with a nonzero --offset"; then test_pass; fi

test_begin "bug-list-paginate-returns-every-page" "bug list --paginate returns every page"
run_bzr bug list --whiteboard "$_PGMARK" --paginate --limit 2
if assert_success && assert_json_array_length '.' 3; then test_pass; fi

# #462: --progress ndjson streams page/done events on stderr while stdout stays
# the clean 3-element JSON array (proving stdout is unaffected by the flag).
test_begin "bug-list-paginate-progress-ndjson-streams-events-on-stderr" "bug list --paginate --progress ndjson streams events on stderr"
run_bzr bug list --whiteboard "$_PGMARK" --paginate --limit 2 --progress ndjson
if assert_success && assert_json_array_length '.' 3 &&
    assert_stderr_contains '"event":"page"' &&
    assert_stderr_contains '"event":"done"'; then
    _PG_PAGE_COUNT=$(grep -c '"event":"page"' "$BZR_STDERR" 2>/dev/null || true)
    if [[ $_PG_PAGE_COUNT == 3 ]]; then
        test_pass
    else
        test_fail "page event count = ${_PG_PAGE_COUNT:-0}, expected 3"
    fi
fi

test_begin "bug-list-sort-bug-id-order-desc" "bug list --sort bug_id --order desc"
run_bzr bug list --whiteboard "$_PGMARK" --sort bug_id --order desc
if assert_success && assert_json '[.[].id][0]' "$P3" && assert_json '[.[].id][-1]' "$P1"; then test_pass; fi

test_begin "bug-list-sort-bug-id-order-asc" "bug list --sort bug_id --order asc"
run_bzr bug list --whiteboard "$_PGMARK" --sort bug_id --order asc
if assert_success && assert_json '[.[].id][0]' "$P1" && assert_json '[.[].id][-1]' "$P3"; then test_pass; fi

# #1017: the typed order reaches the server over explicit XML-RPC, without
# credentials, and on the Hybrid empty-REST fallback. Summaries are chosen so
# the expected order matches neither ascending nor descending bug id: a
# summary tie (S1, S3) must be broken by the bug_id tie-breaker.
_SOMARK="sorttest$$x${RANDOM}"
S1=$(make_bug --marker "$_SOMARK" "${_PG_CREATE[@]}" --summary "sort b")
S2=$(make_bug --marker "$_SOMARK" "${_PG_CREATE[@]}" --summary "sort a")
S3=$(make_bug --marker "$_SOMARK" "${_PG_CREATE[@]}" --summary "sort b")
_SO_DESC="$S1,$S3,$S2"
_SO_ASC="$S2,$S1,$S3"
_SO_IDS='[.[].id] | map(tostring) | join(",")'

test_begin "bug-list-rest-sort-summary-desc-breaks-ties-by-id" "REST --sort short_desc desc breaks ties by bug id"
run_bzr --api rest bug list --whiteboard "$_SOMARK" --sort short_desc --order desc
if assert_success && assert_json "$_SO_IDS" "$_SO_DESC"; then test_pass; fi

test_begin "bug-list-xmlrpc-sort-summary-desc-breaks-ties-by-id" "XML-RPC --sort short_desc desc breaks ties by bug id"
run_bzr --api xmlrpc bug list --whiteboard "$_SOMARK" --sort short_desc --order desc
if assert_success && assert_json "$_SO_IDS" "$_SO_DESC"; then test_pass; fi

test_begin "bug-list-xmlrpc-sort-summary-asc" "XML-RPC --sort short_desc asc"
run_bzr --api xmlrpc bug list --whiteboard "$_SOMARK" --sort short_desc --order asc
if assert_success && assert_json "$_SO_IDS" "$_SO_ASC"; then test_pass; fi

test_begin "bug-list-xmlrpc-sort-orders-across-pages" "XML-RPC sorted --paginate keeps order across pages"
run_bzr --api xmlrpc bug list --whiteboard "$_SOMARK" --sort short_desc --order desc \
    --paginate --limit 2
if assert_success && assert_json "$_SO_IDS" "$_SO_DESC"; then test_pass; fi

test_begin "bug-list-xmlrpc-sort-anonymous" "XML-RPC --sort without credentials"
run_bzr --server public --api xmlrpc bug list --whiteboard "$_SOMARK" --sort short_desc --order desc
if assert_success && assert_json "$_SO_IDS" "$_SO_DESC"; then test_pass; fi

# REST search answers empty through this fixture, so Hybrid must fall back to
# the live XML-RPC endpoint, which only returns the expected order if bzr
# forwarded it.
_SO_RUNTIME=$(container_runtime)
_SO_CONTAINER=$(bugzilla_container_name)
_SO_REMOTE=/var/www/html/bugzilla/rest-empty-search.cgi
_SO_READY=0
if with_runtime_environment "$_SO_RUNTIME" cp "$SCRIPT_DIR/fixtures/rest-empty-search.cgi" \
    "$_SO_CONTAINER:$_SO_REMOTE" &&
    with_runtime_environment "$_SO_RUNTIME" exec "$_SO_CONTAINER" chmod 755 "$_SO_REMOTE"; then
    _SO_READY=1
fi

test_begin "bug-list-hybrid-fallback-sort-profile" "configure authenticated REST-empty search fixture"
run_bzr config set-server sort-fallback --url "$BZ_URL/rest-empty-search.cgi" \
    --api-key "$API_KEY" --auth-method query_param --email "$ADMIN_EMAIL"
if assert_success; then test_pass; fi

for _so_actor in authenticated anonymous; do
    _SO_ARGS=(--server-url "$BZ_URL/rest-empty-search.cgi")
    if [[ $_so_actor == authenticated ]]; then
        _SO_ARGS=(--server sort-fallback)
        test_begin "bug-list-hybrid-fallback-sort-authenticated" "Hybrid empty-REST fallback forwards --sort with auth"
    else
        test_begin "bug-list-hybrid-fallback-sort-anonymous" "Hybrid empty-REST fallback forwards --sort anonymously"
    fi
    if [[ $_SO_READY -eq 1 ]]; then
        run_bzr -v "${_SO_ARGS[@]}" --api hybrid --retry 0 bug list --whiteboard "$_SOMARK" \
            --sort short_desc --order desc
        if assert_success && assert_stderr_contains "retrying via XML-RPC" &&
            assert_json "$_SO_IDS" "$_SO_DESC"; then test_pass; fi
    else
        test_fail "could not install REST-empty search fixture"
    fi
done
if [[ $_SO_READY -eq 1 ]]; then
    test_begin "fixture-cleanup" "remove REST-empty search fixture"
    if with_runtime_environment "$_SO_RUNTIME" exec "$_SO_CONTAINER" rm -f "$_SO_REMOTE"; then
        test_pass
    else
        BZR_STDOUT='' BZR_STDERR='' test_fail "could not remove $_SO_REMOTE"
    fi
fi

# Discriminating filter: this run's own bug is present, the foreign-marker bug
# is absent — proving --whiteboard actually filters rather than returning all.
test_begin "filter-isolates-own-fixture-present-from-foreign-absent" "filter isolates own fixture (present) from foreign (absent)"
run_bzr bug list --whiteboard "$_PGMARK"
if assert_success && assert_json_exists ".[] | select(.id==$P1)" &&
    assert_json "[.[] | select(.id==$PX)] | length" "0"; then test_pass; fi

# --version filter: two products with distinct, per-run-unique versions prove the
# filter discriminates (present-by-id / absent-by-id). Versions are created via
# `product create --version`, so this needs no container fixture or code change.
_VPA="vpa$$x${RANDOM}"
_VPB="vpb$$x${RANDOM}"
_VVA="va$$x${RANDOM}"
_VVB="vb$$x${RANDOM}"
run_bzr product create --name "$_VPA" --description d --version "$_VVA"
run_bzr component create --product "$_VPA" --name C --description d --default-assignee "$ADMIN_EMAIL"
run_bzr product create --name "$_VPB" --description d --version "$_VVB"
run_bzr component create --product "$_VPB" --name C --description d --default-assignee "$ADMIN_EMAIL"
VBA=$(make_bug --product "$_VPA" --component C --op-sys Linux --platform PC --description d --version "$_VVA" --summary "ver filter a")
VBB=$(make_bug --product "$_VPB" --component C --op-sys Linux --platform PC --description d --version "$_VVB" --summary "ver filter b")

test_begin "bug-list-version-filters-discriminatingly" "bug list --version filters discriminatingly"
run_bzr bug list --version "$_VVA"
if assert_success && assert_json_exists ".[] | select(.id==$VBA)" &&
    assert_json "[.[] | select(.id==$VBB)] | length" "0"; then test_pass; fi

unset _SOMARK S1 S2 S3 _SO_DESC _SO_ASC _SO_IDS _SO_RUNTIME _SO_CONTAINER _SO_REMOTE \
    _SO_READY _SO_ARGS _so_actor
# #1331: metadata is outside unchanged data, including credentialless reads.
test_begin "bug-list-truncation-metadata" "list reports observed continuation metadata"
run_bzr bug list --whiteboard "$_PGMARK" --limit 1 --offset 1
if assert_success && assert_json_array_length '.' 1 &&
    assert_raw_json '.meta.truncated' true && assert_raw_json '.meta.limit' 1 &&
    assert_raw_json '.meta.offset' 1 && assert_raw_json '.meta.next_offset' 2 &&
    assert_stderr_contains 'Showing 1 result(s)' &&
    assert_stderr_contains 'use --paginate from the start for all matches' &&
    assert_stderr_contains 'remove --offset and any saved or URL offset' &&
    assert_stderr_contains '--offset 2 for the next page'; then test_pass; fi

test_begin "bug-list-complete-metadata" "complete list reports false without next cursor"
run_bzr --server public bug list --whiteboard "$_PGMARK" --limit 2 --offset 2
if assert_success && assert_raw_json '.meta.truncated' false &&
    assert_raw_json '.meta.offset' 2 && assert_raw_json '.meta | has("next_offset")' false; then test_pass; fi

test_begin "bug-search-truncation-metadata" "search shares structured paging metadata"
run_bzr bug search --from-url "$BZ_URL/buglist.cgi?status_whiteboard=$_PGMARK&offset=2" \
    --limit 2 --offset 0
if assert_success && assert_raw_json '.meta.truncated' true &&
    assert_raw_json '.meta.offset' 0 && assert_raw_json '.meta.next_offset' 2 &&
    assert_stderr_contains 'Showing first 2 result(s)' &&
    assert_stderr_contains 'remove --offset and any saved or URL offset' &&
    assert_stderr_contains '--offset 2 for the next page'; then test_pass; fi

test_begin "bug-list-ndjson-truncation-event" "NDJSON keeps bare rows and one automatic notice"
run_bzr_raw --server public --output ndjson bug list --whiteboard "$_PGMARK" --limit 1 --offset 1
if assert_success &&
    assert_raw_json 'has("id") and (has("data") | not) and (has("event") | not)' true &&
    assert_stderr_json '.event' truncated && assert_stderr_json '.truncated' true &&
    assert_stderr_json '.limit' 1 && assert_stderr_json '.offset' 1 &&
    assert_stderr_json '.next_offset' 2; then test_pass; fi

unset _PGMARK _PGOTHER _PG_CREATE _PG_PAGE_COUNT P1 P3 PX _VPA _VPB _VVA _VVB VBA VBB
echo ""

# 09c-bug-links
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 9c: Bug Links (relationship graph)
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 9c: Bug Links ───────────────────────────────────────"

# A three-node dependency chain LINK_A -> LINK_B -> LINK_C exercising depth
# bounding (depth 1 vs 2), early termination (a large --depth past the end of
# the chain still terminates), the reverse `blocks` direction, and the relation
# filter. Bugzilla itself rejects circular dependencies, so a true cycle cannot
# be built against a live server; the visited-set / cycle-safety behavior is
# covered by the wiremock unit test in src/commands/bug/links_tests.rs.
LINK_A=""
LINK_B=""
LINK_C=""

test_begin "bug-create-link-node-a" "bug create (link node A)"
run_bzr bug create --product FuncTestProd --component Backend \
    --summary "Link node A" --description "links graph node A" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then
    LINK_A=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-create-link-node-b" "bug create (link node B)"
run_bzr bug create --product FuncTestProd --component Backend \
    --summary "Link node B" --description "links graph node B" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then
    LINK_B=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "bug-create-link-node-c" "bug create (link node C)"
run_bzr bug create --product FuncTestProd --component Backend \
    --summary "Link node C" --description "links graph node C" \
    --op-sys All --platform All
if assert_success && assert_json_exists '.id'; then
    LINK_C=$(jq -r '.id' "$BZR_STDOUT")
    test_pass
fi

test_begin "wire-dependency-chain-a-b-c" "wire dependency chain A->B->C"
if [[ -n "$LINK_A" ]] && [[ -n "$LINK_B" ]] && [[ -n "$LINK_C" ]]; then
    run_bzr bug update "$LINK_A" --depends-on-add "$LINK_B"
    a=$BZR_EXIT
    run_bzr bug update "$LINK_B" --depends-on-add "$LINK_C"
    b=$BZR_EXIT
    if [[ $a -eq 0 ]] && [[ $b -eq 0 ]]; then test_pass; else
        test_fail "chain wiring exits: $a $b"
    fi
else test_skip "no link nodes"; fi

test_begin "bug-links-a-one-hop-single-depth-1-depends-on-record" "bug links A (one hop): single depth-1 depends_on record"
if [[ -n "$LINK_A" ]] && [[ -n "$LINK_B" ]]; then
    run_bzr bug links "$LINK_A"
    if assert_success &&
        assert_json 'length' "1" &&
        assert_json '.[0].id' "$LINK_B" &&
        assert_json '.[0].relation' "depends_on" &&
        assert_json '.[0].direction' "out" &&
        assert_json '.[0].depth' "1"; then
        test_pass
    fi
else test_skip "no link nodes"; fi

test_begin "bug-links-a-recursive-depth-1-still-just-one-hop" "bug links A --recursive --depth 1: still just one hop"
if [[ -n "$LINK_A" ]]; then
    run_bzr bug links "$LINK_A" --recursive --depth 1
    if assert_success && assert_json 'length' "1"; then test_pass; fi
else test_skip "no link nodes"; fi

test_begin "bug-links-a-recursive-depth-2-reaches-c-at-depth-2" "bug links A --recursive --depth 2: reaches C at depth 2"
if [[ -n "$LINK_A" ]] && [[ -n "$LINK_B" ]] && [[ -n "$LINK_C" ]]; then
    run_bzr bug links "$LINK_A" --recursive --depth 2
    if assert_success &&
        assert_json 'length' "2" &&
        assert_json '.[0].id' "$LINK_B" &&
        assert_json '.[0].depth' "1" &&
        assert_json '.[1].id' "$LINK_C" &&
        assert_json '.[1].depth' "2"; then
        test_pass
    fi
else test_skip "no link nodes"; fi

test_begin "bug-links-a-recursive-depth-10-terminates-past-end-of-chain" "bug links A --recursive --depth 10: terminates past end of chain"
if [[ -n "$LINK_A" ]]; then
    run_bzr bug links "$LINK_A" --recursive --depth 10
    # The chain ends at C, so a large depth still yields exactly B (depth 1) and
    # C (depth 2) — traversal stops when the frontier empties, and the root A is
    # never emitted.
    if assert_success &&
        assert_json 'length' "2" &&
        assert_json '[.[].id] | index('"$LINK_A"')' "null"; then
        test_pass
    fi
else test_skip "no link nodes"; fi

test_begin "bug-links-b-relation-blocks-reverse-edge-to-a-direction-in" "bug links B --relation blocks: reverse edge to A (direction in)"
if [[ -n "$LINK_A" ]] && [[ -n "$LINK_B" ]]; then
    # A depends_on B, so B.blocks contains A; the record's direction is "in".
    run_bzr bug links "$LINK_B" --relation blocks
    if assert_success &&
        assert_json 'length' "1" &&
        assert_json '.[0].id' "$LINK_A" &&
        assert_json '.[0].relation' "blocks" &&
        assert_json '.[0].direction' "in"; then
        test_pass
    fi
else test_skip "no link nodes"; fi

test_begin "bug-links-depth-without-recursive-is-a-usage-error" "bug links --depth without --recursive is a usage error"
if [[ -n "$LINK_A" ]]; then
    run_bzr_raw bug links "$LINK_A" --depth 2
    if assert_failure; then test_pass; fi
else test_skip "no link nodes"; fi

test_begin "bug-links-depth-0-rejected-out-of-range" "bug links --depth 0 rejected (out of range)"
if [[ -n "$LINK_A" ]]; then
    run_bzr_raw bug links "$LINK_A" --recursive --depth 0
    if assert_failure; then test_pass; fi
else test_skip "no link nodes"; fi

test_begin "bug-links-nonexistent-root-reports-the-servers-error" "bug links on a nonexistent root reports the server's error"
# #719 moved the root read onto the direct endpoint, which faults where the
# search endpoint returned an indistinguishable empty list. A stock Bugzilla
# answers an absent id with code 101, so this exits 4 exactly as `bug view`
# does on the same id (08-bugs.sh, 08e). Exit 2 stays reserved for a direct
# read that returns an empty result carrying no error payload (ADR 0015).
run_bzr_raw --json bug links 999999999
if assert_exit_code 4 && assert_stderr_json '.error.api_code' "101"; then
    test_pass
fi

test_begin "credentialless-bug-links-a-recursive-depth-2-public-server" "credentialless bug links A --recursive --depth 2 (public server)"
if [[ -n "$LINK_A" ]] && [[ -n "$LINK_C" ]]; then
    run_bzr_raw --json --server public bug links "$LINK_A" --recursive --depth 2
    if assert_success &&
        assert_json 'length' "2" &&
        assert_json '.[1].id' "$LINK_C" &&
        assert_json '.[1].depth' "2"; then
        test_pass
    fi
else test_skip "no link nodes"; fi

# Red Hat Bugzilla returns `duplicates` as bug objects, unlike stock Bugzilla's
# numeric array. Host the captured minimal wire shape inside the same Bugzilla
# container so the real binary exercises vendor-shaped HTTP responses without
# depending on an external production service.
_RH_RUNTIME=$(container_runtime)
_RH_CONTAINER=$(bugzilla_container_name)
_RH_FIXTURE="$SCRIPT_DIR/fixtures/redhat-links.cgi"
_RH_REMOTE=/var/www/html/bugzilla/redhat-links.cgi
_RH_READY=0
if with_runtime_environment "$_RH_RUNTIME" cp "$_RH_FIXTURE" "$_RH_CONTAINER:$_RH_REMOTE" &&
    with_runtime_environment "$_RH_RUNTIME" exec "$_RH_CONTAINER" chmod 755 "$_RH_REMOTE"; then
    _RH_READY=1
fi

test_begin "red-hat-object-valued-duplicate-one-hop" "Red Hat object-valued duplicate: one hop"
if [[ $_RH_READY -eq 1 ]]; then
    run_bzr_raw --json --server-url "$BZ_URL/redhat-links.cgi" --api rest \
        bug links 998
    if assert_success &&
        assert_json 'length' "1" &&
        assert_json '.[0].id' "1117050" &&
        assert_json '.[0].relation' "duplicates" &&
        assert_json '.[0].depth' "1"; then
        test_pass
    fi
else test_fail "could not install Red Hat response fixture"; fi

test_begin "red-hat-object-valued-duplicate-recursive-depth-2" "Red Hat object-valued duplicate: recursive depth 2"
if [[ $_RH_READY -eq 1 ]]; then
    run_bzr_raw --json --server-url "$BZ_URL/redhat-links.cgi" --api rest \
        bug links 998 --recursive --depth 2
    if assert_success &&
        assert_json 'length' "2" &&
        assert_json '.[0].id' "1117050" &&
        assert_json '.[0].depth' "1" &&
        assert_json '.[1].id' "1200000" &&
        assert_json '.[1].depth' "2"; then
        test_pass
    fi
else test_fail "could not install Red Hat response fixture"; fi

# Crash only the direct lookup; search redirects to the live Bugzilla. Both
# commands must recover from a real HTTP 500, including without credentials.
test_begin "http500-search-fallback-profile" "configure authenticated HTTP 500 fixture"
run_bzr config set-server http500-fallback --url "$BZ_URL/redhat-links.cgi/fallback" \
  --api-key "$API_KEY" --auth-method query_param --email "$ADMIN_EMAIL"
if assert_success; then test_pass; fi

for _fallback_actor in authenticated anonymous; do
  _FALLBACK_ARGS=(--server-url "$BZ_URL/redhat-links.cgi/fallback" --api rest --retry 0)
  if [[ $_fallback_actor == authenticated ]]; then
    _FALLBACK_ARGS=(--server http500-fallback --api rest --retry 0)
  fi
  if [[ $_fallback_actor == authenticated ]]; then
    test_begin "http500-search-fallback-view-authenticated" "bug view HTTP 500 fallback with auth"
  else
    test_begin "http500-search-fallback-view-anonymous" "bug view HTTP 500 fallback anonymously"
  fi
  if [[ $_RH_READY -eq 1 ]] && [[ -n "$LINK_A" ]]; then
    run_bzr "${_FALLBACK_ARGS[@]}" bug view "$LINK_A"
    if assert_success && assert_json '.id' "$LINK_A"; then test_pass; fi
  else
    test_skip "search fallback fixture or link root unavailable"
  fi

  if [[ $_fallback_actor == authenticated ]]; then
    test_begin "http500-search-fallback-links-authenticated" "bug links HTTP 500 fallback with auth"
  else
    test_begin "http500-search-fallback-links-anonymous" "bug links HTTP 500 fallback anonymously"
  fi
  if [[ $_RH_READY -eq 1 ]] && [[ -n "$LINK_B" ]]; then
    run_bzr "${_FALLBACK_ARGS[@]}" bug links "$LINK_A"
    if assert_success && assert_json '.[0].id' "$LINK_B" &&
      assert_json '.[0].relation' "depends_on"; then test_pass; fi
  else
    test_skip "search fallback fixture or link nodes unavailable"
  fi

  if [[ $_fallback_actor == authenticated ]]; then
    test_begin "http500-restricted-authenticated" "HTTP 500 fallback keeps read credentials"
  else
    test_begin "http500-restricted-anonymous" "HTTP 500 fallback respects visibility"
  fi
  if [[ $_RH_READY -eq 1 ]] && [[ -n "${RESTRICTED_BUG:-}" ]]; then
    run_bzr "${_FALLBACK_ARGS[@]}" bug view "$RESTRICTED_BUG"
    if [[ $_fallback_actor == authenticated ]]; then
      if assert_success && assert_json '.id' "$RESTRICTED_BUG"; then
        run_bzr "${_FALLBACK_ARGS[@]}" bug links "$RESTRICTED_BUG"
        if assert_success; then test_pass; fi
      fi
    elif assert_exit_code 4 && assert_stderr_json '.error.api_code' "100500"; then
      run_bzr "${_FALLBACK_ARGS[@]}" bug links "$RESTRICTED_BUG"
      if assert_exit_code 4 && assert_stderr_json '.error.api_code' "100500"; then
        test_pass
      fi
    fi
  else test_skip "no restricted bug or fallback fixture"; fi

  for _fallback_command in view links; do
    case "$_fallback_actor/$_fallback_command" in
      authenticated/view)
        test_begin "http500-empty-fallback-view-authenticated" "auth view preserves HTTP 500"
        ;;
      authenticated/links)
        test_begin "http500-empty-fallback-links-authenticated" "auth links preserves HTTP 500"
        ;;
      anonymous/view)
        test_begin "http500-empty-fallback-view-anonymous" "anonymous bug view preserves HTTP 500"
        ;;
      anonymous/links)
        test_begin "http500-empty-fallback-links-anonymous" "anonymous bug links preserves HTTP 500"
        ;;
    esac
    if [[ $_RH_READY -eq 1 ]]; then
      run_bzr "${_FALLBACK_ARGS[@]}" bug "$_fallback_command" 999999999
      if assert_exit_code 4 && assert_stderr_json '.error.api_code' "100500" &&
        assert_stderr_json '.error.message | contains("Extension crash fixture")' "true" &&
        assert_stderr_json '.error.message | contains("search fallback")' "true"; then
        test_pass
      fi
    else test_fail "search fallback fixture unavailable"; fi
  done
done
unset _FALLBACK_ARGS _fallback_actor _fallback_command

if [[ $_RH_READY -eq 1 ]]; then
    test_begin "fixture-cleanup" "remove Red Hat links fixture"
    if with_runtime_environment "$_RH_RUNTIME" exec "$_RH_CONTAINER" rm -f "$_RH_REMOTE"; then
        test_pass
    else
        BZR_STDOUT='' BZR_STDERR='' test_fail "could not remove $_RH_REMOTE"
    fi
fi
unset _RH_RUNTIME _RH_CONTAINER _RH_FIXTURE _RH_REMOTE _RH_READY

echo ""

test_begin "bug-links-public-metadata" "links exposes its cap without a traversal cursor"
run_bzr --server public bug links "$LINK_A"
if assert_success && assert_raw_json '.meta.truncated' false &&
    assert_raw_json '.meta.limit' 1000 && assert_raw_json '.meta | has("offset")' false &&
    assert_raw_json '.meta | has("next_offset")' false; then test_pass; fi

test_begin "bug-links-empty-metadata" "empty links still reports observed truncation"
run_bzr bug links "$LINK_C" --relation depends_on
if assert_success && assert_json_array_length '.' 0 &&
    assert_raw_json '.meta.truncated' false; then test_pass; fi

test_begin "bug-links-ndjson-bare-records" "complete links NDJSON has no notice"
run_bzr_raw --server public --output ndjson bug links "$LINK_A"
if assert_success && assert_stderr_empty &&
    assert_raw_json '.relation' depends_on && assert_raw_json 'has("meta")' false; then test_pass; fi

# ── Field selection (issue #1466) ────────────────────────────────────
test_begin "bug-links-fields-json" "links field selection leaves metadata complete"
run_bzr bug links "$LINK_A" --fields id,relation
if assert_success &&
    assert_json ". == [{\"id\": $LINK_B, \"relation\": \"depends_on\"}]" "true" &&
    assert_raw_json '.meta.truncated' false && assert_raw_json '.meta.limit' 1000; then
    run_bzr bug links "$LINK_C" --relation depends_on --fields id
    if assert_success && assert_json_array_length '.' 0 &&
        assert_raw_json '.meta.truncated' false; then test_pass; fi
fi

test_begin "bug-links-fields-rejected" "links rejects unknown and empty field selections"
run_bzr_raw --json bug links "$LINK_A" --exclude-fields bogus
if assert_exit_code 7 && assert_stderr_json '.error.field' "--exclude-fields"; then
    run_bzr_raw --json bug links "$LINK_A" --fields id --exclude-fields id
    if assert_exit_code 7; then test_pass; fi
fi

test_begin "bug-links-fields-table-warning" "links table output ignores --fields with a warning"
run_bzr_raw --output table bug links "$LINK_A" --fields id
if assert_success && assert_stdout_contains "depends_on" &&
    assert_stderr_contains "--fields"; then test_pass; fi

test_begin "credentialless-bug-links-fields-ndjson" "credentialless links NDJSON field selection"
run_bzr_raw --server public --output ndjson bug links "$LINK_A" --exclude-fields summary,status
if assert_success && assert_ndjson_line_count 1 && assert_stderr_empty &&
    assert_json 'keys | join(",")' "depth,direction,id,relation"; then test_pass; fi

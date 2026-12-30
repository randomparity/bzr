# Test complete saved-query comparisons on the canonical replay

Prove [#1527](../specs/2026-12-30-live-query-diff-design.md) with Python and
the selected CLI. Keep one private configuration across the two helper
processes. Share the existing checkpoint and require both completion markers.

Expected implementation size: 400–680 changed lines (M) — 200–300 probe, 40–80 wiring and guide, 160–300 controls.

## Global Constraints

Keep the pinned bzr-live replay and selected executable on macOS and Linux.
Use standard-library Python, uv 3.13 for the fixture and existing offline
test interpreters. Preserve the functional matrix, smoke and focused runs.

## File map

Under tests/live/ add query_diff.py and test_query_diff.py. Extend release_checks.py
at analysis and cleanup and live_test.py for the private result and safe labels.
Preserve test_receipts.py's independently checked call. Register the new
test in Makefile check-shell. Document #1527 in tests/functional/README.md.
Replace both prior stop markers. No migration, new fixture or workflow.

## Task 1. Carry two complete snapshots through the replay

**Interfaces** — Implement query_diff.exercise(candidate, fixture, env, ids, restore)
after receipts. Return the existing restore callback from release_checks.check_writes
to reuse the same private save. Pass env with the very same ROSA_KEY used by
payments.query at that boundary. Do the same at cleanup without another key read.
Return a digest of the config and two files, carried with the analysis IDs to
query_diff.compare(candidate, fixture, env, ids, scenario_and_digest) at cleanup.
Use the current candidate tuple, isolated environment, journal map and callback.

**Verification** — For the focused entries run
`python3 -B tests/live/test_query_diff.py` and `python3 -B tests/live/test_receipts.py`.
Expect missing probe and acceptance of obsolete markers first, then OK.

- Mode: focused-test. In test_query_diff.py check the saved pair and malformed
  copies. Observations in order are profile setup, whoami, saves, direct pages,
  snapshot counts and files, then two refused comparisons. Match actor, server,
  limit, milestone, ordered exact IDs and UTC times. Reject wrong identity,
  second save or snapshot drift, truncated, repeated or missing rows, mismatched
  stamps or counts. Verify each command receives the checked key in its
  environment alone, including both direct reads and compares at cleanup.
  Vary each refusal's exit, empty stdout and last stderr JSON
  separately. Candidate digests bracket helper calls as in live_test.walkthrough.
- Mode: focused-test. Exercise the controlled baseline, swaps and comment in
  test_query_diff.py. Observe journal, three bugs with history and comments,
  membership before and after edits, comparison and restored evidence. Match
  the expected sets and timestamps item by item. Fail on a wrong later read,
  missing comment, changed history on the comment target, frozen time, wrong
  difference, failed restore, changed journal, restored bug or membership drift.
  Inject failure before restore and with rollback failure too.
- Mode: focused-test. Check cleanup in test_query_diff.py. Compare the digest
  before and after to analysis. Require both direct sets and both comparisons
  to agree with the journal, declared targets and original observations.
  Refuse changed files, bad second query, missing or repeated moves, extra or
  missing retained changes and fabricated times. Ignore repeated event targets.
- Mode: focused-test. Require both markers through live_test.walkthrough with
  either missing alone, first for analysis before resume then for cleanup
  before final success. Cover the positive sequence, private failure labels
  and nonzero propagation. Retain test_receipts.py's refusal before grants.
  Verify check-shell executes the new test in make lint.
- Mode: task-test-not-applicable. The operator guide has no executable reader.

1. Write the controls using temporary files and simulated CLI and fixture
   boundaries. Confirm red, implement the probe, then run both commands again.
2. Under the private run root set up Rosa with config set-server using the
   fixture key by environment name. Save both queries once. Use bug list
   with --paginate --fields id,last_change_time and explicit milestone filters.
   Check query snapshot against those rows and reviewed IDs. For separate
   copies set complete false or drop one bug only. Require exit 7, empty
   stdout and final JSON input error 7 from query compare.
3. For the first three sorted cleanup arrivals run bug update with
   --target-milestone for the seed and exchanges, then comment add --body on
   the third. Read back with collision.observe. Check the controlled query
   result against independently observed times and spec 2. In finally restore,
   compare journal bytes, original observations and files. Refuse either
   failure. Only then permit grants and emit the analysis evidence.
4. Read split_at(scenario, payments.ANALYSIS)[1] and each bug reference's
   name. Resolve retained targets with canonical.PAYMENTS and journal IDs.
   Enforce spec 3 using exact JSON comparison with receipts.exact.
   Require a distinct cleanup marker only after both comparisons succeed.
5. Break a timestamp or marker assertion, confirm failure and restore it.
   Run `make lint && make test`, review and commit. Require
   fresh passing `make functional-test-all` and `make live-canonical` runs on the
   final candidate, including both new stops and cleanup. Disclose the initial
   unexplained Bugzilla 5.0.6 failure (#1614) and subsequent results in both
   the PR and review. Use `python3 -B tests/live/test_packaged.py`
   to check release failure propagation. Keep snapshots inside run cleanup.

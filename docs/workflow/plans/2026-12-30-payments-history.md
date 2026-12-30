# Verify why ten payments bugs left the saved query

Exercise [#1528](../specs/2026-12-30-payments-history-design.md)
in the Python canonical runner. Reuse #1527's snapshots and observations.
Check ordinary visibility separately before the same replay continues.

Expected implementation size: 280–500 changed lines (M) — 100–170 probe, 30–60 wiring and guide, 150–270 offline controls.

## Global Constraints

Use one pinned bzr-live replay and one selected candidate on macOS and Linux.
Keep standard-library Python, uv 3.13 for canonical checks and existing offline
interpreters. Preserve smoke, focused checks and the functional matrix.

## File map

Extend tests/live/query_diff.py and its test_query_diff.py controls for
both evidence paths. In tests/live/release_checks.py pass their completion
evidence to tests/live/live_test.py. Replace both private markers together.
Document #1528 in tests/functional/README.md. Existing check-shell already
runs the suite. No other callers, fixture updates or public changes.

## Task 1. Require both explanations on the saved-query path

**Interfaces** — Keep query_diff.exercise(candidate, fixture, env, ids, restore)
and query_diff.compare(candidate, fixture, env, ids, scenario_and_digest).
Return (token, visibility marker) at analysis and a combined comparisons
and history marker at cleanup. Pass the original token into compare unchanged.
The walkthrough must require both new markers before accepting each stop.

**Verification** — Run `python3 -B tests/live/test_query_diff.py` for the
focused entries. Expect missing commands or outdated markers first, then OK.
Mock only the process and fixture edges, including the reader key store.

- Mode: focused-test. History. In test_query_diff.py exercise the ordinary
  and explained comparisons, direct views and history for ten distinct IDs.
  Observations — read the checked 4.0 baseline and direct list, plain diff,
  4.1 direct list and plain diff, per-ID views and history, explained
  diff and final file digest.
  Agreement — match ordered groups, current state, time and the single
  post-snapshot Rosa edit per mover. The 4.1 list and view timestamps
  must equal the edit time. Ignore order of earlier records.
  Invalidated by — stale, foreign, absent, repeated or changed evidence.
  Refusal — vary a later view ID or milestone, history time, actor or value,
  detail ID, actor, current value, edit time, old or new value, row count,
  bound, changed groups, one 4.1 timestamp and file digest independently.
- Mode: focused-test. Visibility. In test_query_diff.py observe the saved
  journal and original Rosa profile, reader setup and identity, query save,
  direct rows, snapshot confirmation and bytes, both views and histories,
  Rosa update and readback, reader denial and comparison. Recheck files and
  repeat baseline observations after restore.
  Agreement — same endpoint, expected actor for each call, reviewed payments
  IDs visible to Chloe and target timestamp matching Rosa. Only the target
  loses visibility. After restore require the original observations by actor
  including history, direct memberships, file bytes and journal.
  Invalidated by — wrong identity, lost baseline, ineffective restriction,
  false denial, additional details, altered evidence or failed recovery.
  Refusal — vary key, identity, reader list, snapshot, view, history, edit,
  restricted view, denial type, compare payload, envelope and stderr separately.
  Inject single restored observation drift, journal or file drift and rollback
  failure alone or together with a failed comparison.
- Mode: focused-test. Completion. In test_query_diff.py check helper results
  in replay order and require walkthrough to reject the prior analysis or
  cleanup marker alone. Only a verified token and the same 37 IDs continue
  to cleanup. Inject a late helper failure and verify bounded diagnostics.
  Run `python3 -B tests/live/test_packaged.py` for packaged exit and missing
  completion propagation. Expect OK with failed candidates refused.
- Mode: task-test-not-applicable. Operator guide prose has no executable reader.

1. Write the controls, run them red, then extend the existing profile to use
   a separate run-owned home and environment key for chloe-martin. Confirm
   name and API key mode with whoami. Keep Rosa's configuration unchanged.
2. After the existing swap rollback, save OLD for Chloe using the same limit
   and capture helper. Exclude the three already restricted aliases from the
   analysis set per pinned events. Resolve the currency alias in the journal.
   Check the target with receipts.observe. With Rosa run bug update on the
   ID with --groups-add partner-restricted. Check groups and milestone,
   then Chloe's bug adjacency denial (102) and query compare --explain-left.
   Require the exact inaccessible-only result with no extra fields or leaks.
3. In finally use the original restore callback, compare the observations,
   reject either failure using fixed labels and withhold grants on failure.
   Require the visibility marker before grants and at the analysis stop.
4. At cleanup retain the plain comparisons. For OLD use receipts.observe
   on the ten reviewed departures after both plain comparisons. Match the
   edit time to the corresponding 4.1 list and view timestamps. Filter field
   history strictly after each saved stamp. Build each expected visible row with the confirmed edit
   and direct state, mapping empty resolution to null per get_bug_adjacency.
   Compare the full enhanced data via receipts.exact. Propagate history
   completion only after the checks and the original digest verification.
5. Confirm focused green and break a history assertion to prove the tests
   catch it, then restore. Document both cases. Review the diff and run
   `make lint && make test` before committing. Require exit zero, then
   `make functional-test` and `make live-canonical` with both new checks,
   strict verification at four stops and private cleanup. Keep the existing
   180-minute hosted jobs and selected binary. No local checkpoint reuse.

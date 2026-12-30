# Test duplicate discovery in both live runners

Prove #1526 against the [photo pair](../specs/2026-12-30-live-duplicates-design.md).
Share one Python check using the existing authenticated subprocess helper.
Keep journal resolution, restore and replay in their current owners.

Expected implementation size: 260–360 changed lines (S) — 45–65 probe, 45–65 routing, 170–230 tests.

## Global Constraints

Keep the pinned bzr-live project and selected binary on macOS and Linux.
Use standard-library Python with uv 3.11 for focused runs and 3.13 for
canonical replay. Preserve the functional matrix, smoke and existing probes.

## File map

Under tests/live/ extend release_checks.py for the pair and collision.py
for the actor's exit 15 handling. Extend focused.py and live_test.py for
selection, diagnostics and completion. Add test_duplicates.py, update
test_undo.py and test_receipts.py for the combined marker. Register the
offline command in Makefile and explain usage in tests/functional/README.md.
One pair needs no new state or migration. Controls cover both input paths,
invalid capability evidence and both runners refusing missing completion.

## Task 1. Require the original before leaving active triage

**Interfaces** — Add release_checks.duplicates(candidate, fixture, env, ids).
Use the selected (binary, version, digest), fixture path, private environment
with BZ_PORT and journal alias map. Return "duplicates" on success, raise
on failure. Use collision.actor(candidate, fixture / "state", env, "rosa-marin")
and its returned run(*args, code=0, batch=None).

**Verification** — For each focused-test entry run
`uv run --no-project --python 3.11 python -B tests/live/test_duplicates.py`,
`python3 -B tests/live/test_undo.py` and `python3 -B tests/live/test_receipts.py`.
Expect missing check or selection, old marker accepted or new marker refused
before implementation, then OK.

- Mode: focused-test. Pair and empty control in test_duplicates.py.
  Observations in order are journal IDs, whoami, summary lookup, ID lookup
  and no-match lookup, with candidate digest before and after each CLI call.
  Require matching digest, Rosa's API identity and the two matches from
  spec 2. Refuse wrong binary or actor, omission on either lookup alone,
  source leakage, duplicate or invalid IDs, wrong state or summary, partial
  data and nonempty control. Vary extras and order independently.
- Mode: focused-test. In test_duplicates.py distinguish successful empty,
  missing original, unsupported capability and other bad exits. Check the
  last stderr JSON line against exit, type, absent status and matching
  capability. Reject missing, conflicting or malformed evidence and raw
  diagnostic leaks. Check unsupported and missing-original labels through
  live_test.run(probe=True) and focused.stage with private diagnostics.
- Mode: focused-test. In test_undo.py verify focused selection and restore
  before lookup, canonical lookup before save, collision and undo after it.
  Match restored port and journal to the selected project and archive.
  Refuse wrong checkpoint, absent consent, port or journal drift, failed
  check and missing completion in either path. In test_receipts.py refuse
  an obsolete triage marker before analysis. Register test_duplicates.py
  under check-shell and verify execution in `make lint`.
- Mode: task-test-not-applicable. The guide has no executable consumer.
  Exercise its command on a private fixture.

1. Drive the above controls with captured subprocess replies and temporary
   state. Confirm the red results and run them again after these changes.
2. Resolve reviews-my-review-photo-is-sideways and
   reviews-photo-upload-rotates-portrait-pi as distinct positive integers.
   Invoke `bug possible-duplicates` with `--summary` from spec 1, `--id` of
   the source and `--summary bzrnomatchphotocontrol`. Enforce spec 2 by
   membership. On exit 15 require no stdout, final compact JSON error
   unsupported_server_capability and absent Bug.possible_duplicates
   (also permit Bug.get for ID). Fail with a fixed label.
3. Dispatch `duplicates` on focused active triage after verified restore.
   Require its result before success and before canonical check_writes.
   Replace the old canonical marker with `checked duplicates collision undo`
   in emitter and reader. Document both paths. Preserve cleanup on failures.
4. Omit the original for each input separately in the offline controls,
   retaining a plausible peer. Break each lookup check separately to confirm
   refusal tests fail, then restore. Require `make lint && make test` green,
   inspect and commit, then require `make functional-test` green.
5. Run live_test.walkthrough(fixture, env, candidate) with a fresh private
   stack and locked optimized binary as in `make live-canonical`. Record
   the selected port in the private .env before save. Require four boundaries
   and payments 27/10. Set BZR_LIVE_BZR to the absolute walkthrough binary
   path for both focused runs and verify their printed digests match the
   walkthrough candidate. Before cleanup run twice
   `uv run --no-project --python 3.11 python -B tests/live/focused.py
   --fixture "$FIXTURE" --checkpoint active-triage-closed --check duplicates
   --replace`. Require two focused successes and an unchanged bundle.
   Clean only this disposable project even on failure.

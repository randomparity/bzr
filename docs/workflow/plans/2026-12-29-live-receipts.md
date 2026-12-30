# Verify payments receipts against the analysis checkpoint

Prove two accepted moves and a later refusal against the selected candidate.
Use one shared Python standard-library probe and the pinned checkpoint helper.
Keep fixture selection and restoration with the existing runners.

Expected implementation size: 620–740 changed lines (M) — 150–180 for reconciliation,
90–120 for callers and guidance, 380–440 for controls. The first estimate
understated separate channel faults, server traffic and rollback checks.

## Global Constraints

Use the pinned bzr-live fixture and selected bzr, local Docker Compose on
macOS and Linux, uv Python 3.11 for focused checks and 3.13 for canonical.
Preserve smoke, triage, collision, the packaged Linux gate and the mandatory
functional matrix. Add no dependency.

## File map

Within `tests/live/` add `receipts.py` and `test_receipts.py` for the
[spec](../specs/2026-12-29-live-receipts-design.md) criteria 1–3.
Reuse `collision.py` actor, history and time checks. Extend `focused.py`,
`release_checks.py` and `live_test.py` for criterion 3. Replace the
collision-only canonical checkpoint dispatch with one handling both
boundaries. Keep the original candidate and cleanup owners. Register
the controls in Makefile check-shell and document the invocation in
`tests/functional/README.md`.

## Task 1. Check a mixed payments batch and roll back

**Interfaces** — Add `receipts.exercise(candidate, fixture, env, ids, restore)`
with the same inputs as `collision.exercise`. Pass the selected binary,
version and digest tuple, fixture path, isolated environment including
BZ_PORT, canonical alias map and zero-argument restore callback.
Raise on failed proof or rollback. Run this before grants resume.

**Verification** — For each focused test below use
`uv run --no-project --python 3.11 python -B tests/live/test_receipts.py`.
Start with the tests, expect missing probe or invalid selection, then
require OK. Drop a comparison to demonstrate each negative control fails.

- Mode: focused-test. Preview and write evidence in `test_receipts.py`.
  Observations in order are resolved IDs, candidate digest around each
  command, whoami, view and history per ID, server PUT sequence, preview
  and absent file, repeated snapshot and PUT sequence, batch and receipt
  file, post views and histories and PUT sequence. Require exact agreement
  of targets, outcome lists, header, records and deltas per spec 1–2.
  Refuse changed candidate or actor, repeated ID, wrong initial milestone,
  mismatched preview, preview record, created file, preview change or PUT,
  preflight, wrong exit or refusal, missing, extra, swapped or duplicate
  rows on either channel, bad header (including true for version 1),
  duplicate member, false success, null evidence, wrong
  clock, old or new value, field, actor or target, missing or extra history,
  changed peer and absent, extra, reordered or ambiguous PUT (including 5xx). Vary one observation
  at a time, including the second success. Ignore JSON object order.
- Mode: focused-test. Lifecycle and selection in `test_receipts.py`.
  Compare journal bytes before and after restore, then original and
  restored views and histories by ID with history multiplicity preserved.
  Reject changed bytes, changed restored field or history, omitted restore,
  rollback error alone and simultaneous failure. Require safe diagnostics.
  Compare check name to boundary, archive IDs to restored journal and
  Compose port to selected endpoint after restore. Reject mismatched
  selection or consent, journal and endpoint. Compare analysis result to
  expected marker and 37 IDs before cleanup resume. Reject the old marker
  and check that a failed probe cannot reach grants.
- Mode: task-test-not-applicable. The guide is human instructions without
  a machine reader. Exercise its command on the prepared fixture.

1. Write the tests with private temporary state and captured subprocess
   replies, retaining real comparison logic. Run them as above.
2. Resolve the first three sorted aliases of the cleanup arrivals in
   `canonical.PAYMENTS` against the analysis IDs. Use `collision.actor`
   with `rosa-marin`. Record views and sorted histories, and journal file
   bytes under `state/journal/canonical`. Check product, IDs and milestone.
3. Project PUT targets to synthetic position markers with fixed argv via
   `docker compose --project-name` and `exec -T bugzilla`. Use the pinned
   combined access log inside the container. Run from the verified fixture
   directory with its project and environment. Require two HTTP 200s.
   The pinned 5.2 pilot also logged 200 for the invalid milestone. Accept
   that or a definitive 4xx on the last request only with step 4's refusal
   evidence. Reject timeouts, throttling, server errors and other writes.
   Keep raw paths and keys inside the container.
   Compare the baseline sequence to the preview, then require only three
   new entries matching the batch in order.
4. Submit `bug update --from-json - --receipt-file` with a fresh private
   path, first with `--dry-run`, then without it. Use two 4.1 moves and
   a nonexistent milestone. Check the preview and unchanged baseline before
   writing. Require exit 11 and only the third failure of type api, exit 4.
   Compare both sets of ordered records against expectations built from
   the bug reads and `collision.addition`. Check the header and final LF.
   Reject duplicate JSON keys when decoding both channels, including in
   the shared actor reader.
5. Wrap both attempts in a single try/finally. Restore and compare the
   journal and target snapshots. Preserve both failure stages using fixed
   labels. Register these in the existing safe diagnostics.
6. Pair `--check receipts` only with `--checkpoint release-blocker-analysis-closed`
   and `--replace`. Use the verified archive and existing restore callback.
   Generalize `check_collision` to save and restore by event in the same
   private store. Require a new analysis success marker before retaining
   the prior IDs. Update the guide and add the offline command to check-shell.
7. Run the focused controls above and `make lint && make test` to exit zero.
   Inspect the diff and commit the integrated check. Run `make functional-test`.
   Require success from the full `make live-canonical` runner including
   probe restoration, original ten moves and final `live-canonical passed`.
8. With the same candidate and a prepared private project, run twice
   `uv run --no-project --python 3.11 python -B tests/live/focused.py
   --fixture "$FIXTURE" --checkpoint release-blocker-analysis-closed
   --check receipts --replace`. Require `focused only: passed` twice,
   unchanged archive and failure on a deliberately inconsistent receipt.
   To share setup locally, set the private .env port to the selected port
   before saving and run this step after the unmodified four-boundary
   walkthrough, before cleanup. Reclaim only the disposable projects.

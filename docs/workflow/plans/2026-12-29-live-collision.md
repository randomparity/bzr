# Verify the live collision at active triage

Exercise one two-actor edit through both runners. Keep selection and restoration
with each runner. Share the CLI assertions and rollback checks. Use Python
stdlib, uv, bzr and the fixture's checkpoint helper.

Expected implementation size: 455–590 changed lines (S) — 170–210 for the probe, 115–150 for both callers and guidance, 170–230 for controls.

The first estimate omitted the cost of testing independent server replies
and both cleanup failures. The change still covers a single triage decision.

## Global Constraints

Use existing uv Python 3.11 focused and 3.13 canonical, local Docker Compose
on macOS and Linux, the pinned fixture and the selected bzr. Keep the
packaged Linux gate, Intake and smoke intact. Add no dependencies.

## File map

Under `tests/live/` add `collision.py` and `test_collision.py` for criteria 1–3.
Extend `focused.py`, `release_checks.py` and `live_test.py` at their existing
entry points for criterion 3. Explain selection in `tests/functional/README.md`.
Keep the owners of setup and candidate identity unchanged.
Register the new test beside the other live suites in Makefile check-shell.

## Task 1. Check both refusals and restore active triage

**Interfaces** — Add `collision.exercise(candidate, fixture, env, ids, restore)`.
Receive the existing binary/version/digest tuple, fixture path, private
environment with resolved BZ_PORT, canonical alias map and zero-argument
rollback callback. Return normally only after checking both targets again.

**Verification**

- Mode: focused-test. Add evidence and state cases in `tests/live/test_collision.py`.
  A wrong author, missing edit, stale clock, wrong exit or peer write must
  fail the probe. Removing a comparison makes the corresponding case fail.
  Green with `uv run --no-project --python 3.11 python -B tests/live/test_collision.py`.
- Mode: focused-test. Include selection, entry, cleanup and combined failure
  controls in the same file. Expect rejection of the new selection before
  wiring, and a failed restore assertion if rollback is omitted. Check both
  diagnostics through live.run with private stderr noise.
  Green with
  `uv run --no-project --python 3.11 python -B tests/live/test_collision.py`.
- Mode: task-test-not-applicable. Human preparation notes have no executable
  consumer. Follow their steps for live validation.

1. Write and run the controls above first with captured subprocess replies.
2. In `collision.py` check the binary digest and both KeyStore actor identities
   with whoami. Capture argv responses privately with inline loopback server
   and environment keys. Compare sorted history and comment records, views
   and journal file bytes. After a second boundary, submit Priya's summary
   update with comment. Require the later timestamp and exact deltas.
3. Compare stderr error.evidence for flags and stdout data.failed evidence
   for the two-item --from-json array with the observed records. Pass each
   original expect_unchanged_since. Re-read both targets after each attempt.
   Wrap mutations with finally to restore and compare the original snapshots.
4. In `focused.py` allow collision only with active-triage-closed and --replace.
   Bind archive validation, canonical.resolve and both restores to that event.
   Keep Intake selection and rollback intact. Use the checked endpoint.
5. In `release_checks.py` preserve triage reads, then invoke scripts/checkpoint
   save with explicit sibling store and runner state. Exercise the same probe
   with restore from those paths. Require a distinct success marker in
   `live_test.py` before resume. Preserve a fixed combined label on double failure.
6. Update the guide, repeat the focused command twice and inject wrong comment
   attribution and an actual peer write. Require refusal and baseline recovery.
   Verify `BZR_LIVE_BZR="$PWD/target/release/bzr" make live-canonical` after
   `cargo build --locked --release` reaches cleanup and prints `live-canonical passed`.
   Run `make functional-test`, `make lint && make test` to exit zero, review
   the diff and commit the integrated check. Clean only disposable projects.

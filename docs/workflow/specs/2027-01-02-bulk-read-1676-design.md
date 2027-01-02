# Keep bulk read progress private (#1676)

An operator can see restricted bugs while the automation log has a wider
audience. The bulk triage example currently copies three fields to that log.
An operator needs just the bug number to track a sweep.

## Global Constraints

Keep Rust 1.89.0, Bash and jq. Use one operator, one server and a fresh
private sweep. Preserve CLI behavior and the installed three-stage workflow.

## Design and success

In section 2 of `bzr-bulk-triage`, let the existing jq check print
`Read #123` for a matching numeric ID of 123. Using the list ID alone could
report success for the wrong view. Removing progress would leave operators
unable to track reads. Keep the verified ID in the message and replace the
detailed display at its source. No caller needs to change.

The read loop still directs progress to stderr. A successful read puts just
its private directory name on stdout. Keep the full view in both private
copies for selection, preview, the original timestamp guard and recovery.
An incomplete read supplies no handoff. Section 3 remains unchanged.

## Failure model

- Actors and deployments
  - Local operators and agents running the recipe together or in fresh shells,
    including CI jobs that retain console output.
- Invariants and assets at stake
  - Restricted field values stay in the saved view, outside read progress.
  - Read identity, directory handoff and existing guarded updates remain valid.
- Accepted failure classes
  - A later failed read can leave earlier ID messages and private files.
    No successful handoff means these files cannot authorize a write.
- Covered elsewhere
  - CLI errors and dry-run output belong to bzr. The existing collision
    suite covers stale sweeps, selection, guarded writes and recovery.

## Threat model

- No added or widened boundaries. Bugzilla contributors control text in
  returned views. Log readers may lack access to those views.
- Trust bzr for JSON shape, the local tools and the private working directory.
  Match the view ID to the numeric list ID before reporting it. Use a literal
  label. Do not interpolate field text or execute it.
- The operator can already read the files. Compromised accounts and shell
  tracing can expose inputs independently of progress and are outside this fix.

## Evaluation

AI-SPEC. For an operator requesting a sweep, the agent reads bzr list and
view results once per row, keeps decision data private and reports progress
by verified ID. Stop on a failed read. Add no requests or retries.

Run the installed blocks with the collision fixture. Each case blocks on
a mismatch. Phase 18c also exercises a guarded update on live Bugzilla.

| Case | Risk | Required observation |
| --- | --- | --- |
| R1 | 5, captured logs | Both modes show IDs, no field markers, private view intact |
| R2 | 5, wrong view ID | Failed read with no progress for that row or handoff |
| R3 | 4, skipped row | The matching row alone is previewed and written once |
| R4 | 5, later read fails or bug changes | Existing tests prevent partial or stale writes |

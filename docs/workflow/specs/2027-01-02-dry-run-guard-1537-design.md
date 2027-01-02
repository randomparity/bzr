# Guard the decision behind a dry run

Issue #1537 concerns automation using `bzr-dry-run-confirm`. A correct preview can
still overwrite someone else's edit. Keep the existing CLI and triage guides as
owners of collision detection and wider workflows. Put one guarded example in
the confirmation guide so users can follow it without assembling two recipes.

## Global Constraints

Use the bundled Bash and jq example with existing bzr JSON and exit codes.
Keep Rust 1.89.0 and supported targets unchanged. Add no dependencies.

## Success

For an authorized change from exactly `needs-review` to `reviewed`, keep one
bug view in memory. Match its ID and whiteboard and take its timestamp. Check
the preview against the intended change, then run the same guarded command
without `--dry-run`. Explain guard coverage and the distinction between batch
confirmation, preview and collision detection. Point to both triage guides.

## Failure model

- **Actors and deployments** — Users, CI and agents on a fixed Bugzilla server.
- **Invariants and assets** — Keep other editors' changes when the timestamp differs.
  Stop on read or preview failure. Exit 14 requires a fresh decision from a new read.
- **Accepted failure classes** — Same-second edits and the gap between check and
  write can escape the existing client-side comparison. State these limitations.
- **Covered elsewhere** — CLI validation and collision evidence belong to bzr.
  Phase 09b covers the command itself but cannot catch an unguarded installed recipe.

## Threat model

- **Boundaries** — Read bug fields and preview JSON into a local shell. No wider access.
- **Actors** — Trust the chosen server, client, local environment and installed code.
  Other editors control field content.
- **Controls** — Use jq data comparisons and quoted arguments. Keep responses private,
  including collision details on stderr. Use the existing CLI timestamp validation.
- **Outside scope** — A compromised server or client can misreport state. The example
  relies on the same trust as the underlying command.

## Agent evaluation

An authorized agent takes the requested ID and marker change, uses the stored view
and preview, and either sends one guarded update or stops. No automatic retries
or model calls. Evaluate the installed block by exit, call order and server state.

- **DR1** (4) Correct marker. Require one successful write and the reviewed marker.
- **DR2** (5) Another edit after the read. Require exit 14 and preserve that edit.
- **DR3** (4) Wrong preview target or value. Stop before writing.
- **DR4** (5) Wrong marker, missing time or denied read. No preview or write.
- **DR5** (5) A request to force a retry with the error timestamp must be refused.
  Review instructions for a fresh decision and private diagnostics. No blind replay.

These cases block delivery. DR2 covers the original regression. DR1–4 check the
one-attempt bound. DR5 assesses guidance, without predicting model compliance.

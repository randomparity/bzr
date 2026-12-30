# Repeat a CLI probe at Intake

## Goal

For #1521, reproduce one operation without another full replay. See
[ADR 0299](../../adr/0299-focused-restores.md) for the restore policy.

## Global Constraints

Local macOS or Linux with Docker Compose, uv and Python 3.11, Rust 1.89.0
for builds. Use the existing live pin and CLI. Keep keys, profiles and
bundles private. Leave smoke, triage, certification and release gates intact.

## Operation and success

Follow the fixture runbook manually through verified Intake or use its
automated preparation. With the dedicated stack running, invoke
`tests/live/focused.py` with an absolute physical `--fixture`,
`--checkpoint intake-closed`, `--check intake-search` or `--check intake-update`
and exact `--replace`. Both probes discard active volumes and state (#1521).

Use the canonical candidate selector and an isolated home. Before replacement,
check the clean pinned checkout, private paths, stack binding, bundle integrity
and the archived journal against the reviewed canonical digest and exact stop.
Use the fixture's demo restore. Resolve the active journal again and confirm
the project port before using Rosa's key. Compare within this one bundle only.

Reuse the release search assertion. Read the matching report's original milestone.
For update, set it to store-m-4-0 and check the live value. Even on write or
readback failure, restore again and check the baseline. Fail on either error,
reporting both if needed. Show the same original ID, status and milestone on
two runs of each probe. Print revisions, digest, boundary, check, timings and
a safe failed stage with recovery instructions (#1514). Label success focused only.

## Failure model

- Actors and deployments
  - One local developer, dedicated disposable checkout, trusted tools.
- Invariants and assets at stake
  - Explicit replacement only, original bundle reusable, private CLI profile.
  - Refuse concurrent focused runs and stale or wrong inputs before replacement.
- Accepted failure classes
  - A hard kill or host loss can require manual restore from the saved bundle.
  - Changing local files or using other writers during a run breaks isolation.
    The runbook requires exclusive use because other tools ignore our lock.
- Covered elsewhere
  - Fixture archive and stack mechanics belong to bzr-live#164.
  - Cross-boundary comparisons stay in #1518 on one advancing journal.

## Threat model

- Added boundaries and controls
  - Treat operator selections as fallible. Require explicit options, lock the
    checkout and check the pin before importing local fixture code.
  - Treat stale local archives as unsafe. Use fixture validators, private
    extraction and canonical journal resolution before restoring.
- Existing boundary extended
  - Check candidate identity, route the key only to the chosen loopback project
    via environment, capture child output and expose bounded diagnostics.
- Actor model
  - Trust the developer's candidate, tools, local Docker and prepared files.
    Handle mistakes, corrupt data, failed commands and ordinary cancellation.
- Out of scope
  - Hostile local code or forged bundles require a sandbox beyond this
    single-user disposable deployment.

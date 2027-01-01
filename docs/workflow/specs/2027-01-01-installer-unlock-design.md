# Release Unix installer locks despite inherited handles (#1536)

A child starting beside the installer can retain a duplicate PID handle until exec.
Closing the original then leaves a waiter blocked. Predictable installation helps
operators and automation use the CLI's Bugzilla skills.

## Global Constraints

Keep Rust 1.89.0 and existing dependencies. Preserve Windows and shell installer protocols.
Do not retry lock operations or failing tests.

## Handoff

Keep ownership in `src/skills/installer.rs`. On release, take the handle once and
attempt the existing owner check and rename under lock (#1321). Only then unlock
on Unix and close. Apply the same sequence after successful stale acquisition,
including exits on validation or detach failure. A failed acquisition grants no
ownership. Cleanup still requires successful detach and targets only that generation.
Publication failures and drop already use release. Changing only normal release
would leave stale recovery vulnerable to the same delayed handoff.

Retain primary validation, publication, detach and cleanup errors and residual paths.
If explicit unlock fails, warn through tracing and fall back to closing the file.
Continue existing cleanup without misreporting a removed directory as a residue.

## Failure model

- Actors and deployments
  - Local operators, cooperating installers and CI on Unix with advisory file locks.
- Invariants and assets at stake
  - A live owner excludes peers through checked detachment. Preserve successor data.
  - An inherited descriptor must not delay successful release.
- Accepted failure classes
  - OS failures can prevent unlocking or cleanup. Preserve diagnostics for inspection.
  - Concurrent changes can cause refusal. Keep the existing cooperative writer model.
- Covered elsewhere
  - Shell and PowerShell protocols and Windows-specific changes stay with installer maintainers.

## Validation

Keep a cloned owner handle alive and try an independent open file immediately after
release or stale recovery, including failed paths. Reuse successor and cleanup assertions.
Repeat Linux handoff tests with credential command child launches before and after the fix.

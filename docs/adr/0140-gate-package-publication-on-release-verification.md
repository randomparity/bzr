# 0140: Gate package publication on the verified release

## Status
Accepted (2026-12-07).

## Context
Issue #1079 found two publication paths that did not wait for verified
release artifacts. `publish-crates.yml` ran on the same `v*` tag push as
`release.yml` but in its own workflow, so crates.io could publish while the
build, GitHub Release, or installer smoke was still running or had failed. The
`homebrew` job needed only `release`, so the tap bump did not wait for the
installer-smoke matrix. A published crate version cannot be replaced.

## Decision
Every package publisher is a job inside the tag-triggered `release.yml`.
Each publisher (`crates-io`, `homebrew`, and `bottles-merge` through
`homebrew`) waits, directly or transitively, for `preflight`, `release`, and
every `installer-smoke` leg, and carries exactly the stable-only condition
`${{ !contains(github.ref_name, '-') }}` with no status function, and neither
an upstream job nor a step of `preflight`, `release`, or `installer-smoke` sets
`continue-on-error`, so a failed, cancelled, or skipped upstream job skips it.
`publish-crates.yml` is removed; its tag/version check is the existing
`preflight` job. Permissions, secrets,
action pins, the dbus prerequisite, and the dry-run step move unchanged.
`tools/check-release-workflow-gates.sh` (`make check-release-workflow`) fails
when a publisher lacks these gates, when a publishing credential or real
`cargo publish` appears in another workflow, or when `release.yml` gains a
trigger other than pushed `v*` tags.

## Consequences
A release that fails build, release-note validation, or installer smoke
publishes no package. crates.io publication now starts after installer smoke,
so it lands minutes later than before. Re-running failed upstream jobs also
re-runs the skipped publishers that depend on them. A crates.io packaging
error is found after the GitHub Release exists, as before. The gate check
reads this repository's YAML style (single-line `needs`/`if`) and rejects
other forms instead of guessing.

## Considered & rejected
- **Keep `publish-crates.yml` and trigger it with `workflow_run`.** verified:
  GitHub's "Events that trigger workflows" reference (`workflow_run`, read
  2026-12-07) gives `GITHUB_REF` as the default branch, runs only a workflow
  file on the default branch, and fires on `completed` whatever the
  conclusion, so the publisher would need its own conclusion and tag-recovery
  logic.
- **Keep the separate workflow and poll for the Release.** judgment: a timing
  loop duplicating the job graph's own dependency semantics.
- **Gate publishers with a protected environment and reviewers.** judgment:
  adds a manual step and a production settings change the issue excludes.
- **Do nothing.** verified: `release.yml` at 7f267da2 gives `homebrew`
  `needs: release` only, and `publish-crates.yml` there has no dependency on
  the Release workflow.

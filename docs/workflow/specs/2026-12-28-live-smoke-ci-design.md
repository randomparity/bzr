# Live smoke on proposed CLI changes

#1516 adds feedback about the proposed binary before merge. Follow
[ADR 0296](../../adr/0296-advisory-live-smoke.md) and keep the existing
[disposable runner](../../adr/0293-live-test-isolation.md) as the sole
owner of fixture preparation, candidate verification and cleanup.

## Global Constraints

Use GitHub-hosted Ubuntu 24.04 x86-64, contents read only, no supplied secrets,
no saved checkout credentials or fixture artifacts. Pin actions to full commits.
Use the checkout's Rust 1.89.0 toolchain, Docker Compose with wait support,
Python 3 and uv 0.14.0 for the fixture's Python 3.11 environment.
Keep the daily version matrix and companion weekly check unchanged.

## Success

- For PRs into main, fetch full history and check the immutable contributor
  head, including forks. Stage the adapter from the event commit so a PR
  based on an earlier checkout with the target can still run. Use merge parents
  when a fork lacks payload fields. Nightly main and dispatch use the event SHA.
  Refuse a different HEAD before selection or execution.
- Compare base to PR head from their merge base. Only a nonempty diff confined
  to root documentation or docs Markdown may skip, with a visible reason.
  Include both sides of moves. Uncertain classification runs smoke.
- Changes to CLI, dependencies, build, embedded skills (including Markdown),
  harness, pin or workflows run `make live-test`. Scheduled and manual runs
  bypass path selection.
- Surface failure, including setup errors, on the job and summary. Name the
  first failing live stage when available. Include revision, attempt number
  and smoke elapsed time. Keep PRs advisory and other runs strict. Confirm
  that a real failed target surfaces and an inert change skips.

## Failure model

- Actors and deployments
  - Contributors including fork authors, maintainers and the scheduler on hosted runners.
- Invariants and assets at stake
  - Correct tested commit, distinguishable skip and failure, private fixture state.
- Accepted failure classes
  - Extra runs for unfamiliar paths cost one bounded job.
  - Platform cancellation or loss can prevent a summary. Treat it as missing evidence.
- Covered elsewhere
  - Fixture lifecycle and assertion evidence belong to ADR 0293.
  - Required checks and promotion evidence belong to #1519. Full replay belongs to #1518.

## Threat model

- Added boundaries
  - Untrusted PR changes enter a disposable runner through `pull_request`.
    Use read-only checkout, no persisted credentials, caches or secret inputs.
  - Git paths enter selection as NUL-separated bytes. No path is printed or executed.
  - Publish fixed labels and checked identifiers only. Capture target output privately.
- Widened boundary
  - CI now invokes the local live target. Preserve its pin, isolation and cleanup.
- Actors and trust
  - Trust Actions event identifiers, hosted isolation and pinned actions. A contributor
    controls candidate code, including the proposed workflow, on their own PR.
- Out of scope
  - A malicious workflow edit can misreport its own run. Maintainers review changes
    before merging. The advisory check cannot attest to the integrity of its own code.

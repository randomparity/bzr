# 0270. Keep CI timing history on a dedicated branch

## Status

Accepted (2026-12-24), issue #1367.

## Context

ADR 0198 records offline Rust test timings but leaves scheduling and retention
to #1367. GitHub deletes workflow runs after its retention period, and nothing
compares their timings. An earlier attempt validated history in Bash and jq; most of its
blocking review findings came from that hand-written validation.

## Decision

A daily workflow writes two series of JSONL records to the orphan branch
`ci-metrics`: one record per GitHub run, for its latest attempt at collection
time (`ci-YYYY-MM.jsonl`), and one offline Rust measurement per day (`rust-YYYY-MM.jsonl`, the ADR 0198 schema).
Existing lines are never rewritten.

`xtask ci-timing` owns GitHub payload parsing, history parsing, deduplication by
run ID and attempt, comparison and the report. Serde types define the accepted
shapes. Shell runs `gh` and `git` only.

The collecting job builds and runs repository code with a read-only token. A
second job, limited to the schedule on main, holds `contents: write`; it checks
out the publication script and appends data files, and builds nothing. It
confirms that the branch tip is still the one that the collecting job read, commits
on top of it and pushes without force. A moved or invented tip therefore fails the
publication.

A failed run is recorded and shown. It is not compared, used as a baseline, or
turned into a timing alert, because the source workflow already reports it.

## Consequences

- The record fields and the branch layout are a persisted contract. A changed
  shape needs a new `schema_version` and a reader for the old one.
- Runs beyond the latest 20 per workflow in one day are not recorded, and neither
  is an attempt that was re-run before collection.
- Renaming a job, step or runner label starts a new series, and so does a new
  action pin in an unnamed `uses:` step.
- Monthly files keep each file far below GitHub's 100 MiB limit.

## Considered & rejected

- **Validate in Bash and jq.** judgment: the operator restarted the work to
  remove this; types carry the same rules with less code.
- **Commit history to main.** judgment: daily data commits would pass through
  the pull request checks and clutter the code history.
- **Workflow artifacts or cache as storage.** verified: docs.github.com
  (2026-12-24), "Configuring the retention period for GitHub Actions artifacts
  and logs": at most 90 days for public repositories; "Dependency caching":
  entries without access for 7 days are removed. A longer pause of the daily job
  would delete the whole history.
- **One job for collection and publication.** judgment: the write token would be
  available while dependency build scripts and tests run.
- **Leave timings unrecorded.** judgment: it does not meet #1367.

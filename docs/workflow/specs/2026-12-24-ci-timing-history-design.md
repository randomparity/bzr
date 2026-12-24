# CI timing history

Authority: #1367, WORK:SCOPE q1367-4fbc72f6. Decision record:
[ADR 0270](../../adr/0270-ci-timing-history.md). Excluded: per-test profiling and
charts (owner #1348); narrowed from issue: none.

## Components

| Component | Responsibility |
| --- | --- |
| `xtask/src/ci_timing/` | Parse GitHub payloads and history, compare, report |
| `tools/ci-timing-history.sh` | Run `gh` to fetch payloads and `git` to read and append the branch |
| `.github/workflows/ci-timing.yml` | Schedule, permissions, order of steps |
| `xtask/src/test_runtime/` | Unchanged owner of the offline Rust measurement; stricter commit check |

`ci_timing` reuses `Outcome`, `median`, Markdown escaping and create-new output
from `test_runtime`. No code moves and no caller migrates. There is no new
dependency.

## Command

`xtask ci-timing --api DIR [--history FILE] --jsonl OUT --markdown OUT`

`DIR` holds `run-<id>-<attempt>.json` and `jobs-<id>-<attempt>.json` for each
fetched run. The command writes records for runs that history lacks to `OUT`, and
a report to the Markdown file. Both outputs must be new files. Exit status is 0
clean, 1 warning, 2 timing error or invalid input. Invalid input creates no
output.

## Record

One line per run attempt: `schema_version` (1), `workflow` (the workflow path,
one of the two tracked files), `run_id`, `attempt`, `commit`, `started_at`
(epoch seconds of the attempt), `conclusion`, and `jobs`. A job has `name`,
`labels`, `conclusion`, `seconds` and `steps`; a step has `name`, `conclusion` and
`seconds`. `seconds` is null when GitHub gives no complete interval.

## Rejected input

Input comes from the GitHub API and from lines this tool wrote. The tool
rejects the following and stops there:

1. JSON that does not fit the types: missing fields (a nullable field must be
   present), wrong types, a conclusion or
   workflow outside the known set, a timestamp not in GitHub's
   `YYYY-MM-DDTHH:MM:SSZ` form. Unknown fields are ignored in API payloads and
   rejected in history.
2. A run that is not completed, not on main, or not from the tracked event
   (`push` for `ci.yml`, `schedule` for `functional-tests.yml`).
3. A run without its jobs file, a jobs page whose count is below `total_count`,
   and a directory with no run at all.
4. A blank commit identifier, in both record types.
5. In history: another `schema_version`, or the same run and attempt twice.

A null job or step conclusion is GitHub data and is stored; it is never a sample.
A missing timestamp or an end before its start gives a null duration.

## Comparison

A series is one workflow, job name and label list, plus a step name for steps.
For each newly recorded run, the baseline of a series is the median of up to 14
successful samples from successful runs that started earlier, newest first. It
needs 5 samples. With `d` as the absolute difference from the baseline:

- error when `d` is above 60 s and above 50% of the baseline;
- otherwise warning when `d` is above 30 s and above 25% of the baseline.

The same limits apply to faster runs. A run that did not succeed is listed with
its conclusion and durations and is not compared.

The report has one section per workflow and one table per new run. The table has
a row for each job, and for each step with an alert. The Rust measurement keeps
its own report and its ADR 0198 thresholds.

## Workflow

Schedule `37 8 * * *` and `workflow_dispatch`; Ubuntu 24.04, Rust 1.89.0,
SHA-pinned actions; one concurrency group per event, without cancellation.

`collect` (`contents: read`, `actions: read`): check out, install, fetch
dependencies, build xtask, read the branch, fetch the latest 20 completed runs
per workflow with their jobs, run `ci-timing`, run `test-runtime collect`
with context label `github-ubuntu-24.04` (and `--history` only when Rust records
exist, because it rejects an empty file), write both reports to the summary, upload the new records, and fail last if
either tool reported an error. Warnings do not fail it.

`publish` (`contents: write`): runs only for the schedule on main and only when
records were uploaded, including after a timing error. It checks out the script,
downloads the records and appends them on the tip that `collect` read.

## Failure model

1. Actors and deployments
   - The scheduled workflow on main in this repository; a maintainer's manual
     run; a developer who replays saved payloads locally.
2. Invariants and assets at stake
   - Published history lines are not changed, lost or duplicated.
   - The write token is not present where repository code or dependencies build.
   - A timing error is visible as a failed workflow run.
3. Accepted failure classes
   - Hosted-runner speed varies, so false alerts are frequent with the approved
     limits. In a replay of the 40 runs saved on 2026-12-24, 12 of the 23 compared
     runs reached the error level. A lasting change keeps alerting until the median
     moves, about 7 runs. An alert blocks nothing.
   - More than 20 runs of one workflow between two daily runs: the oldest are
     not recorded. The cost is fewer samples.
   - An attempt that was re-run before collection is not recorded; GitHub lists
     only the latest attempt.
   - A GitHub or network failure fails the run; the next day covers the gap.
   - The first publication compares up to 20 past runs and may alert on them.
   - Two jobs, or two steps of a job, with one name are compared with the first
     of that name. The tracked workflows have no such names today.
   - History changed by hand on the branch, beyond the rejected list above, is
     not detected. Only maintainers and this workflow can push there.
   - A re-run of `publish` alone after a later publication fails on the moved
     tip; the operator re-runs the whole workflow.
4. Covered elsewhere
   - Correctness of the Rust measurement: ADR 0198 and its tests.
   - Workflow syntax and permission checks: actionlint and zizmor, ADR 0161.
   - Per-test profiling and charts: #1348.

## Threat model

1. Boundaries added: API payloads and branch history into `xtask`; collected
   records into the publishing job; the publishing job into `ci-metrics`.
2. Actors: someone who controls a job name or commit already merged to main; a
   compromised dependency that runs in `collect`. Pull requests and forks do not
   reach either tracked run list or this workflow. Trust rests with main's
   reviewed content and with GitHub.
3. Controls: typed parsing; Markdown escaping of names; run IDs come from `gh`
   as numbers, and file paths use only them; `collect` has a read-only token and
   keeps no Git credential; `publish` builds nothing, stops unless the tip from
   `collect` is the current tip of `ci-metrics`, refuses symbolic links, and appends
   two named files without evaluating their content; the push is not forced.
4. Out of scope: a compromised `collect` can add false timing lines to
   `ci-metrics`. Nothing executes that branch, and the lines can be reverted.

## Validation

Rust fixtures cover each rejected class, null durations, deduplication, both
threshold limits in both directions, the 5 and 14 sample limits, series
separation and failed runs. Script fixtures use a local bare repository: first
publication, append with an unchanged prefix, a moved tip, and an absent branch.
Existing test-runtime tests gain the blank-commit and late-failure cases. A
read-only replay of the current 40 runs proves the real payload shapes. The
workflow itself is not dispatched during development.

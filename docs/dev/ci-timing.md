# CI timing history

The [CI Timing workflow](../../.github/workflows/ci-timing.yml) runs daily at
08:37 UTC. It records two series and compares new values with earlier ones:

- job and step durations of the latest 20 completed `ci.yml` pushes to main and
  the latest 20 scheduled `functional-tests.yml` runs, read from GitHub;
- one offline measurement of the Rust test targets, described in
  [test-runtime.md](test-runtime.md).

The run summary shows both reports. The workflow blocks no pull request.

## Alerts

For GitHub durations the baseline is the median of up to 14 earlier successful
samples of the same job, runner labels and step. It needs 5 samples.

| Level | Difference from the baseline, slower or faster | Effect |
| --- | --- | --- |
| Warning | more than 25% and more than 30 s | shown in the summary |
| Error | more than 50% and more than 60 s | also fails the workflow |

Each run is compared once, when it is first recorded. A failed run is listed but
never compared or used as a sample. Hosted runners vary, so check the job's own
log before you act on an alert. A lasting change keeps alerting for about 7 runs,
until the median follows it. The Rust measurement has its own limits.

A manual run (`workflow_dispatch`) compares in the same way but publishes
nothing. Only the scheduled run on main can write.

## Stored records

The orphan branch `ci-metrics` holds `ci-YYYY-MM.jsonl` and
`rust-YYYY-MM.jsonl`, by month of publication. Lines are only appended. Each
line in a CI file is one run attempt with its jobs and steps; durations are whole
seconds, or null when GitHub reported no complete interval.
[ADR 0270](../adr/0270-ci-timing-history.md) records the contract.

An invalid stored line stops its own series and fails the workflow; the other
series is still recorded. To repair the branch, delete the line in a new commit
on `ci-metrics`.

If only the publishing job is re-run after a newer publication, its push is
rejected. Re-run the whole workflow instead.

## Replay locally

These commands read GitHub and the branch and change neither. They need an
authenticated `gh`:

```sh
work=$(mktemp -d)
bash tools/ci-timing-history.sh fetch randomparity/bzr "$work/api"
bash tools/ci-timing-history.sh read https://github.com/randomparity/bzr.git "$work/history"
cargo run --locked --quiet -p xtask -- ci-timing --api "$work/api" \
  --history "$work/history/ci.jsonl" --jsonl "$work/new.jsonl" --markdown "$work/report.md"
```

Exit status is 0 clean, 1 warning, and 2 timing error or invalid input. Invalid
input creates no output file.

`cargo test --locked -p xtask ci_timing` and
`bash tools/ci-timing-history-tests.sh` run the fixtures.

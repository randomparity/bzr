# Offline Rust test runtime measurement

The internal xtask tool separates a locked workspace build from repeated native
test-executable execution. It requires the repository's Rust 1.89 toolchain,
cached Cargo dependencies, and the normal `make setup` prerequisites. It does
not fetch dependencies during collection or schedule/publish measurements.

A prebuilt collector belongs to the checkout that compiled it. Collection rejects
another checkout before creating outputs; rebuild xtask in the desired checkout.

From the workspace root, select fresh output files in an existing directory:

```sh
cargo run --locked --offline --quiet -p xtask -- test-runtime collect \
  --context local-development --jsonl target/run.jsonl --markdown target/run.md
make test-runtime ARGS='compare --input target/run.jsonl --markdown target/comparison.md'
make test-runtime-test
```

Collection may also take `--history target/prior.jsonl`. History is read-only
JSONL with earlier complete records in increasing timestamp order. Future
timestamps are rejected before collection starts. `compare`
runs no tests; omit `--history` to inspect the current record as a warmup.
Choose a new output path on rerun: existing files, links and directories are
errors, and interruption can leave partial newly created files. Invalid or
incomplete JSONL is rejected rather than used as a baseline.

The default performs one discarded warmup and five measured runs per target.
Targets execute sequentially; the recorded available CPU parallelism determines
the fixed libtest thread count. This costs roughly six executable-suite runs,
plus build and doctest checks. `collect --runs 1` provides a shorter real
verification with one warmup and one measurement; its context differs from
the five-run series. This expensive command is not a routine lint/test gate.

Build elapsed includes Cargo incremental checking/linking and depends on cache
state. It is recorded once and is not treated as compiler CPU time. Executable
medians use monotonic subprocess wall time. Doctests are checked separately
once; their elapsed includes compilation and execution, and is excluded from
execution-only medians. Passed, ignored and filtered counts remain visible for
both executable and doctest targets, including zero-test harnesses.

Schema version 1 stores one invocation per JSONL line: commit, timestamp,
context, build/check elapsed, target identities/counts/raw samples/medians,
doctest coverage, and `failure` (null for a completed measurement). Nullable
fields must be present, including explicit nulls. A measurement
failure may contain partial coverage but is not a timing baseline. Raw child
output, local executable paths and environment values are not serialized.

Comparison partitions by explicit context label, OS/architecture, exact
Rust/Cargo versions, thread count and repetition/build policy. Selected compiler
steering environment variables are fingerprinted. Change your context label
when machine resources, Cargo configuration, or other relevant environment
changes; the tool does not infer hardware equivalence. Commit identifies the
revision and does not partition history. Only successful compatible measurements
form baselines; the latest successful inventory also catches missing targets
and reduced passed or total passed+ignored+filtered counts immediately.

Timing comparison requires five prior observations and uses the last ten
per-series medians. The entry threshold is the maximum of 10% of the baseline
median, 0.1 seconds, and three scaled median absolute deviations
(`3 × 1.4826 × MAD`). A first material slowdown warns; a second consecutive
slowdown errors. Speedups warn. Hysteresis holds an entered direction until its
change falls below half the entry threshold. New targets or insufficient history
warn as warmup. These signals indicate changes, not their cause; contention
still matters. Failed or malformed input and missing coverage are errors.

Timing samples with more passed or total tests than the current target are
excluded. A reduced suite must warm up a compatible timing history rather
than being labelled a speedup; the initial count drop still errors immediately.
Count increases may compare against prior smaller suites.

Direct xtask exit statuses are 0 clean, 1 warning and 2 error. `make` converts
nonzero recipe statuses to its own failure status; automation needing the exact
distinction should invoke the built `target/debug/xtask test-runtime ...`.
Collection can produce valid measurements and return a warmup warning. An
operator must interrupt a hung test; the tool adds no subprocess timeout.

The daily schedule, stored history and publication are described in
[ci-timing.md](ci-timing.md).
The persisted contract is recorded in [ADR 0198](../adr/0198-offline-test-runtime-records.md).

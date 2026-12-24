# CI timing history implementation plan

Goal: record and compare CI, functional and offline Rust timings daily on the
`ci-metrics` branch.

Architecture: `xtask ci-timing` turns saved GitHub payloads and history into new
records and a report. One Bash script runs `gh` and `git`. One workflow joins
them, with collection and publication in separate jobs.

Tech stack: Rust 1.89.0, serde, serde_json, clap, anyhow (all present in
`xtask/Cargo.toml`); Bash; GitHub Actions.

Spec: [design](../specs/2026-12-24-ci-timing-history-design.md).
ADR: [0270](../../adr/0270-ci-timing-history.md). Branch:
`feat/ci-timing-history-1367`; BASE_BRANCH: main.

Expected implementation size: 1100–1300 changed lines (L) — about 420 Rust, 380 Rust tests, 230 script and script tests, 130 workflow, 70 docs.

## Global constraints

- Rust 1.89.0; no new dependency; Ubuntu 24.04 in the workflow.
- Actions reuse the pins on main: checkout `3d3c42e5aac5ba805825da76410c181273ba90b1`
  (v7.0.1), rust-toolchain `d915a31d3cb64096b97269d1c7dd6373c82e7d31` (v1),
  upload-artifact `cf430e030ddbb5b0abf93d22962f4752f3646cd9` (v7),
  download-artifact `9000827ccba6bdab643e8b6fd33ac0654aef8333` (v8).
- Schedule 08:37 UTC; latest 20 runs; baseline 5 to 14 samples; warning above
  25% and 30 s; error above 50% and 60 s; both directions.
- Tests live in sibling `*_tests.rs` files. Shell passes shellcheck and
  `shfmt -ln bash -i 2`.
- Never dispatch the workflow or push `ci-metrics` during development.
- Guardrails: `make lint`, `make test`, `make check-actionlint`,
  `make check-zizmor`, `make functional-test`.

The tasks share one record contract, so one session implements them in order.
Rollback for each task is a revert of its commit; no task changes stored data.

## Task 1: Stricter test-runtime history

Files: `xtask/src/test_runtime/record.rs`, `record_tests.rs`, `report_tests.rs`.

Verification
- Contract: a blank commit is rejected by the reader. Mode: focused-test.
  `test_runtime_record_rejects_blank_commit_in_history` puts the blank commit in
  the first of two otherwise valid lines. Red: accepted `" \t"`. Green:
  `make test-runtime-test`.
- Contract: a late failure suppresses comparison. Mode: focused-test.
  `report_tests.rs` builds five prior runs at 1 s and a current target at 10 s;
  it first asserts that the run alerts, then sets `failure` and asserts rows,
  counts and the error remain without baseline, delta or speed text. The
  behavior exists, so prove the test by removing the early return in
  `comparison::compare`, seeing it fail, and restoring the line.

Steps: write both tests; run and see the first fail; change
`!self.commit.is_empty()` to `!self.commit.trim().is_empty()`; run green; commit
`fix(test): reject blank commits in runtime history`.

## Task 2: `ci_timing` records and GitHub parsing

Files: create `xtask/src/ci_timing/{record,github}.rs` with sibling tests and
fixtures built in `test_helpers.rs`; declare the module in `xtask/src/main.rs`.

Interfaces

```rust
// record.rs; every struct has #[serde(deny_unknown_fields)], and every Option field
// has #[serde(deserialize_with = "Option::deserialize")] so that it must be present
pub enum Workflow { Ci, Functional } // serde names are the two workflow paths
pub enum Conclusion { Success, Failure, Neutral, Cancelled, Skipped, TimedOut,
                      ActionRequired, Stale, StartupFailure } // snake_case
pub struct Commit(String);           // #[serde(try_from = "String")], not blank
pub struct RunRecord { pub schema_version: u32, pub workflow: Workflow,
    pub run_id: u64, pub attempt: u32, pub commit: Commit, pub started_at: u64,
    pub conclusion: Conclusion, pub jobs: Vec<Job> }
pub struct Job { pub name: String, pub labels: Vec<String>,
    pub conclusion: Option<Conclusion>, pub seconds: Option<u32>, pub steps: Vec<Step> }
pub struct Step { pub name: String, pub conclusion: Option<Conclusion>,
    pub seconds: Option<u32> }
impl RunRecord { pub fn key(&self) -> (u64, u32) }
pub fn read_history(text: &str) -> Result<Vec<RunRecord>>
// github.rs
pub fn load(dir: &Path) -> Result<Vec<RunRecord>>
```

`load` finds `run-<key>.json` files, reads the matching `jobs-<key>.json`, checks
status, branch, event and `total_count`, and converts. A private `Timestamp(u64)`
with `#[serde(try_from = "String")]` parses the fixed form: check the 20 bytes
against the pattern, check field ranges, then count days from the civil date:

```rust
let (y, m) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1 - 719_468;
```

`seconds` is `completed.checked_sub(started)` when both exist and it fits `u32`.

Verification
- Contract: accepted payload conversion and null durations. Mode: focused-test.
  `ci_timing_loads_runs_with_job_and_step_durations`.
- Contract: rejected payload classes 1 to 3 of the spec. Mode: focused-test.
  `ci_timing_rejects_payloads_outside_the_contract` mutates one field at a time.
- Contract: history classes 1, 4 and 5. Mode: focused-test.
  `ci_timing_rejects_history_outside_the_contract`, with one removed nullable field.
- Red for all: the module does not exist. Green:
  `cargo test --locked -p xtask ci_timing --quiet`.

Commit `feat(ci): parse and compare GitHub run timings` with Tasks 3 and 4, because the
binary crate reports unused code until the command calls it.

## Task 3: Comparison and report

Files: create `xtask/src/ci_timing/{comparison,report}.rs` with sibling tests.
Consumes `RunRecord` and `test_runtime::{comparison::Outcome, record::median,
report::escape}`, made `pub(crate)`.

```rust
pub struct Row { pub series: String, pub conclusion: Option<Conclusion>,
    pub seconds: Option<u32>, pub baseline: Option<f64>, pub level: Outcome }
pub struct RunReport<'a> { pub run: &'a RunRecord, pub rows: Vec<Row> }
pub fn compare<'a>(new: &'a [RunRecord], history: &[RunRecord]) -> Vec<RunReport<'a>>
pub fn outcome(reports: &[RunReport]) -> Outcome
pub fn markdown(reports: &[RunReport]) -> String

fn level(seconds: u32, baseline: f64) -> Outcome {
    let change = (f64::from(seconds) - baseline).abs();
    if change > 60.0 && change > 0.5 * baseline {
        Outcome::Error
    } else if change > 30.0 && change > 0.25 * baseline {
        Outcome::Warning
    } else {
        Outcome::Clean
    }
}
```

`compare` sorts new runs by workflow, `started_at` and key. For each one it
collects earlier successful runs of that workflow from history and the new runs,
newest first. A sample matches job name and labels, then step name, and needs a
success conclusion and a duration. The first 14 samples form the median; fewer
than 5 give no baseline. All jobs become rows; steps become rows only above
`Clean`.

Verification, all `Mode: focused-test`, same green command, red before the module
exists:
- `ci_timing_limits_need_both_parts_in_both_directions`: 100 s baseline with 130,
  131, 160, 161, 70, 69, 40, 39; 1000 s with 1250, 1251, 1500, 1501; 20 s with 45.
- `ci_timing_baseline_uses_five_to_fourteen_successful_samples`: 4 and 5 samples;
  15 older outliers behind 14 samples; failed runs between them.
- `ci_timing_separates_series`: other workflow, label list and job name.
- `ci_timing_failed_run_is_shown_without_comparison`.
- `ci_timing_report_escapes_names_and_lists_alerting_steps`.

## Task 4: Command

Files: create `xtask/src/ci_timing/mod.rs`, `mod_tests.rs`; edit
`xtask/src/main.rs`; make `test_runtime::fresh_output` and the items that Task 3
uses `pub(crate)` in `test_runtime/{mod,comparison,record,report}.rs`.

`Args { api: PathBuf, history: Option<PathBuf>, jsonl: PathBuf, markdown: PathBuf }`
and `pub fn execute(args: &Args) -> u8`. Load both inputs, drop runs whose key is
in history or already seen, compare, then create both outputs. Map `Outcome` to
0, 1, 2; print an error as `ci-timing: {error:#}` and return 2.

Verification, `Mode: focused-test`, same green command:
- `ci_timing_records_each_run_once`: a second call with the first output as
  history writes an empty file and returns 0.
- `ci_timing_invalid_input_creates_no_output`.
- `ci_timing_returns_error_status_and_still_writes_records` for a 161 s job after
  five 100 s runs.

Then replay the saved payloads of the current 40 runs twice and record row
counts, sizes and alerts.

## Task 5: Branch script

Files: create `tools/ci-timing-history.sh` and `tools/ci-timing-history-tests.sh`;
run the test from `check-shell` in `Makefile`.

```bash
open_tip() { # remote sha dir: an empty sha leaves a new, unborn branch
  git init --quiet "$3"
  if [[ -n $2 ]]; then
    git -C "$3" fetch --quiet --depth=1 "$1" "$2"
    git -C "$3" checkout --quiet --detach FETCH_HEAD
  fi
}
```

- `read REMOTE DIR` prints the tip from `git ls-remote`, empty when the branch is
  absent, and writes `DIR/ci.jsonl` and `DIR/rust.jsonl` from the monthly files.
- `fetch REPOSITORY DIR` queries `branch=main&status=completed&per_page=20` with
  `event=push` for `ci.yml` and `event=schedule` for `functional-tests.yml`, using
  `gh api --jq '.workflow_runs[] | "\(.id) \(.run_attempt) \(tojson)"'` and saves
  each run and `actions/runs/ID/attempts/N/jobs?per_page=100`.
- `publish REMOTE BASE DIR` opens `BASE`, appends each non-empty `DIR/ci.jsonl` and
  `DIR/rust.jsonl` to the file of the current UTC month, commits with a
  bot identity passed through `git -c`, and runs
  `git push REMOTE HEAD:refs/heads/ci-metrics` without force.

Verification: contract: branch reads and publication. Mode: focused-test. The
test uses a bare repository through `file://`: absent branch gives an empty tip and
empty files; first publication creates one root commit; the second keeps the old
bytes as a prefix and adds one commit; a stale base and an empty base on an
existing branch both fail and leave the tip unchanged; a failing remote makes
`read` fail. `fetch` runs against a stub `gh` that serves runs only for
the two expected queries. The test ignores the user's Git configuration. Red: the script
does not exist. Green: `bash tools/ci-timing-history-tests.sh`.

Commit `feat(ci): read and append the metrics branch`.

## Task 6: Workflow and documentation

Files: create `.github/workflows/ci-timing.yml`, `docs/dev/ci-timing.md`; edit
`tools/check-workflow-toolchains.sh`, `tools/check-workflow-toolchains-tests.sh`,
`docs/dev/test-runtime.md`.

The workflow follows the spec section "Workflow". Both tools run under
`continue-on-error: true` with `status=0; tool || status=$?; ((status <= 1))`, so
later steps still summarize and upload.
`test-runtime collect` gets `--history` only when `rust.jsonl` is not empty; the
last step fails unless both step outcomes are `success`. `publish` has this condition:

```yaml
if: >-
  !cancelled() && github.event_name == 'schedule' &&
  github.ref == 'refs/heads/main' && needs.collect.outputs.records != ''
```

It runs `gh auth setup-git` and then the script with `BASE` from
`needs.collect.outputs.base`.

Verification
- Contract: Rust 1.89.0 in the new workflow. Mode: focused-test. Add
  `ci-timing.yml 1.89.0 1` to the toolchain guard and its mutation test. Red: the
  guard fails without the workflow file. Green: `make check-release-workflow`.
- Contract: workflow syntax, permissions and pins. Mode: focused-test.
  `make check-actionlint check-zizmor`. Red: replace one pin with a tag and see
  zizmor fail, then restore it.
- Contract: one write permission, held by a job limited to the schedule on main.
  Mode: focused-test. `tools/ci-timing-history-tests.sh` reads the workflow. Red:
  remove the event condition and see it fail, then restore it.
- Contract: developer documentation. Mode: task-test-not-applicable: no program
  reads the document.

Commit `ci: record timings daily`.

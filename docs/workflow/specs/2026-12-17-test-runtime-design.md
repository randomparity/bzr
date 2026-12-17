# Offline Rust test runtime measurement

Authority: #1366, WORK:SCOPE q1366-c1982d07, operator decisions “Use Rust in
xtask” and “Approve five measured runs plus warmup”. Exclusion: scheduling and
publication belong to #1367; narrowed from issue: none.
See [ADR 0198](../../adr/0198-offline-test-runtime-records.md).

## Scope and architecture

Add `xtask test-runtime collect` and `xtask test-runtime compare`, Makefile
entry points and developer documentation. Keep Rust 1.89 and existing xtask
ownership; no product CLI change, workflow edit, or caller migration.
Add direct serde/serde_json dependencies using versions already locked in the
workspace. The implementation uses record/parser, collector, comparison and
report modules with sibling tests. These tasks share a record contract and
will be implemented in Cast mode, rather than parallel implementation workers.

## Collection

Collect requires an explicit context label, JSONL path and Markdown path.
History is an optional read-only JSONL input. Repetitions default to five,
with one warmup; a positive `--runs` override supports shorter verification
and is included in comparison identity. Run from the workspace root.

Read locked/offline workspace metadata, exact rustc/cargo versions and the
current commit. Run `cargo test --locked --offline --workspace --features
test-helpers --no-run --message-format=json`. Record monotonic build-command
elapsed time, including incremental checking/linking; do not claim compiler
CPU time or comparable cold-cache compilation. Collect executable artifacts
with profile.test true, matched to workspace metadata test-enabled lib/bin/test
targets. Missing/duplicate expected artifacts, invalid JSON or failed build
are errors. Zero-test harnesses remain targets. Stable target identity is
package name plus target kind/name, not a machine path or hashed executable.

Run targets sequentially, at each package's root. Restore Cargo-provided
integration-test binary paths from discovered bin artifacts as environment
variables. Use the same recorded available_parallelism test-thread count for
warmup and samples; pass `--quiet --color never --test-threads N`.
Record wall time outside each subprocess and parsed libtest counts: passed,
failed, ignored, measured and filtered. Require exactly one complete final
summary, zero failures and successful exit. Counts must agree across warmup
and measured repeats; warmup elapsed is discarded. No sample is fabricated
for failed or unparseable execution. Errors identify operation and target.

Run locked/offline workspace `--doc` once after executable measurements.
Associate each summary with the Cargo Doc-tests target heading and cross-check
the workspace library inventory. Record counts and separate combined check
elapsed; do not mix this compilation-plus-execution time into executable
medians. Missing doc summaries or failed checks are errors.

## Records and output

Schema version 1: one JSON object per complete invocation, with commit,
timestamp, comparison context, build elapsed, targets with raw measured
seconds/counts/median, doctest checks, and success/error status plus bounded
phase/target failure description. Execution errors may have partial coverage
but cannot become timing baselines. Validate schema version, unique identities,
finite nonnegative timings, sample count and counts before comparison.

Current JSONL and Markdown output paths must differ and must be newly created
regular files; existing paths are errors. History is never changed. Reports
may be incomplete after interruption or filesystem errors; the command fails
and names the operation. No transactional multi-file guarantee is claimed.
Do not serialize local paths, environment values, hostname or raw child output.
Markdown escapes context/target text so input cannot inject table rows.

Compare reads explicit current JSONL and optional history; it runs no tests
and produces a newly created Markdown summary. A current input contains one
run; history contains earlier records in strictly increasing timestamp order,
without duplicate timestamps. A compatible history record must precede current.

## Comparison and outcomes

Context identity includes caller label, OS, architecture, exact Rust/Cargo
versions, debug profile, default features plus test-helpers, thread count,
warmup/repetition policy and relevant compiler steering fingerprint. Commit
is recorded but does not partition history. The caller label distinguishes
machines/resources; this is not automatic hardware equivalence detection.

For each executable series, use the last ten compatible successful records;
require five prior observations. Baseline is their median of run medians;
noise is median absolute deviation, scaled by 1.4826. Entry threshold is
max(10% baseline, 0.1 seconds, 3 scaled MAD). Equality at the threshold counts
as material. The first material slowdown or speedup warns. A second consecutive
slowdown errors. Once entered, a direction persists while the signed change
is at least half its current entry threshold; a reversal uses the full entry
threshold. Replay prior observations to derive that state, not caller claims.
Speedups warn even when repeated; they never create a slowdown error.

Missing executable/doc targets relative to the latest compatible successful
inventory, or reduced passed or total (passed+ignored+filtered) counts, error
immediately. Count changes need no five-run warmup. New target or insufficient
compatible history warns; no history is explicitly reported as warmup.
Failed history runs are displayed as excluded and are not baselines. Invalid
JSON/schema, current failure, or malformed historical data errors.

Exit status 0 is clean, 1 warning, 2 error, with error precedence. Markdown
reports build elapsed, doctest combined-check elapsed, executable medians,
counts, baseline/noise/delta when available, and reasons for warning/error.
Collection can succeed as measurement while comparison returns a warning.

## Failure model

1. Actors and deployments:
   - Trusted local operator or subsequent runner on native Rust 1.89 hosts,
     in a trusted checkout, with cached dependencies and writable fresh outputs.
2. Invariants and assets at stake:
   - Do not interpret missing or failed tests as speedups; preserve history.
   - Separate build/check elapsed from measured executable elapsed.
   - Reject incompatible or malformed measurement records and attribute errors.
3. Accepted failure classes:
   - Host contention can affect measurements; robust thresholds/hysteresis bound
     alert sensitivity, but cannot prove cause or eliminate every false alert.
   - Interrupted/failed output writes can leave partial newly created files;
     nonzero exit and schema validation prevent baseline use.
   - Malicious source or test binaries already execute with operator authority;
     this tool is not a sandbox. A hung test requires operator interruption.
4. Covered elsewhere:
   - Scheduling, history retention and publication: #1367.
   - Product behavior against real servers: existing functional-test harness.

## Threat model

1. Boundary inventory: added inputs are Cargo JSON, harness stdout, historical
   JSONL and explicit output/context arguments; child binaries come from the
   trusted workspace build. Existing product authentication boundaries unchanged.
2. Actor model: local operator trusts checkout/Cargo and chooses record files;
   malformed records or child output may be accidental or externally supplied.
3. Controls: structured JSON decoding and record validation; fixed subprocess
   argument arrays, no shell evaluation; execute only fresh build artifacts;
   create-new output files; Markdown escaping; concise failures omit raw output
   and local paths. Fingerprints encode compiler steering without exposing it.
4. Out of scope: hostile checkout/PATH, concurrent source mutation, arbitrary
   code execution by tests and operator disclosure of chosen context labels;
   these are trusted local execution rather than a remote service boundary.

## Validation

Focused tests exercise parsing, missing/duplicate artifacts, failure attribution,
warmup exclusion, noise thresholds, hysteresis, context isolation, count drops,
missing targets, malformed history and output collision. Injectable process and
clock boundaries permit deterministic collector tests without running the suite.
Deliberately break one parser/count and one comparison decision and observe
the focused tests fail before restoring. A shortened real native measurement
and offline replay prove subprocess/format integration. Run canonical setup,
lint, check-commit and functional-test-all; mandatory push hook owns final full
local suite. CI remains separately reported; no measurement scheduling added.

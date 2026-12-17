# Offline test runtime implementation plan

Spec: docs/workflow/specs/2026-12-17-test-runtime-design.md
ADR: docs/adr/0198-offline-test-runtime-records.md
Branch: feat/rust-test-runtime-1366; BASE_BRANCH: main.
Expected implementation size: 1700–2300 changed lines, including tests/docs.
The original 900–1500 estimate missed formatted record/discovery/command
handling and required deterministic failure fixtures. The revised estimate
passed fresh design review and scope audit before implementation continued;
scope and the L denominator remain unchanged.
Fixed design denominator: 1000 changed lines (L), live #1366 scope assessment.
No deferrals. Cast mode: contracts are tightly coupled, implement sequentially.

## 1. Records and parsing

Add xtask/src/test_runtime/{mod.rs,record.rs,parse.rs} and sibling tests.
First add Makefile test-runtime-test running `cargo test --locked -p xtask
test_runtime --quiet`; existing test-one selects only the root package.
Define serde records Run, Context, Target and Counts, with nullable failure
status; durations use seconds. Add existing locked serde/serde_json to xtask.
Parse Cargo artifacts/metadata and libtest final summaries; identify targets
by workspace package/kind/name. Validate schemas, samples, counts and ordering.

Verification: focused-test — parser/record tests in sibling files initially
fail because parser/types do not exist; green command `make test-runtime-test`. Cases: valid/zero counts, failed/ambiguous/missing summary,
malformed Cargo JSON, missing/duplicate expected artifacts, version mismatch,
NaN/negative values, duplicate targets, inconsistent sample count, timestamp
ordering, incompatible context. Observe parser/count mutation failure.

## 2. Pure comparison and reporting

Add comparison.rs and report.rs with sibling tests. Implement rolling window,
median/MAD, minimum history, absolute/relative/noise floor, replayed hysteresis,
and immediate coverage errors. Produce escaped Markdown and outcomes 0/1/2.
Replay is based on input records, not historical reported alert claims.

Verification: focused-test — test_runtime comparison/report cases initially
fail because comparison/report functions are absent; green command `make test-runtime-test`. Cases: slowdown twice, speedup, threshold equality,
zero baseline, outlier/noise, hysteresis half-threshold/reversal/reset,
insufficient history, absent targets/docs, count drops/increases, new targets,
failed histories excluded, Markdown escapes, error precedence. Deliberately
disable a comparison decision, observe red, restore and observe green.

## 3. Collector and CLI

Add collect.rs with sibling tests and extend xtask/src/main.rs CLI with
test-runtime collect/compare. Use fixed std::process::Command arguments and
monotonic Instant timing behind injected subprocess/clock boundaries. Read
metadata, build JSON, package cwd and integration-test binary environment;
one warmup, default five measured repetitions, then separate doc coverage.
Write create-new JSONL/Markdown files; preserve history. CLI returns outcome.
Use existing clap derives, anyhow errors and tempfile test fixtures.

Verification: focused-test — fake-runner collector tests initially fail because
collector/CLI are absent; green command `make test-runtime-test`.
Cover warmup exclusion, repetition count, thread count/cwd/environment,
metadata/build/process/doc failures, omitted doc headings, count disagreement,
output collision, invalid inputs, and complete success. Run a shorter real
measurement with `--runs 1`, verify JSONL and Markdown, compare offline; its
comparison context cannot be used as a five-run baseline.

## 4. Entrypoints, docs and integration

Add Makefile test-runtime targets forwarding explicit arguments to locked
xtask invocation. Add docs/dev/test-runtime.md with installable commands,
offline/cache prerequisites, costs, status meanings, record/context examples,
and doctest limitations. Leave existing test recipes/workflows unchanged.

Verification: focused-test — CLI help/argument tests and shortened real run
verify Makefile entrypoint invocation; green command `make test-runtime-test`. Documentation prose is task-test-not-applicable because it
has no executable consumer; verify commands against the actual CLI manually.
Run make setup, make lint, make check-commit and make functional-test-all under
the reserved temporary environment, one full run at a time. Inspect diff for
scope/complexity/naming before each logical commit. Independent design review,
scope audit, branch review, security review and simplification precede delivery.
Final review covers authored HEAD. No merge; publish green mergeable PR handoff.

## Implementation verification

All four implementation tasks are complete. Focused parser, record, comparison,
collector, CLI and report tests passed after observed red tests; deliberate
count-parser and repeated-slowdown mutations failed before restoration.
A shortened native collection and offline replay exercised the user path.
The writer/reader regression covers even sample medians at nanosecond precision.
Canonical setup, lint and check-commit passed. Every complete Bugzilla version
target passed sequentially after concurrent runs hit the independently
reproduced VM memory issue tracked in #1387. The sequential run retained all
cases and used the same binary, with no kernel OOM kills during its interval.

# ADR 0198: Offline test runtime records

## Status

Accepted for implementation (2026-12-17), issue #1366; operator approved Rust
in xtask and five measured runs plus warmup.

## Context

Aggregate workspace duration hides compilation, changed execution time, and
missing tests. Offline comparison needs a complete inventory and comparable
measurement contexts before workflow scheduling is added by #1367.

## Decision

Keep collection and comparison in xtask. Emit a versioned JSONL complete-run
record, including build elapsed time, repeated executable samples, target
counts, and a separate doctest coverage check. History is read-only input.
Doctest elapsed time includes compilation and execution and is never presented
as execution-only time. Partition comparisons by caller context and recorded
toolchain/platform/measurement policy. Missing coverage and invalid runs are
errors; timing changes use a rolling median/MAD and hysteresis.

## Consequences

The default costs six executable passes plus build and doctest checks. A
shorter repetition count is permitted for verification but is a distinct
comparison context. A caller must retain compatible records and select a
stable machine context. JSONL version and failure interpretation form a
contract for the subsequent workflow; scheduling and publication remain #1367.

## Considered & rejected

- Python helper: judgment: the operator selected the existing Rust toolchain
  to avoid another development-tool prerequisite.
- Aggregate cargo timing: judgment: it cannot explain missing targets or
  distinguish repeated executable measurements from build elapsed time.
- Persisting doctest executables: judgment: a compiler-driver integration is
  disproportionate to offline runtime tracking on the pinned stable toolchain.
- No durable measurement: judgment: it leaves #1366's comparison criterion unmet.

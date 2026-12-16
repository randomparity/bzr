# Strict standalone replacement for #1260

## Problem

A foreign folder with a regular marker can be replaced even when discovery
rejects it. [ADR 0163](../../adr/0163-strict-sentinel-replacement.md) replaces
that exception in ADR 0154.

## Global Constraints

Keep the binary at Rust 1.89.0. Preserve standalone POSIX sh and PowerShell
(including Windows PowerShell 5.1), checkout and archive installation, and
bootstrap without bzr or a generator. Add no runtime dependencies. Keep
`.bzr-skill-managed`, the two force flags and existing replacement transitions.

## Scope and success

- Reuse `sentinel_owns` and `Test-SentinelOwns` in the existing candidate checks.
  Remove presence-only authorization. At inspect and detached recheck, validate
  against the original payload skill. A valid marker permits replacement subject
  to existing directory and mount checks. An invalid marker without force
  preserves the original or triggers restoration if already detached.
- Preserve metadata failure handling even with force. Force may replace a foreign
  directory without reading marker contents. Without force distinguish failed
  reads from invalid records. I/O uncertainty fails inspection before a move or
  preserves recoverable entries after detachment. Discovery keeps its existing
  behavior for read failures.
- Run one byte corpus through Rust's size-aware reader and actual installation
  with both scripts. Cover manager and skill identity, required fields,
  duplicates, malformed records, line endings, BOM, NUL and the 16 KiB boundary.
  Keep existing list and uninstall checks. Record the scripts' narrower field
  repertoire as separate expected verdicts within the same corpus.
- Document replacement refusal, recovery and force in the standalone README.

## Failure model

- **Actors and deployments**
  - Operators and CI installing standalone skills on Linux, macOS and Windows.
- **Invariants and assets at stake**
  - Keep foreign bytes without force and retain recoverable copies on uncertain moves.
  - Keep ordinary reruns and bootstrap working.
- **Accepted failure classes**
  - Stricter script rejection of unusual fields can require manual inspection.
  - A syntactically valid marker is sufficient under the existing ownership convention.
- **Covered elsewhere**
  - #1261 owns interprocess serialization. ADR 0118 owns the move and recovery protocol.

### Trust boundaries

Operators select payload and force. Existing payload checks supply the skill name.
A pre-existing directory can contain arbitrary marker bytes from a different tool.
The existing type checks, 16 KiB bound and reader govern these bytes at both
inspections. Report paths and operation failures without echoing marker contents.
No new or widened inputs. Concurrent writers and proof of marker authorship are
outside the single-writer convention.

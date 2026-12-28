# 0288 — Evidence required to reverse a bug update

## Status

Proposed for [#1503](https://github.com/randomparity/bzr/issues/1503).

## Context

A successful update may report only a text delta. The undo proposed in #1508
would have the receipt and a guarded current read. The experiment can also see
the original snapshot, so it can detect a successful write that lost information.

## Decision

Call a field **safe** only for a confirmed, complete, server-bound receipt whose
unambiguous inverse restores the measured current value on all three stock
fixtures without disturbing other substantive state. Require a matching current
state and a fresh collision check. **Conditional** adds a named, checkable
prerequisite. **Unsafe** covers unexplained effects and missing evidence,
including untested installation fields.

## Consequences

Before attempting a batch, check the entire set, including changes caused by
linked writes. Never promise to erase history, comments or email. The measured
catalogues determine the field list and whether to proceed with #1508.

## Considered & rejected

- **Skip measurement.** judgment: the risk of a silent partial reversal makes
  this too costly for bulk edits.
- **Infer success from HTTP alone.** verified: [ADR 0285](0285-bug-update-receipts.md)
  permits a confirmed update with no usable receipt.

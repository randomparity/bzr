# 0241: Component update JSON targets must agree

## Status

Accepted (2026-12-22), under operator D238 and root-delegated #1377 approval.

## Context

`component update` targets a named component inside a named product. Issue #1377
adds JSON input to the existing admin update command. A target is an identity,
while description, default assignee and active state are editable values.

## Decision

Accept `product` and `component` independently from CLI flags or JSON. When a
target appears in both sources, accept equal values and reject different values.
Reject missing or blank targets before connection, including dry-run. Explicit
CLI editable values override JSON, including false; null/omission mean no change.
The component command owns this resolution; preserve other admin target rules
and the existing public borrowed client parameters.

## Consequences

Automation can keep target identity in a payload, supply it separately, or
repeat it for agreement. It cannot silently retarget an update through an
overlay. Existing API-key, RedHat capability and XML-RPC controls still apply.

## Considered & rejected

- **CLI-only targets.** judgment: does not meet D238's accepted JSON targeting.
- **CLI overrides conflicting JSON targets.** judgment: violates D238's conflict
  rejection and risks updating a different component than the payload names.
- **Reject both sources even when equal.** judgment: does not meet D238's
  explicit permission to supply matching targets in both sources.
- **Change the shared admin target resolver.** judgment: unnecessary contract
  expansion to sibling commands with different target rules.
- **Do nothing.** judgment: leaves issue #1377's JSON input symmetry unresolved.

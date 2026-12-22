# ADR0237: Keep Rust URL approvals bound to implementing types

## Status

Accepted (D214, 2026-12-22).

## Context

Issue #1436 requires independent URL operations to remain reviewed at their source owner.
Methods with identical names and expressions can belong to different implementing types.
The existing HTTP diagnostic scanner already provides normalized facts and exact-count
classification, and #1435 provides the canonical local/CI URL gate.

## Decision

Extend that scanner with a separate Rust URL visitor and policy inventory. Include normalized
impl self type and implemented trait in URL method sites. Reuse classification plumbing with
policy-specific labels and remedies. Retain HTTP fact identities and runtime behavior.
Document syntax limits and manual scheme checks rather than promise Rust semantic analysis.

## Consequences

Moving an operation between types requires a new reviewed classification and removal of the
stale entry. Source line movement alone does not require approval. Reviewers still own
unsupported inference, arbitrary dataflow and macro expansion. Specialized URL consumers keep
their distinct policy; hostname, endpoint, origin and raw credential-cache identity do not merge.

## Considered & rejected

- **Keep function-name-only approval keys.** judgment: fails the requested ownership distinction.
- **Implement a separate text scanner and checker.** judgment: duplicates the existing parser
  and exact-count policy owner and makes HTTP/URL diagnostics diverge.
- **Adopt a full compiler/type-analysis dependency.** judgment: exceeds the authorized static
  syntax scope and dependency constraint; manual review remains explicit for unsupported forms.
- **Leave enforcement to review alone.** judgment: does not meet #1436's regression gate criterion.

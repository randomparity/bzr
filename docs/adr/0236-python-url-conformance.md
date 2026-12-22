# 0236: Embedded Python URL conformance

## Status
Accepted (D209, 2026-12-22).

## Context
#1435 requires local and CI checks for independent URL operations in embedded scripts.

## Decision
Use finite Python AST candidates with exact counted TSV exceptions. Reject ambiguous
urllib.parse aliases and wildcard imports. Keep existing HTTP diagnostics under the shared target.

## Consequences
The AST scanner parses scripts without executing them. The shared target separately runs the
collector test. The check detects syntactic drift; dynamic semantics remain outside its coverage. Reviewers explicitly approve specialized operations and remove stale rows.

## Considered & rejected
- Text search: judgment: less precise about comments, syntax and imported parser identity.
- Full semantic analysis: judgment: exceeds this static conformance slice and adds complexity.
- No guard: verified: #1435 requires detection in both local lint and CI.

# ADR 0091: Bound XML-RPC value recursion

## Status
Accepted (2026-12-02).

## Context
The shared response parser constructs recursive values from server XML. Issue #1020
requires bounded recursion and predictable malformed boolean errors while preserving
supported valid spellings. Its WORK:SCOPE q1020-0f6fc111 owns this change.

## Decision
Use a private depth argument: root depth zero; one increment per array item or struct
member value. Reject depth greater than 128 at the common value-content entry.
The 128 budget follows attachment parser precedent, though those parsers count
JSON values or XML markup instead. Keep boolean spellings 1/0 and case-insensitive
true/false, rejecting other text with a fixed `invalid XML-RPC boolean` error
after the existing text reader's normalization; do not reflect response text.

## Consequences
Normal parser consumers retain their API. Excessive nesting becomes an XmlRpc error;
previously coerced malformed booleans become errors. Boundary tests define the count.

## Considered & rejected
- Iterative value construction. judgment: unnecessary complexity for a bounded repair.
- Count XML markup depth. judgment: a value recursion budget directly bounds the
  recursive calls; envelope and data/member wrappers need no separate allowance.
- Numeric-only booleans. verified: `git show ab8cf1c5:src/xmlrpc/protocol/parsing.rs`
  accepts case-insensitive true as well as 1; removing textual forms loses compatibility.

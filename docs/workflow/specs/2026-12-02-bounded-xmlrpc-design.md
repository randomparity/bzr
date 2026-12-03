# Bounded XML-RPC values

Issue: #1020. Authority: WORK:SCOPE q1020-0f6fc111.
Decision: [ADR 0091](../../adr/0091-bounded-xmlrpc-values.md).

## Problem
The shared XML-RPC parser recursively constructs array and struct values without a
budget, and maps unrecognized boolean text to false. Both ordinary RPC responses
and extracted attachment envelopes use this parser.

## Scope and design
Keep parsing in `src/xmlrpc/protocol/parsing.rs`; no ownership transition or caller
migration is needed. Root values start at depth zero. Array items and struct member
values increment depth once. Reject a value whose depth exceeds 128 before parsing
its contents, including scalar and empty values. Sibling values retain the parent's
budget; XML wrappers do not consume value depth. Apply this rule to params and faults.
The 128 budget follows existing attachment parser precedent; those parsers count
other structures, so their exact depth convention remains unchanged.

Read boolean text with existing whitespace/entity handling. Accept `1` and
case-insensitive `true` as true, and `0` and case-insensitive `false` as false.
Reject other text as `BzrError::XmlRpc("invalid XML-RPC boolean")`.
Depth failure is `BzrError::XmlRpc("XML-RPC nesting depth exceeded maximum (128)")`.
The parser returns these errors to immediate callers. Hybrid XML-RPC-first reads
retain their existing REST fallback; protocol types and public entry points stay intact.

## Success
- Array, struct, mixed and fault paths reject the first value beyond the budget.
- A scalar leaf at depth 128 parses; a leaf at depth 129 returns the depth error.
- Empty containers and bare/empty values cannot bypass the value-entry budget.
- Supported boolean spellings, surrounding formatting whitespace and entity decoding remain valid.
- Malformed boolean text yields the specified error instead of a false value.
- Normal nested responses remain usable by live bug/comment/attachment consumers,
  including credentialless public reads.

## Failure model
- Actors and deployments: CLI operators accessing configured Bugzilla servers via
  XML-RPC/Hybrid; remote servers control response XML, including attachment envelopes.
- Invariants and assets: bounded recursive value parsing, availability, typed boolean
  meaning, unchanged public parser API and valid response compatibility.
- Accepted failure classes: none within the changed value-depth and boolean contracts.
- Covered elsewhere: HTTP response size/time budgets in the client; attachment stream
  format/depth validation in attachment_stream; unrelated transport/auth changes
  in #1002/#1011/#1019.

## Threat model
- Boundary inventory: existing remote XML enters `parse_response`; no boundary is added or widened.
- Actor model: a server may return malformed data; local configuration selects it but
  does not make its response trustworthy.
- Controls: a shared value-entry budget bounds recursive descent; boolean allowlisting
  rejects malformed values. Errors retain the existing XmlRpc category and propagation.
- Explicitly out of scope: no additional exclusions; existing response-size, timeout,
  attachment stream, credential and TLS controls remain owned by their current modules.

## Validation
Use defensive, bounded boundary assertions, without crash reproducers or exploit inputs.
Cover params/faults, arrays/structs/mixed nesting, sibling reset, supported boolean forms,
malformed booleans and empty containers. Extend the existing attachment functional
phase to assert XML-RPC boolean/nested response compatibility against real Bugzilla,
with an authenticated and a credentialless public read. Run make lint, make test,
and `BZR_BZ_VERSION=bz50 make functional-test` before publication. Require PASS
for the new authenticated/public XML-RPC cases; an aggregate pass with skips is insufficient.

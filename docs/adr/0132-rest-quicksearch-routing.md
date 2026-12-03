# 0132: Route quicksearch through REST

## Status

Accepted (2026-12-03), operator decision for #1105.

## Context

Bugzilla 5.0.6 XML-RPC `Bug.search` can ignore quicksearch and its paging
parameters, returning unrelated bugs. An isolated fixture with an earlier
unrelated bug reproduced this for numeric, text, field-prefixed, and missing
queries. REST evaluated those queries correctly. General search normalization
and XML-RPC sort support remain owned by #1053 and #1017.

## Decision

All searches containing quicksearch use the existing REST search path,
including explicit XML-RPC and Hybrid mode. Warn once per search invocation
when overriding explicitly selected XML-RPC mode; ordinary Hybrid quicksearch
stays silent. Public constructor callers supply a mode explicitly. CLI mode
selection comes from `--api`; detected/cached modes do not trigger this warning.
Manual config edits remain indistinguishable from cached detection, and their
transport values remain unchanged.
Never retry quicksearch through XML-RPC, including after an empty REST result
with structured filters. Preserve the REST error when REST is unavailable.
Other searches retain their configured transport policy. This amends ADR 0032
only for raw URL parameters consisting of quicksearch alone: they use the same
explicit-only warning policy as typed quicksearch. Other raw parameters retain
the existing generic warning, including when combined with quicksearch.

## Consequences

Quicksearch requires a working REST endpoint even on an XML-RPC-configured
server. The REST path retains server-owned parsing, visibility, projection,
and paging semantics. The XML-RPC adapter rejects quicksearch if called
directly, before network I/O, for both typed and raw URL quicksearch. No local quicksearch parser or discovery cache
is introduced.

## Considered & rejected

- Keep forwarding quicksearch. **verified:** on Bugzilla 5.0.6, Python's
  `xmlrpc.client.ServerProxy(...).Bug.search` with `quicksearch="2"`,
  `include_fields=["id"]` returned IDs 1 and 2 after creating unrelated ID 1
  and target ID 2. REST `/rest/bug?quicksearch=2&include_fields=id` returned
  only ID 2. Text and missing-query probes produced the same broad XML-RPC
  result. See #1105 for the original reproduction.
- Translate numeric queries and reject all other XML-RPC quicksearch forms.
  **judgment:** a partial syntax contract is harder to use than one REST route
  preserving Bugzilla's full parser; the operator selected REST with a warning.
- Implement a client-side quicksearch parser. **judgment:** replicating server
  syntax, custom fields, and site extensions is disproportionate to this fix.
- Reject quicksearch whenever XML-RPC is configured. **judgment:** this loses
  functionality available through the existing REST search implementation.

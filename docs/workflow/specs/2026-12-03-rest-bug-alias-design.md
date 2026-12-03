# REST bug lookups by alias

Bugzilla accepts a numeric ID or an alias for a single bug. At the direct REST
lookup, encode the supplied text with the client's existing path-segment
encoder. Keep the original identifier available to the existing search retry
and XML-RPC dispatch, which serialize it according to their own protocols.

## Failure model

The URL parser treats an entire segment consisting of one or two periods as a
navigation instruction even when the periods are percent-encoded. Reject these
two identifiers with the existing input-validation error before issuing the
direct REST request. Hybrid mode propagates this error through its existing
classification. Periods inside a longer alias are ordinary characters.

An alias can contain private text that now travels in the path. Direct alias
lookups use a fixed diagnostic label for response logging and JSON parsing,
including the search retry after a 100500 response and alternate authentication attempts. Transport errors
omit their request URL before retry logging or display. Numeric lookups keep
their usual diagnostic paths. Bugzilla response data and existing domain error
identifiers retain their established meanings.

## Verification

Check the wire path and field projection for a punctuation-bearing alias.
Exercise the two rejected values in explicit REST and Hybrid modes with zero
requests at the client boundary. Check authenticated and public CLI lookups
against a live Bugzilla fixture, and retain the numeric and retry tests.

Issue #1014 and its scope decision govern this change.

The sibling route audit found numeric bug, comment and attachment IDs, encoded
string resource names, and adjacency identifiers sent as query data. The direct
bug lookup owns the string path change. Its validation error identifies the
field `id` and preserves the original input through `BzrError::input_field`.

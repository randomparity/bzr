# Shared conversion for bug adjacency

Issue #1046 preserves the strict retrieval contract in ADR 0024. The general Bug
mapper accepts omitted relations and dynamic fields. The strict reader must see
both relation arrays and reject unexpected fields before constructing a public node.

## Design

The strict REST reader requires a JSON object for the success envelope, its bug and
fault rows, and the resource-error envelope. The typed reader consumes the original
map entries so duplicate fields remain visible to validation.

Keep each protocol's field, container, integer and resource-error checks at its
boundary. REST already shares its version deserializer between Bug and adjacency.
Factor the scalar-to-list conversion into the bug model and use it for the string
case in ordinary XML-RPC bug retrieval and strict XML-RPC adjacency. Empty strings
denote absence. A nonempty decoded scalar becomes one entry, preserving its whitespace. Ordinary
list forms retain order and multiplicity. The strict XML-RPC version remains scalar-only.

Let the adjacency result type own numeric sorting and deduplication of both validated
relation lists. Each protocol calls the same conversion after parsing the complete row.
The collector retains that canonical node. The writer also uses the conversion for
manually constructed public results, preserving its in-place normalization contract.
Other Bug consumers preserve relation order and multiplicity. Keep the strict REST
row to enforce required fields, duplicate field detection, and the validated companion
object that is discarded. Routing the row through the general Bug mapper would lose
presence information. Retaining separate conversions for identical scalar or relation
normalization would leave protocol-dependent implementation copies.

## Failure model

- Actors and deployments include local CLI users reading REST and XML-RPC servers.
- Required arrays, signed-range IDs, closed row keys and deterministic output protect
  consumers against incomplete dependency graphs.
- Existing missing and malformed field failures remain fatal. Existing resource faults
  keep their established typed outcomes.
- ADR 0024 and the existing client request tests cover upstream request counts.
  The transport and embedded application issues own their respective surfaces.

## Validation

Exercise scalar, empty, array and malformed version shapes at the affected boundaries.
Verify both relations are sorted and deduplicated, strict readers reject missing or
malformed arrays and unrelated keys, and general bug parsing stays tolerant.
Run the repository lint, full test suite and real Bugzilla functional matrix.

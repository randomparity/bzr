# ADR 0227: Share HTTP credential declarations and safe diagnostic values

## Status

Accepted (2026-12-20), #1413 design approved by D153.

## Context

Request field names and diagnostic markers were separately maintained. REST and
XML-RPC diagnostic paths returned strings with an implicit safety convention.
#1413 asks to consolidate those declarations and use typed safe formatters while
preserving output, bounds, public errors and ADR0180 lifetime.

## Decision

bugzilla_auth declares the existing sensitive query/body field names once and
emits their request constants and redaction markers. Under D155, the password
name comes from a compile-time binding to the existing CreateUserParams field
identifier. Its existing serde serialization remains canonical and unchanged;
independent wire-equivalence tests detect serializer-name drift. http owns private safe URL
and diagnostic text values whose constructors apply the existing policies.
Direct REST/XML-RPC diagnostic sites consume those values. Public error String
fields and raw bounded HttpStatus body remain; its existing Display boundary
renders typed safe text before dispatch capture. Existing string tracing fields
consume sanitized as_str() values to preserve quoting and escaping.

## Consequences

Adding a covered request field changes one declaration and its generated policy.
Callers distinguish diagnostic URLs/text from ordinary payloads. Display and
Debug are safe. This does not enforce future caller conformance (#1414) or replace
independent CLI process proof (#1415). Existing dispatch lifetime stays unchanged.

## Considered & rejected

- Do nothing — judgment: leaves the independent inventories #1413 asks to remove.
- Constants alone — judgment: does not express the requested typed diagnostic boundary.
- Derive production metadata by serializing synthetic models — judgment: adds
  runtime initialization and failure machinery to the constant marker path; use
  serialization as the independent validation oracle instead.
- Duplicate REST create fields in a private DTO/map — judgment: creates another
  manually synchronized wire layout, contrary to the convergence outcome.
- Change public error field types — judgment: unnecessary public interface change
  for this maintenance slice; internal typed values suffice at current boundaries.

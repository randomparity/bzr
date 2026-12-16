# ADR 0181 — Explain explicit header-pin REST refusals

## Status

Accepted.

## Context

Issue #1198 retains ADR 0123's no-replay decision but requests an actionable
configuration hint for explicit header profiles receiving initial HTTP 401/102.
The effective auth method cannot distinguish pinned and detected settings.

## Decision

Carry explicit pin provenance privately from connection setup into the client.
Append a literal hint to the existing API error message only for HTTP 401,
strict object Bugzilla code 102, an explicit Header pin and effective Header auth.
Name stock Bugzilla 5.0/5.2 ignoring headers on REST and changing auth_method to
"query_param" while retaining auth_method_source = "pinned". Keep error codes,
error schema, credential policy and no-replay behavior unchanged.

## Consequences

Both table and JSON errors expose the edit using their existing message field.
No config mutation, server probe or credential retransmission is introduced.
The hint is guidance rather than evidence that the credentials authorize access.

## Considered & rejected

- **Attach only in send_raw.** verified: at base 28d3fba7, its alternate-auth
  classification returns before reading the body when no alternate is eligible;
  pinned clients disable alternates in connection/target.rs.
- **Infer a pin from Header auth.** verified: the same base's build_client uses
  effective auth_method for both detected and pinned connection settings.
- **Add a new error hint/schema field.** judgment: the existing message field
  carries the requested information without a new public contract.

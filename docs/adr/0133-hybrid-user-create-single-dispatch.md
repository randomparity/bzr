# ADR 0133: Choose the user-create protocol before dispatch

## Status

Accepted (2026-12-03), implementing the operator-approved #1108 scope.

## Context

Hybrid user creation falls back from REST to XML-RPC for broad transport errors.
HTTP errors and interrupted responses do not establish whether a mutation ran.
The issue's required 429 preservation therefore cannot use that fallback rule.
Separate-login user creation already selects XML-RPC before dispatch.

## Decision

Keep explicit protocol modes and Hybrid separate-login selection. For ordinary
Hybrid user creation, dispatch REST and return its result unchanged. Remove the
post-dispatch XML-RPC fallback. This layer has no pre-execution evidence that
permits safely replaying an attempted REST mutation.

## Consequences

The result returned by `post_json_id` remains visible and no XML-RPC create
follows it. This boundary does not redefine alternate-auth handling inside REST.
A server without REST user creation requires explicit XML-RPC mode. Transport,
retry and alternate-auth policies remain owned by #1052, #1016 and #1071.

## Considered & rejected

- **Fall back for selected HTTP statuses.** judgment: status alone is inadequate
  evidence that a mutation did not execute, including responses from intermediaries.
- **Add a capability probe or dispatch-state interface.** judgment: unnecessary
  scope and policy surface for a correction satisfied by single dispatch.
- **Use XML-RPC for ordinary Hybrid creation.** judgment: changes the preferred
  successful path without being required to preserve an already-dispatched error.

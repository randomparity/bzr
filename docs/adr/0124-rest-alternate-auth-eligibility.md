# ADR 0124 — Limit alternate REST auth to one read using header auth

## Status

Proposed for #1071. The operator approved the policy. Implementation awaits separate approval.

## Context

ADR 0123 classifies a qualifying initial REST refusal. The transport still allows
both credential placements for requests that reach that classifier and can
repeat an alternate on each iteration of the transient retry loop.

## Decision

A single generic REST send may make one query-to-header alternate after an HTTP 401
that qualifies under ADR 0123. Eligibility requires automatically selected query-key
auth, an explicitly identified read-only GET or HEAD, and a replayable request.
The client and caller grant read eligibility only for a resolved read route
and known inputs. A base URL that cannot establish the REST route has no allowance.
Consume the allowance when initiating the alternate. Each transient attempt still
starts with the original request and uses ADR 0104's retry rules.

Explicit auth pins in either direction, mutation and session-changing operations,
unclassified requests, and strict single-attempt calls have no alternate allowance.
An invocation's observed profile pin governs this REST fallback decision. The
transport removes the query credential before inserting the header credential.
Retain ADR 0057's alternate response selection and ADR 0123's initial error construction.

## Consequences

Older stock servers still use the method identified by existing detection. An
automatically selected header may surface the refusal where a legacy attachment
download formerly recovered through query auth (ADR 0059). Operators can select
query auth explicitly on servers that require it. A subsequent transient
attempt can finish with its own refusal after an alternate consumed the allowance.
Discovery, TLS recovery, XML-RPC dispatch and redaction retain their own contracts.

## Considered & rejected

- **Retain both directions for reads.** judgment: keeping automatic header-to-query
  switching gives availability priority over the decision to avoid new URL placement.
- **Allow one alternate per transient attempt.** verified: at edb642e0,
  `transport_tests.rs::auth_fallback_retryable_status_uses_retry_budget` expects
  repeated alternates. The operator selected a single allowance for the whole send.
- **Remove automatic fallback.** judgment: the chosen query-to-header read fallback
  preserves a compatibility path using header credential placement.

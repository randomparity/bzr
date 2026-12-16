# Explicit header-pin refusal diagnostic (#1198)

## Problem and authority

The frozen charter is #1198 WORK:SCOPE q1198-58073cc3. The maintainer chose
an actionable hint while retaining ADR 0123's no-replay policy. Operator approved
empty exclusions on 2026-12-16. Complexity M, full-spec, denominator 250 lines
(#1198 pin propagation and REST response rendering).

## Design

Keep connection ownership intact. ConnectContext.initial_auth_pin is the source
of explicit profile provenance. Carry that Option<AuthMethod> privately into
BugzillaClient after construction; do not extend public BugzillaClientConfig.
The constructor's auth_method alone does not establish provenance.

Pinned clients do not enter send_raw's alternate-auth classification, so extend
check_response_status, the reachable initial-response classifier. On HTTP 401
with a strict object Bugzilla error code 102, explicit Header pin and effective
PreparedAuth::Header, append a literal hint to BzrError::Api.message. Explain
stock Bugzilla 5.0/5.2 ignore the API-key header on REST; change auth_method to
"query_param" and keep auth_method_source = "pinned". No version probe,
credential placement change, replay, persistence or error/schema variant change.
The ordinary classifier remains authoritative for error construction. Alternate
responses cannot reach this hint for a pinned profile because fallback is disabled.

## Success

The hint appears for that conjunction on ordinary REST reads and mutations.
Detected headers, query-param pins, anonymous/token/bearer clients, HTTP 403,
HTTP 200 error envelopes and non-102 codes preserve their current messages.
Exit 4, api type/code, JSON field set and table formatting remain unchanged.
Mock request counts prove one request; real stock legacy Bugzilla proves the
user path. Existing query-param restricted-member success remains green.

## Alternatives

Prefer a private provenance field plus shared response classification. Extending
send_raw alone misses pinned failures. Inferring provenance from effective header
auth incorrectly includes detected settings. A new error hint field changes the
published schema without need. See ADR 0181.

## Failure model

- Actors and deployments: local CLI operators using configured profiles against
  stock Bugzilla REST (legacy 5.0/5.2 and modern stock); wiremock test deployments.
- Invariants and assets: preserve credentials, explicit pins, one refusal request,
  existing error type/code/schema; avoid misleading diagnostics outside the trigger.
- Accepted failure classes: the hint cannot establish whether credentials would
  authorize access; it offers a configuration edit, without retrying or asserting access.
- Covered elsewhere: ADR 0123 refusal classification; existing redaction and bounded
  body reader; existing strict adjacency structured access errors stay resource results.

## Threat model

- Boundaries: existing operator config to connection/client provenance; existing
  remote response status/body to error rendering. No new/widened network boundary.
- Actors: operator config is trusted; remote Bugzilla responses are untrusted.
- Controls: existing config validation and pinned_auth_method establish provenance;
  strict object error-code parsing gates the literal diagnostic; existing bounded
  body read/error rendering and redaction remain in place. No secret/config path in hint.
- Outside scope: transport authentication policy itself remains ADR 0123/0139;
  no probing of external servers or real credentials, only mocks/local functional fixtures.

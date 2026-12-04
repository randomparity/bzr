# ADR 0123 — Classify the first REST authentication refusal

## Status

Proposed. Supersedes decision 5 of [ADR 0057](0057-alternate-auth-retry-classifies-the-refusal.md)
upon acceptance.

## Context

Bugzilla uses HTTP 401 for both authentication failures and permission refusals. ADR 0057
uses the response body to distinguish these on the alternate attempt. Its fifth decision
requires retrying an eligible initial 401 before reading its body.

## Decision

Read the eligible initial 401 with the ordinary bounded error-body reader. When a JSON object
with the Bugzilla error flag supplies a code other than 300–399 or 410,
report that refusal directly. For an authentication code or a fully read body carrying
no classifiable code, apply the existing alternate-auth rules. When reading the initial
body fails, report that read failure with HTTP 401 and end the attempt.

## Consequences

The caller sees the original policy refusal after a single request. Code 102 alone cannot
establish whether Bugzilla accepted the credential. A permissive batch can therefore skip an original code
102 regardless of what a second request might have returned. An oversized or interrupted initial response can now
surface its read error on deployments where alternate authentication previously succeeded.
On stock Bugzilla 5.0.6 and 5.2, the REST endpoint ignores the header even for a member
authorized to read a restricted bug. For this initial 401/102, an explicit header profile's
`bug links` changes from success to exit 4. A query-parameter profile succeeds. On the stock
5.3.3+ image the header works and the same read succeeds. Preserve explicit pins. To switch
an existing explicitly pinned legacy profile, edit only its `auth_method` value in the named
server’s TOML entry from `"header"` to `"query_param"`. Retain `auth_method_source = "pinned"`.
This preserves the profile’s keyring reference and any recorded certificate issuer.

Fresh credentialed profiles without a trusted method use existing auth detection. ADR 0059
records query selection on the two older stock images and header selection on the newer
one. ADRs 0066 and 0069 govern cache provenance and inconclusive detection. No version-based
override or new authentication probe is required. Proxy challenges without Bugzilla codes
retain eligibility under the separate alternate-auth policy. Eligible requests
pay for reading the first response before another can start.

## Considered & rejected

- **Retry every eligible 401 immediately.** verified: decision 5 of ADR 0057 specifies this
  behavior even when the initial response already provides the server's policy refusal.
- **Require an explicit authentication code before fallback.** judgment: preserving
  compatibility with fully read challenges is the operator's chosen policy for #1070.

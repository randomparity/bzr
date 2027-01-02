# Temporary query sign-in after an inconclusive header probe

## Problem

A temporary header failure can put an API key in URLs well after recovery.
People and automation using Bugzilla need a working connection now and a fresh
choice next time. [ADR 0312](../../adr/0312-temporary-query-auth.md) records the
approved #1534 decision.

## Global Constraints

Keep Rust 1.89.0, current-thread Tokio, existing dependencies and config format.
Retain GNU Linux x86_64, aarch64, powerpc64le and s390x, macOS aarch64, and
Windows MSVC x86_64 and aarch64 support. Use sibling Rust tests with wiremock.

## Decision and success

Extend the existing shared owners. The two endpoint loops pass the attempted method
to `ProbeFailures::record`. Remember whether a header attempt produced
`ServerFailure` (429 or 5xx) or `MalformedResponse` across both endpoints.
A parsed negative outside the documented object shape (a positional array, or a
numeric login result other than 0 or 1) also disallows query reuse after a header
probe. Keep its existing refusal precedence if detection fails.
A later refusal cannot erase that fact. A query error alone cannot set it.
Keep the first diagnostic and the existing failure precedence.

For an authenticated method, `auth_method_probed` means the choice is confirmed for
reuse. A query choice after that header failure is unconfirmed. Keep using it for
version detection and building the uncached client. When `valid_login` accepts query
auth, run the same differential check as today. A header proved there or directly
remains confirmed. No extra requests. Ordinary query-only servers still get a stamp.

In the existing locked merge, skip both auth fields for unconfirmed query auth.
Keep the unstamped header fallback and the independent version and mode merge.
On a fresh profile, a second connection must detect again and cache a recovered
header or confirmed query choice. Preserve pins and concurrent confirmed settings.

## Failure model

- Actors and deployments
  - CLI users and automation connecting to Bugzilla with API keys, including older
    servers needing an email, through direct connections or proxies.
- Invariants and assets at stake
  - A transient header failure must not persist a query decision or its stamp.
  - Preserve availability, confirmed methods, version discovery and pins.
- Accepted failure classes
  - The current query may reach access logs. Query-only compatibility requires it.
  - A persistent outage can trigger detection again on each uncached connection.
- Covered elsewhere
  - ADRs 0056, 0068 and 0275 govern differential proof, body limits and final errors.
  - Authentication maintainers own existing cache migration, TLS and retry policy.

## Threat model

- Boundary inventory. No added or widened boundary. Config supplies the endpoint,
  pin and credential. Remote status and bodies drive discovery and local writes.
- Actor model. Trust the operator's endpoint and local profile. Servers and proxies
  can produce intermittent, malformed or misleading replies.
- Controls. Keep existing response bounds. Restrict reuse on ambiguous
  header evidence. The locked writer rechecks endpoint and pin before saving.
  No new credential output. Current query URLs remain visible to the server.
- Out of scope. A deliberate refusal can still select query auth under ADR 0275.
  Changing that rule would affect servers requiring it. No change to trust policy
  or retroactive invalidation of cached settings.

# ADR 0312 — Keep query sign-in temporary after an inconclusive header probe

## Status

Accepted for #1534 on 2027-01-01. Qualifies the success rule in
[0275](0275-sign-in-detection-failures.md) and the stamp rule in
[0069](0069-auth-method-stamp-records-probe-outcome.md).

## Context

A successful query probe answers whether the key works in a URL. A rate limit,
server failure or malformed header reply leaves open whether the header works too.
Caching query sign-in then exposes the key to URL logs on subsequent runs.

## Decision

Remember an inconclusive header result (429, 5xx or a malformed success at
`whoami` or `valid_login`) throughout one detection. If query sign-in then
wins, use it for this run and save neither method nor stamp. Keep the existing
differential check after query success at `valid_login`. A proven header still wins
and can be cached. Keep caching query sign-in after genuine header refusal.

## Consequences

A fresh profile can cache the version and API mode and still need sign-in detection
next time. Repeated outages can repeat that cost. Query requests in the current run
can still reach access logs. Existing saved choices and explicit pins are unaffected.

## Considered & rejected

- Keep caching the successful method. verified: ADR 0275, Consequences, records the
  persistent switch to query sign-in after a server failure.
- Probe the header again. judgment: the extra request during an outage is a poor
  trade for avoiding detection on the next run.
- Save an unstamped query choice. judgment: avoid representing a temporary choice
  as a saved setting even for diagnostic purposes.

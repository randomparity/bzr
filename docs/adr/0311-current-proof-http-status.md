# ADR 0311 — Report server failures during current credential proof

## Status

Accepted for #1535.

## Context

[ADR 0024](0024-bounded-bug-adjacency-contract.md) requires proof before adjacency
can attribute a denial to the bug when using an API key. A server outage during that
check used to suggest a bad key. [ADR 0275](0275-sign-in-detection-failures.md)
covers sign-in detection only.

## Decision

Classify HTTP 429 and 500–599 from the current-method `rest/valid_login` check
as HTTP failures. Preserve the status and supported numeric delay on 429 or 503
under [ADR 0222](0222-json-error-recovery-metadata.md). Keep the single request,
without redirects or retries. Other unsuccessful statuses and negative results
remain authentication failures.

## Consequences

Adjacency stops without a result. Scripts should handle exit 5 (`http`) as well as
exit 9 (`auth`). Blockers still reports an undetermined denial with its HTTP status.
[Query comparisons](0281-query-departures.md) still succeed and now label these
undetermined departures with `error` set to `http`.

## Considered & rejected

- **Keep exit 9 throughout.** judgment: a misleading prompt to replace a potentially good key.
- **Translate errors in adjacency alone.** verified: `src/commands/query/departures.rs`
  at d8feee39 reads the same proof error's type directly. It would still report `auth`.
- **Reuse detection's full policy.** verified: ADR 0275 permits additional probes and
  gives 404 a special meaning. Both would change the proof contract beyond #1535.

# ADR 0280: Compare complete saved-query observations

## Status

Accepted for #1505.

## Context

A short page can reflect a server limit. Dropping a previous match on that evidence can
mislead a triager. A later explanation of a departure (#1509) needs the last observed
timestamp for that particular bug. Weekly reports have separate retention rules (ADR 0023).

## Decision

Give `query snapshot NAME FILE` and `query compare NAME FILE` their own read contract.
Use an explicit positive page size, ascending ID, offset zero, then advance by rows
received until a successful empty page. Use the same transport for successive pages.
Reject missing data, inconsistent ordering and failed reads before publishing a result.

Save a versioned JSON object, independently of the stdout format. Bind the file to the
credential-free endpoint, query name and entire saved definition, even choices overridden
during collection. Record collection time, completeness, count and ordered ID and
`last_change_time` pairs. Publish the finished file at a new path chosen by the caller.
Compare membership and timestamps only after validating the file and the live scan.

## Consequences

A changed saved limit also requires a fresh file. Callers should protect the file like a
query export and compare with the same account. Membership reflects visibility. Concurrent
edits can affect a multi-request scan, and edits within a timestamp tick can be invisible.
The file has structural checks but carries no proof of origin. Users manage file retention.

## Considered & rejected

- **Keep only query run.** verified: at 7c87854e, `src/commands/query/run.rs` has no
  baseline input and `src/commands/runtime/search/paging.rs` treats zero as one request.
- **Add modes to query run.** judgment: reconciling overrides and partial windows with
  the complete-read requirement would obscure which options apply.
- **Use the weekly publisher.** verified: ADR 0023 assigns a run directory and latest
  pointer to that skill. #1500 requires caller-named files without managed state.
- **Bind only effective predicates.** judgment: accepting edits silently makes it harder
  to tell which saved definition a comparison used.

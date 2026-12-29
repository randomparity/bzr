# 0293. Run live smoke in a disposable checkout

## Status

Accepted

## Context

#1515 needs evidence about a specific build on a fresh multi-actor database. The
fixture owns the database and its two checks. Smoke leaves the data that search
policy needs. The latter changes a server-wide setting.

## Decision

Give each invocation a private build, fixture checkout, profile and loopback
endpoint. Use the pinned fixture's lifecycle for both checks in one project.
Require the selected build identity and positive completion evidence alongside
successful exits. Discard raw output because it can contain private state.

## Consequences

Parallel runs can cost separate release builds. A port lost before Compose binds
fails setup. A maintainer updating the pin must check the output contract as well
as the fixture's lifecycle and port configuration.

## Considered & rejected

- **Keep just the matrix.** judgment: This misses the requested cross-project proof.
- **Reset an operator's fixture.** verified: At bzr-live
  `251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f`, `scripts/lifecycle` derives the
  project from the checkout path and reset removes its volumes.
- **Reimplement the checks here.** judgment: Duplicating assertions would make
  it harder to identify the revision that defines success.

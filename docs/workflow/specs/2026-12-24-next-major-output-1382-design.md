# Next-major output contract (#1382)

The design is [ADR 0259](../../adr/0259-next-major-ndjson-records-and-action-names.md). This page
holds only what the ADR does not: the bounds of the change and how it was checked.

## Scope

One ADR, and a pointer in `docs/bzr-cli.md` that marks the change as scheduled. No runtime,
schema, test or `SCHEMA_VERSION` change; the next-major maintainers own those. The output layer
stays the owner of these shapes, so no ownership moves.

## Failure model

- Actors and deployments: people and agents who script `bzr` against its reference page; the
  maintainers who implement the next major from the ADR.
- Invariants and assets at stake: the published contract. The reference page must describe the
  current binary, and the ADR's "now" examples must match it.
- Accepted failure classes:
  - The "now" examples age if a minor release changes these commands first; the ADR names the
    commit they were captured from.
  - The Bugzilla reads were captured against a mock server. The shapes come from `bzr`, not from
    the server; the error text is an example.
- Covered elsewhere: proof of the future behavior, by the acceptance tests in the ADR.

## Validation

- "Now" examples. Mode: task-test-not-applicable; a Markdown example has no executable consumer.
  Compared once with the output of a build of the base commit.
- "Next" lines and the reference pointer. Mode: task-test-not-applicable; they describe behavior
  that does not exist yet. The existing tests that read `docs/bzr-cli.md` still run.

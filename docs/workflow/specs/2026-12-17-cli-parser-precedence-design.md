# CLI parser and precedence repairs (#1334)

## Problem and authority

The four defects in #1334 violate existing CLI contracts. Scope is frozen in
https://github.com/randomparity/bzr/issues/1334#issuecomment-7808062125.
Operator approved the design and explicitly preserved date overrides with search/URL input.

## Design

Use existing ownership: Cli supplies global yes and server through CommandContext.
Delete local MigrateToKeyring.yes and RunArgs.server and migrate direct constructors/consumers.
Migrate handler reads ctx.assume_yes() before config or keychain access.
Query run passes no local override to with_server_selection; explicit global selection wins,
then saved-query selection, then the normal configured default. Keep the helper's flag
parameter for its independent URL-search caller. No persisted model or new flag is needed.
Add comma delimiter to ListArgs.id. Repeated IDs remain supported.
Add tag to FILTER_FLAG_ARGS and apply the same conflicts to UpdateArgs.search.
The bounded manual filter set is BugFilterArgs and BugActorFilterArgs; dates, sorting,
limit and projection remain modifiers, including with URL/search input.

## Success

- Global --yes and -y before/between/after subcommands reach migration confirmation.
- Omitting confirmation still refuses migration before keychain reads or writes.
- Global --server works before/after query run; server-url conflicts in both placements.
- Saved-server fallback survives when no global server is supplied.
- ID lists accept commas, repetition and combinations; malformed numeric IDs still fail.
- Save/update reject search versus each of the 16 manual filter flags and URL versus
  those flags/search. Structured filters combine; date modifiers remain valid.

## Failure model

- Actors and deployments: local CLI operators and CI on the supported release targets;
  authenticated named servers and credentialless public Bugzilla reads.
- Invariants and assets: confirmation gates keychain access; explicit server selection wins;
  IDs retain their meaning; incompatible query modes fail before persistence/network access.
- Accepted failure classes: OS keychain availability remains environment-dependent; live
  confirmation tests use missing-server errors after approval rather than real credentials.
- Covered elsewhere: naming/environment #1335; filter/projection expansion #1336;
  server response compatibility remains exercised by the existing functional harness.

## Alternatives and consequences

Retaining duplicate fields would preserve split ownership and conflicts; deleting them is
required by the approved design. A new query-mode abstraction adds no needed behavior.
No ADR: this restores explicit existing contracts; no independent architectural decision.
ADR0182 remains reserved but unused, index unchanged.

## Validation

Plan inventories focused executable evidence for each changed contract. Run parser tests red
before implementation and green afterward; run migration/query command tests after consumer
migration. Extend existing functional phases and run make functional-test-all on supported
Bugzilla versions. Use make lint and make test before committing code; retain command exits.

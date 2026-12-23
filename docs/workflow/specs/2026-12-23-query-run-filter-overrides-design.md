# Query run filter overrides

Scope: [#1379](https://github.com/randomparity/bzr/issues/1379#issuecomment-7981915686).
Decision: [ADR 0242](../../adr/0242-query-run-filter-overrides.md).

## Problem

`query save` and `query update` accept sixteen shared filters, while `query run`
accepts eight. The separate run argument type also repeats field selection.
Operators cannot reuse a saved workflow with a different product, status or actor.

## Scope and authority

The frozen charter requires invocation-only replacements for the sixteen filters
from `BugFilterArgs` and `BugActorFilterArgs`: product, component, status, priority,
severity, whiteboard, target milestone, version, operating system, platform,
resolution, QA contact, URL, tags, assignee and creator. Operator D247 applies this
to structured, free-text and imported URL queries. Root-delegated approval
“Approve #1379 shared arguments and per-run filter replacements” authorizes shared
arguments and additive `Overrides` options while preserving public defaults.
Exclusions are empty; narrowed from issue: none.

## Architecture and behavior

`RunArgs` flattens existing `BugFilterArgs`, `BugActorFilterArgs` and `FieldArgs`.
The old `QueryRunFilterArgs` and its test-only re-export are removed; direct test
constructors migrate to the shared arguments. Shared flag spelling, repeatability,
negation and field selection apply without a second definition.

`RunArgs::filter_overrides(&self) -> Overrides<'_>` borrows supplied lists. An empty
CLI vector means omitted; a repeated flag supplies the complete replacement list,
including repeated identical values. Explicit empty-string resolution is a supplied
one-element list. There is no new CLI clear operation.

The public non-exhaustive `Overrides<'a>` gains optional borrowed lists for
product, component, status, assigned_to, creator, priority, severity and tags.
Existing fields and `Default` constructors remain. The existing field-access macro maps
`FilterField` to its option through a private accessor; `SearchParams::apply_overrides` iterates
`FIELD_MAPPINGS`, copying only supplied lists. Public `Some(&[])` still clears a list.
Scalar limit/date/field overrides retain existing behavior.

`run::handle` loads and borrows the saved query, creates owned search parameters,
applies overrides and follows the existing execution path. No persistence is
added. URL-imported recognized filters already occupy typed fields; replacing
those fields also removes raw pairs on the exact outgoing REST key for each
supplied list, so imported REST aliases cannot reintroduce an old value. Omitted
filter keys, free text and unrelated raw URL parameters, including raw boolean
charts, are retained. Existing chart collision and bare actor-negation errors remain.
Field, server, date, sort, count and paging selection keep their current precedence.
The outgoing request, rather than just the intermediate struct, proves application.

## Success

For the sixteen named filters and each of the three saved query kinds:
- Supplied values replace that field for one invocation, omitted values survive,
  and saved query serialization is unchanged by execution.
- Multiple values retain CLI order and replace the old complete list.
- Actors and tags reach the actual search request using the existing transport encoding.
- Free text and unrelated imported parameters survive; existing selection and
  validation behavior continues for fields, server, dates, sort, count and paging.

## Global Constraints

Rust/Cargo 1.89.0 is the project floor. No dependencies or toolchain changes.
Preserve the current-thread Tokio runtime. Supported release targets remain
x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu, powerpc64le-unknown-linux-gnu,
s390x-unknown-linux-gnu, aarch64-apple-darwin, x86_64-pc-windows-msvc and
aarch64-pc-windows-msvc. User output uses Writers. Unit tests use sibling files.

## Failure model

- Actors and deployments: local operators and CI invoke the CLI against supported
  Bugzilla REST/XML-RPC deployments; public read-only and authenticated requests.
- Invariants and assets at stake: saved query content, selected request destination,
  actual filter values, field projection and existing input error behavior.
- Accepted failure classes: server-side search interpretation and unavailable
  capabilities retain existing client/server errors; this change does not redefine
  free-text grammar or raw boolean chart expressions. It preserves them as inputs.
- Covered elsewhere: existing search normalization owns encoding and chart validation;
  existing connection selection owns credentials/server precedence; config storage
  owns locking and persistence. Filter replacement does not write saved query data;
  existing connection detection may still cache per-server settings.

## Threat model

- Boundary inventory: widens the existing local CLI-to-search boundary with eight
  existing filter flags; adds no destination, credential or execution boundary.
- Actor model: local operators control arguments and saved configuration; remote
  Bugzilla controls responses. Ordinary local CLI/config trust remains unchanged.
- Controls: clap handles argument shapes; existing normalization rejects bare actor
  negations and negation/raw-chart collisions; existing transport encodes values;
  existing context resolves server/auth independently of filters. Transport URL
  diagnostics use existing URL sanitization; debug tracing can include filter values.
- Explicitly out of scope: new search grammar, new auth/TLS behavior and hostile
  local configuration protection are owned by existing subsystems; no new controls
  or remote probing are introduced. Synthetic test fixtures use no actual credentials.

## Validation

Parser tests cover the sixteen filter flags, repeated and omitted values, and shared
field arguments. Type tests cover replace/retain/explicit-empty-list semantics.
Request tests execute structured, free-text and URL saves with replacements,
assert exact repeated pairs, including imported aliases such as raw `status` beside
typed `bug_status`, retained filters, free text/raw parameters, field/server
selection and unchanged saved query content. Existing errors are exercised for bare
actor negation and raw-chart collision. Functional phase 14 creates bounded fixtures
and confirms live replacements, actors/tags, repeated/retained values, saved-content
stability and credentialless reads. `make check-commit`, `make lint`,
`make skills-test` and `make functional-test-all` gate handoff.

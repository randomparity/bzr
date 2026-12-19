# Validation error field attribution (#1371)

## Problem and authority

Command validators identify invalid inputs in prose while omitting the existing structured
`field`. Bug view rejects single-ID `--permissive` generically; comment list already emits
`permissive`. Missing bug-create fields, lifecycle status and empty component fields show
similar gaps. The frozen scope is [WORK:SCOPE](https://github.com/randomparity/bzr/issues/1371#issuecomment-7869050334).
D123: "Approve the #1371 design". D126: "Include the shared validator and tests" in
[updated scope](https://github.com/randomparity/bzr/issues/1371#issuecomment-7869984340). Issue #1330 supplies context; #1372 owns batch error metadata.

## Success

For validators under `src/commands/` and their direct dispatcher validation in `src/lib.rs`,
add `error.field` whenever the
rejected input identifies exactly one CLI flag or JSON field. Preserve established equivalent
field strings, use canonical `--long-flag` for new CLI attribution without precedent, and exact
JSON keys for explicit field validation. Keep cross-field conflicts and missing alternative
sources unassigned. Omit newly added `value` metadata by default. Preserve messages, exit
codes, categories, validation ordering and schema. Both `--output json` and `--output ndjson`
expose the same detail. Existing field/value sites retain their established behavior.

## Architecture and alternatives

Where the owner retains the responsible source, extend its validation site with `BzrError::input_field(message,
field, None)`. `InputValidation` already holds optional field/value; `structured_detail()`
and the dispatch formatter already publish them in machine formats. No formatter, schema,
error model, dependency or interface addition is needed. Shared validators should attribute
at their owner using their existing field/flag argument. JSON callers retain source naming
when shared validation runs after CLI overlay: for newly attributed fields, map the known
logical field to its exact JSON key only when the corresponding CLI override was absent.
Keep existing structured fields untouched. This uses existing arguments and InputValidation
metadata, without a new source model or persisted bookkeeping.
Where materialization loses the source, retain the explicit body choice before consumption;
where overlays lose it, use the caller's existing arguments to remap only newly added metadata.
This includes scalar JSON alias/comment/comment_file/expect_unchanged_since and returned
validation errors from single-update apply_checked, not just list building. Search callers
attribute explicit CLI values to their flags and imported values to --from-url; saved-only
settings and implicit body fallbacks remain generic. Do not change validation ordering.
No ownership transition, obsolete compatibility path or migration is required.

Rejected alternatives: deriving fields by parsing English messages couples consumers to prose;
normalizing existing field strings changes established behavior beyond D123; a central validator
registry adds an independent source of truth. Local attribution is the smallest extension.
No ADR is needed: the existing input_field contract and explicit operator naming decision govern
this change; there is no new architectural contract. Reserved ADR0223 remains unused.

## Attribution decisions

The audit includes generic `BzrError::input` and direct `InputValidation` constructors, plus
existing field validators used as naming precedents. Do not turn a config/IO/auth/server failure
into input validation. Do not infer a JSON member by parsing serde's message: malformed documents
and typed-deserialization failures identify `--from-json`; explicit missing/invalid member
checks identify their JSON key. An array index remains in the existing message, not the field.

| Responsibility | Attribute | Leave generic |
| --- | --- | --- |
| bug view | `permissive` as comment list | unrelated transport/resource errors |
| create | required product/component/summary, empty comment-tag/with-comment | description/editor completion and source conflicts |
| lifecycle / external-bug / component update | status or exact named flag | empty aggregate update |
| bug update | empty list named by helper, alias arity | status/resolution/dupe conflict, no change |
| JSON create/update and shared loader | explicit member keys; malformed source `--from-json` | alternate IDs, source conflicts |
| template/query | invalid `--clear` | no filters or no changes |
| attachment | uniquely invalid named flag | alternatives, combined source requirements, server filename failures |
| search projection / URL import | uniquely identified selection flag or `--from-url` | selection combinations and paging arithmetic with multiple inputs |
| direct dispatcher | unsupported `--dry-run` | server-selector pair conflict |
| auth / config / skills | uniquely responsible explicit CLI flag | environment/editor/process failures or multi-flag conflicts |

The table describes decision rules, not permission to skip command families. Resolve contextual
ambiguity by inspecting callers; if more than one flag/member could repair the same failure,
retain the generic error. Required logical product/component/summary is unambiguous even when
it may be supplied by a template; follow the existing JSON-create product/component/summary logical-field precedent.
Positional-only failures retain their existing metadata. No new rejected values are necessary for this outcome. Preserve existing human messages;
pre-existing message interpolation or existing value policies are not broadened here.

## Effective source corrections (D126)

Projection attribution uses the same nonblank-token normalization as request construction.
A blank --fields or --exclude-fields override contributes no effective source. When an
imported URL still supplies the rejected selection, identify --from-url. In the shared
FieldProjection::resolve owner under src/validation/fields.rs, an empty result caused by
a nonempty exclusion with no effective include identifies --exclude-fields; mixed effective
selections stay generic. Keep the existing unknown-token taxonomy and previously set values.
Explicit config import-bugzillarc --path identifies that flag for unassigned input failures
from loading/resolving the selected document, including a document with no importable URL.
Default discovery stays unassigned and Config errors retain their category and details.
These are extensions of existing owners, without signature changes or a new error model.

## Global constraints

Rust/Cargo 1.89.0; current-thread Tokio runtime; no dependency or toolchain changes.
Preserve established field names, human messages, exit codes, categories and schema.
New attribution omits rejected values; explicit JSON members use exact keys.
Support declared release targets x86_64, arm64, ppc64le and s390x; add no host assumptions.
Do not edit tests/functional/phases/08b-bugs-paging.sh or #1390 transport, fixtures or images.

## Failure model

- Actors and deployments: local terminal operators and script/agent callers invoking the CLI
  on declared release targets; credentialless and configured invocations; real Bugzilla servers.
- Invariants and assets at stake: stable machine fields, exit/category/message compatibility,
  sensitive input omission from newly added metadata, absence of guessed blame.
- Accepted failure classes: none for uniquely attributable command validation. Generic errors
  remain appropriate for ambiguous multi-input failures and environment/process failures.
  Existing message interpolation is preserved per D123; new value fields do not copy it.
- Covered elsewhere: #1372 batch per-item recovery; #1370 retry/HTTP/XML-RPC metadata;
  #1390 transport/paging integration and fixtures; existing schema drift guardrails.

## Threat model

1. **Boundary inventory.** No entry point is added. Existing CLI arguments, JSON/stdin
   and file content cross into validators; newly attributed failures enrich the existing
   machine-error output boundary with its optional field name.
2. **Actor model.** Local operators and script callers control arguments and input documents;
   those values are untrusted data. Bugzilla controls server-returned status names. Trust the
   command's static flag/member identifiers and existing caller overlay rules, not input text.
3. **Control per boundary.** Retain existing validation, authorization and ordering. At the
   input/output boundary, use known identifiers with new value metadata omitted. Shared
   callers retain explicit source context before consuming it; JSON/URL/saved callers correct
   new attribution using existing arguments, leaving ambiguous and implicit sources generic.
   Preserve existing structured fields and error categories. Existing serde JSON serialization,
   schema checks, sibling tests, source/override matrices and negative-control mutation checks
   verify the specified output controls. Existing message interpolation follows D123.
4. **Explicitly out of scope.** The Failure model's existing accepted classes and owned
   coverage apply: pre-existing message/value rendering, #1372 batch recovery and #1370/#1390
   transport policy. This metadata change supplies no new authorization or transport policy.

## Validation and delivery

Use sibling tests for direct validators and dispatch/integration cases for serialized envelopes.
Cover comparable permissive errors, missing required fields, status/list/empty flags, explicit
JSON members versus malformed source, sensitive sentinel values omitted from new metadata,
and conflicts/no-change errors without field. Extend a dedicated functional phase with JSON and
ndjson checks, including credentialless pre-network failures; run the real-container suite.
Do not claim live server proof from mocks. Run focused red/green, make check-commit and make lint;
mandatory pre-push make test owns final full local verification. Skills payload unchanged means
skills-test is not applicable. Independent design/scope and final branch/security reviews remain
required; security review is defensive static conformance to these specified controls.

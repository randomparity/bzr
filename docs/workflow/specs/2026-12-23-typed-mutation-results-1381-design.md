# Typed mutation results (#1381)

## Authority and outcome

Implement [#1381](https://github.com/randomparity/bzr/issues/1381) under the
[frozen scope](https://github.com/randomparity/bzr/issues/1381#issuecomment-7990007482).
The operator approved: "Approve #1381 typed mutation results and schema 4.0.9".
D241 fixes the resource names and the new imported/downloaded actions.
[ADR0007](../../adr/0007-json-output-schema-version-envelope.md) governs the additive patch.
No new architectural decision is needed.

## Global Constraints

Rust 1.89.0, matching the project MSRV; current-thread Tokio; no new dependencies.
Preserve existing public Rust interfaces, command arguments, error behavior and table output.
Preserve existing JSON keys/values, action strings including install, requested bug-tag
deltas, nested per-item statuses, and NDJSON record boundaries.
Supported release targets remain x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc and aarch64-pc-windows-msvc.

## Scope and success

C1. Add exactly these missing discriminators to the six named mutation families:

| Existing output | Add resource | Add action |
| --- | --- | --- |
| auth login/logout | auth | keep logged-in/logged-out |
| saved template mutation | template | keep lowercased saved/updated/deleted |
| saved query mutation | query | keep lowercased saved/updated/deleted |
| config import-bugzillarc | config | imported |
| bulk attachment download | attachment | downloaded |
| skills installation | skills | keep install |

C2. Auth, bug-tag, external-bug and component-update success payloads, plus the
component preview, use serializable result structs in their resource output modules.
Bug-tag retains bug_id, added and removed; external-bug retains bug_id, tracker_id,
external_id and created/updated/removed. Component update retains product/component;
its preview retains changes with description/default_assignee/is_active, including nulls.

C3. New schemas auth-result, saved-result, config-import-result and skills-install-result
describe the newly covered outputs; update attachment-download-batch-result for its markers.
Existing tag-result describes comment tags and stays unchanged: add bug-tag-result for
the requested bug delta. Keep existing external-bug/component schemas and validate real
serialized result types against them. Register schemas in sorted order and document them.
Bump SCHEMA_VERSION from 4.0.8 to 4.0.9 and synchronize approved current-version examples.
Collector version synchronization remains owned by #1343.

C4. JSON uses the existing versioned envelope; NDJSON remains one bare mutation-result
record for each named output. Preserve the current bulk wrapper, summary, empty arrays,
optional nested fields and partial-failure statuses. Auth results serialize only the
server alias, resource and action, excluding tokens, passwords and email credentials.
Local operations and previews retain their credentialless paths.

Exclusions: NDJSON reshaping, action renaming and tag semantics belong to #1382.
Narrowed from issue: none. No authentication, persistence, transport, CLI or dependency
behavior changes are introduced.

## Components and data flow

Extend the existing ResourceKind with Auth, Template, Query, Config and Skills and
ActionKind with LoggedIn, LoggedOut and Imported. These enums and output resource modules
are crate-private; inspection of output/mod.rs and reexports confirms no public exposure.
Add Clone/Eq/PartialEq as required by the existing skills-result derives.

Resource-owned constructors build AuthResult, BugTagResult, ExternalBugResult,
ComponentUpdateResult and ComponentUpdateDryRunResult using typed discriminators.
The command layer retains validation, network calls and human strings; only its inline
JSON construction is replaced. Component preview changes remain nullable typed options.

Move the private config-import presentation struct to output/resources/config.rs and
add resource/action there. Update skills and bulk-download internal result literals with
ordinary marker fields and derived Serialize. Preserve the public API by keeping these
types behind their existing crate-private modules; no custom serializer or compatibility
path is needed.

The two template/query wrappers construct a shared SavedResult with their resource,
preserving verb.to_lowercase(); write_saved renders that typed value and human message.
This groups the payload into one argument within the repository's five-argument lint.
No broader result envelope or generic mutation abstraction is added.

The viable smaller alternative is leaving inline JSON and only inserting markers. It
does not meet C2 or let drift tests serialize the owned mutation types. A universal
generic result abstraction is unnecessary for these distinct existing payload shapes.
Extend the coherent output owners and remove the obsolete inline payload paths instead.

## Failure model

- Actors and deployments: local CLI operators and automation consuming JSON/NDJSON on
  the declared release targets; isolated CI/unit fixtures and real stock Bugzilla 5.0,
  5.2 and 5.3 containers; mocked XML-RPC extension fixtures and the existing RHBZ comparison arm for
  external/component success.
- Invariants and assets: C1-C4 payload compatibility, local credential confidentiality,
  stable exit/status meanings and record counts, and functional-test fixture cleanup.
- Accepted failure classes: extension-only successful writes are unavailable on stock
  containers; mocked XML-RPC success tests cover fields. Stock phases cover component refusal,
  add external-bug refusal, and exercise offline previews. The separate existing
  make functional-compare-rhbz arm exercises live extension successes; it is coordinated
  separately and its availability/result is reported explicitly.
- Covered elsewhere: next-major semantic normalization #1382; collector schema-version
  synchronization #1343; existing Writers and JSON encoding own terminal/bidi escaping;
  existing command/client code owns authentication, authorization and transport errors.

## Threat model

- Boundary inventory: no added/widened network or credential boundary. Existing server
  aliases and mutation values cross from config/API/CLI inputs into result serialization.
  Auth login/logout continue to obtain/use credentials only in existing command/client code.
- Actor model: local automation controls its CLI/config and synthetic server fixtures;
  a remote Bugzilla server may return untrusted data. Trust existing validation and
  credential resolution, without extending their authority.
- Control per boundary: typed AuthResult constructors receive only the server alias;
  result serialization passes through existing Writers/formatting; credentialless paths
  and refusal/error behavior remain in their existing handlers. Exact-key and secret-
  absence tests cover synthetic auth success, including JSON and NDJSON.
- Out of scope: broader vulnerability discovery, real credential extraction/keychain
  access and network probing; this is a limited defensive check of the specified output
  confidentiality and compatibility controls.

## Validation

Use focused executable tests first, observe missing-marker failures, implement, then
observe green. Tests compare preserved payload fields, absent secrets, table strings,
JSON envelopes and bare NDJSON record counts. Schema tests serialize real result structs
and reject missing/wrong discriminators and extra fields; bug-tag has its own schema.
Exercise empty/mixed/failed bulk results and global/project skills results.

Extend the existing relevant functional phases for the named outputs and schemas,
including credentialless local operations/previews. Stock extension refusals and preview
contracts remain real-container checks; XML-RPC fixtures prove extension success shapes.
Account separately for make functional-compare-rhbz against its real extension fixture;
stock functional-test-all does not include that arm.
Run make check-commit, make lint and make skills-test, followed by the coordinated full
make functional-test-all matrix before PR creation. Keep final candidate checks and
independent branch/security review separate from baseline evidence.

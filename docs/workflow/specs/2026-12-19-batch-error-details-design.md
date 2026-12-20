# Batch failure error identity — #1372

## Authority and outcome

Frozen scope: [q1372-fab76661](https://github.com/randomparity/bzr/issues/1372#issuecomment-7876091020).
D130: “Approve the #1372 design and 4.0.5 scope”.
Add optional typed identity to the four batch failure item families without changing messages,
targets, steps, files, table rendering, single-item output or command exits. ADR 0007 governs
additive schemas; ADR 0014 keeps item detail on stdout and summary errors on stderr.

## Components and data flow

Keep command execution, resource output types and existing error classification ownership.
Add internal `BatchErrorDetails` in `src/output/resources/batch_error.rs`, exported only within
crate through `resources/mod.rs`. Its `error_type: &'static str` and `exit_code: i32` come solely
from `BzrError::error_type()` and `exit_code()`. An `Option<BatchErrorDetails>` is flattened into
`BatchFailure`, `CreateFailure`, `UploadFailure` and `BugViewFailure`: both keys or neither.
Existing string constructors remain useful for genuinely unavailable metadata. Typed producers
attach the identity pair while holding the original error; strings are never parsed for identity.
No variant details, api_code, offending values, request data or credentials are copied.

Positional and JSON-array update/comment-tag failures, JSON-update preflight collisions and
upload/privacy failures capture the original error identity.
Permissive view failures keep the requested string ID, including aliases, and metadata survives
field projection. Strict view still returns its original error without a batch result.
`not_attempted` upload items remain untyped; they do not inherit the failure that stopped the loop.

Compound create already turns typed errors into `SubStepFailure` before JSON batch create sees
them. Carry the optional pair in that type with `serde(skip)` and transfer it into `CreateFailure`
alongside its existing step/file/message. Single compound create/update/clone serialization stays
unchanged. The shared runner still announces failures using existing escaped error formatting.
Its caller migration consists only of metadata capture and transfer; no old execution path is kept.

The four payload schemas gain optional string `error_type` and integer `exit_code` (1..16), with
mutual presence required via reciprocal allOf/if/then required rules supported by the existing
schema checker. Existing objects without either remain valid. Closed objects still
reject unrelated fields. Bump `SCHEMA_VERSION` 4.0.4→4.0.5 and current pins/examples in schema
tests, functional phases, README, CLI reference and the two embedded reference documents.
Historical ADRs/specifications/plans retain their historical versions.

## Alternatives and ownership

The clean extension above shares only the already-repeated identity extraction. Independent
optional fields permit half identities; parsing strings invents information; copying structured
variant maps exposes unrelated data. Moving details into stderr would reverse ADR 0014.
No ownership move, dependency, new CLI surface or new ADR is needed: the public addition is
already selected by #1372/D130 and its compatibility policy by ADR 0007. Optional ADR0225 stays
unused and the campaign owns the index.

## Success

- In batch update, permissive view, upload and JSON create, typed failures publish the existing
  BzrError identity pair and preserve their existing message and correlation fields.
- In those four families, absent typed evidence omits both keys; unattempted upload items omit both.
- JSON batch-create compound failures retain the typed pair across the intermediate result;
  single-item and table output remain as before.
- The four schemas accept old and new item shapes and reject malformed new metadata.
- Process exits remain exit11 for failed mutation batches and the existing view policy.

## Failure model

1. Actors and deployments:
   - Local CLI operators and scripts using JSON/NDJSON/table output against Bugzilla REST/XML-RPC.
   - Authenticated mutations; credentialless public permissive reads; mocked unit boundaries and
     supported real-container functional tests.
2. Invariants and assets at stake:
   - Existing stdout/stderr contracts, exact messages/correlation, redacted diagnostics and exits.
   - Partial writes must retain step markers so callers do not duplicate comments/attachments.
   - Item identity is classification evidence, not permission to replay a write.
3. Accepted failure classes:
   - Untyped/generated messages lack identity; omission is required rather than guessed detail.
   - Old readers rejecting new optional fields must use the advertised schema version (ADR 0007).
4. Covered elsewhere:
   - Existing BzrError display owns message redaction; existing table writers own terminal escaping.
   - #1370 owns recovery metadata; #1371 owns field attribution; no change to those policies.

## Threat model

- Boundary inventory: no new input or permission boundary. Existing server errors enter typed
  command failures and cross into machine-readable stdout via the four batch serializers.
- Actor model: Bugzilla controls response messages; local scripts control inputs and read output.
  Trust existing BzrError classification, not server prose, for identity.
- Controls: copy only static type and numeric exit from existing typed methods; keep existing
  redacted Display messages and escaped table writers. Preserve privacy stop and not_attempted
  semantics. Defensive review checks these controls statically with synthetic fixtures only.
- Outside scope: transport/authentication policy and existing server-message content policy stay
  with their current owners; no credential probes, vulnerability discovery or new secret handling.

## Validation

The implementation plan inventories focused red/green contracts. Extend existing mixed-result
producer tests for update, view, upload and JSON create, including compound sub-steps. Validate
atomic omission, redaction, schema compatibility and unchanged single/table formats. Add live
functional phase assertions for the changed output, including credentialless view. Run canonical
make check-commit, make lint, make skills-test and coordinated make functional-test[-all] before
PR publication. No functional result is claimed until it executes against the tested binary.

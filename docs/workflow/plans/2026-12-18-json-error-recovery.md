# Implement JSON error recovery (#1370)

Goal: expose temporary failure separately from safe whole-command replay.
Architecture: error.rs owns classification and additive HTTP/XML-RPC context; dispatch supplies
whole-command safety; the existing formatter publishes owned redacted metadata.
Stack: Rust/reqwest/serde/Tokio, wiremock tests, Bash functional phases.
Expected implementation size: 1850–2300 changed lines (L) — error context/accessors, transport
capture and caller migrations, dispatch proof, direct/integration/functional tests, docs/version
pins. The original 950–1500 estimate undercounted direct runtime pattern readers and transport
boundary fixtures. At the estimate-correction checkpoint the implementation had 1,867 changed lines,
including 325 in the new recovery module and its tests. These changes implement the existing file map and
verification inventory; behavior and scope are unchanged. Keep the original 1000-line denominator.
This revises the estimate, not the frozen completion criteria or the four-times overrun rule.

## Global Constraints

Rust 1.89.0 MSRV; current-thread Tokio runtime; no new dependencies or automatic retry changes.
Preserve existing BzrError constructors through additive variants; migrate in-repo policy matches.
Keep secrets behind existing bounded-body and dispatch redaction controls; add no raw response
fields.
Do not implement #1371 field attribution or #1372 per-item batch metadata.

Authority:
[scope q1370-d99a2cf6](https://github.com/randomparity/bzr/issues/1370#issuecomment-7860071724).
Use the reviewed [spec](../specs/2026-12-18-json-error-recovery-design.md) and ADR 0222 together.
Base main at 3f5bb784; denominator 1000; iterating review. One task because transport context,
classification, and dispatch proof form one externally testable recovery contract.

## File and ownership map

- src/error.rs/error_tests.rs: retain owning error enum, extend context, accessors and metadata.
- src/error/recovery.rs/recovery_tests.rs: new conservative whole-command proof; dispatch consumes
  it.
- src/http.rs/http_tests.rs: add header snapshot helper using existing parse_retry_after; no retry
  edits.
- src/client/response.rs/response_tests.rs: capture metadata before bodies and retain it on errors.
- src/client/transport.rs/transport_tests.rs: metadata on initial/retained/selected relayed 401/403
  auth refusals.
- src/client/auth/valid_login.rs/valid_login_tests.rs: keep Auth/exit 9 while retaining proof
  refusal.
- src/client/resources/server.rs/server_tests.rs: Hybrid combiner retains final typed evidence.
- src/client/resources/comment_tests.rs and src/xmlrpc/resources/bug_adjacency_tests.rs:
  direct HttpStatus consumers use underlying() while preserving status and request counts.
- src/client/resources/{bug,group,user}.rs and sibling tests: accessor migration preserves policies.
- src/commands/classification.rs: accessor migration preserves disabled-classification code 900.
- src/commands/runtime/shared/field_catalogue.rs: descend through context for existing annotation.
- src/xmlrpc/protocol/{client,fault}.rs and sibling tests: HTTP context and numeric/fault-code
  state.
- src/lib.rs/lib_tests.rs: dispatch gates retryable with whole-command proof while redaction is
  alive.
- src/main.rs/main_tests.rs: default startup booleans and schema-aware format assertions.
- schemas/error.json, src/output/mod.rs, tests/integration.rs: published metadata and 4.0.4 proof.
- src/commands/{whoami_tests.rs,bug/links_tests.rs,field_tests.rs,classification_tests.rs,
  component/create_tests.rs,runtime/shared/connection/mod_tests.rs}: runtime-only bare-variant
  assertions migrate to underlying()/status/code while retaining category and policy checks.
- src/commands/schema_tests.rs: update the exact schema version assertion.
- tests/functional/phases/18-completion-schema.sh: decoded-fault sentinel text and startup
  optional-key checks.
- tests/functional/phases/17-global-options.sh: only the exact EDITOR encoding error-object
  assertion gains transient=false and retryable=false, preserving message, exit, exact-key and
  no-editor checks (Decision 117).
- tests/functional/phases/18a-json-envelope.sh: real REST/XML-RPC/credentialless recovery
  assertions.
- tests/functional/phases/{08-bugs,08e-bugs-restricted-access,18d-dependency-analysis}.sh: version
  pins. The phase 08e pinned-header error reader also migrates its exact key set to include
  status, kind, transient and retryable. Its HTTP 401 refusal has kind=request and both false
  flags; preserve the hint, exit, no-replay and redaction checks.
- content/skills/bzr-dependency-analysis/scripts/collect.py and tests/test_collect.py: migrate the
  shipped strict error reader with old/current records, API 101 and incorrect-type fixtures.
- content/skills/bzr-reference/SKILL.md: metadata inventory and inconclusive capability wording.
- README.md/docs/bzr-cli.md and content/skills/bzr-reference/reference/{commands,json-recipes}.md:
  explain fields, conservative replay and constructor/runtime-match compatibility, update examples.
- docs/adr/0222-json-error-recovery-metadata.md and design companions: durable decision; root owns
  index.

Existing errors, retries, redaction and source classification stay with their current owners.
No existing path is kept as a migration shim: original variants remain the supported constructors;
new response context wraps them. No unrelated restructuring or new persistence is required.

## Task 1 — recovery contract and user-path proof

### Interfaces

Add enum variants with existing constructors unchanged:
```rust
HttpResponse {
    source: Box<BzrError>,
    status: u16,
    retry_after_secs: Option<u64>,
    kind: Option<HttpErrorKind>,
},
XmlRpcFault {
    message: String,
    code_status: FaultCodeStatus,
},
XmlRpcFallback {
    message: String,
    source: Box<BzrError>,
},
```
Add public copyable enums HttpErrorKind { Timeout, Connect, Request } and
FaultCodeStatus { Missing, Malformed }; each serializes only its fixed lowercase name.
XmlRpcFallback uses the current XML-RPC combined-message prefix/redaction and fixes its legacy
category/exit to api/4, is_transport_failure=true and permissive=false. Its final source owns
recovery metadata once. underlying()/underlying_mut() descend through HttpResponse only, retaining
XmlRpcFallback identity; api_code(), http_status(), is_transient() and structured_detail() delegate
to the final source when seeing XmlRpcFallback. Its first-leg evidence is diagnostic text only.
DispatchError still drops the source after its redacted snapshot; no source accessor is added.
HttpResponse Display delegates to source; XmlRpcFault preserves API-error display/redaction
with serialized sentinel -1. Its api_code() accessor returns None (no real numeric code).
Add these functions to BzrError (public accessors, crate-private context constructor):
```rust
pub fn underlying(&self) -> &Self;
pub(crate) fn underlying_mut(&mut self) -> &mut Self;
pub fn api_code(&self) -> Option<i64>;
pub fn http_status(&self) -> Option<u16>;
pub(crate) fn with_http_response(
    self,
    status: u16,
    retry_after_secs: Option<u64>,
    kind: Option<HttpErrorKind>,
) -> Self;
pub(crate) fn is_transient(&self) -> bool;
```
underlying recursively descends only HttpResponse. API code reads underlying Api. Status reads
outer HttpResponse or underlying HttpStatus. Context constructor updates an existing wrapper
rather than nesting it, retaining previously captured kind when the supplied kind is None. Existing
exit/type/fallback/permissive functions
read underlying; XmlRpcFault exit/type are 4/api and non-transport, because malformed fault data
must not become an accidental protocol retry. is_transient excludes response-size refusal and TLS
certificate failures identified from underlying failure causes rather than URL text, otherwise
typed timeout/connect or received 429/500–599. Refused-body kind
overrides the
default request kind for HttpStatus; normal HTTP refusals also expose kind=request.
structured_detail builds
underlying details then adds HTTP status/header context, transient, retryable=false; kind uses
underlying Http timeout first, connect second, request otherwise. XmlRpcFault adds api_code=-1 and
api_code_status for successfully decoded fault structs only.
Invalid XML/scalar syntax and nonstruct faults remain protocol XmlRpc, without api_code_status.

Add DispatchError::from_operation(error: BzrError, replay_safe: bool) -> Self, crate-private.
From<BzrError> delegates with false. During the existing owned/redacted snapshot, compute
retryable as error.is_transient() && replay_safe. No URL/body/source chain is retained.

Add crate-private error::recovery::is_replay_safe(cli: &crate::cli::Cli) -> bool:
Implementation: parse inline URL with reqwest::Url::parse; require HTTP(S), no query and no
fragment, and reject pin-now before matching command/action variants. Unknown routes stay false;
normal /bugzilla subpath remains eligible. No transport URL behavior changes.
Allow bug View only !web, Search only save_as.is_none() && from_url.is_none(),
List/My/History/Links/Adjacency;
Comment List/SearchTags; Attachment List/View; Product List/View; Component List/View;
User Search; Group View/ListUsers; Field Aliases/List; Classification List/View;
Server Info/Capabilities; Whoami. Default every other/new variant to false.
Source evidence: connection/target.rs resolve_inline_target sets persist=false and resolves only
inline/env credentials. Read resource handlers only issue reads and write normal output, not files
or browsers. Document named profiles as conservative false because helpers/discovery persistence
are not proved side-effect free. URL-import searches and saved-query runs can retain opaque raw
parameters (input/url_parser.rs, client/resources/bug.rs and commands/query/run.rs). Decision 119
keeps every invocation of these two forms false, including simple queries; no resolved-query state
or new public type is needed. Preserve their transient distinction and automatic retry behavior.
Dispatch's existing map_err calls from_operation with this proof before releasing its guard.

Add http::retry_after_secs(response: &reqwest::Response) -> Option<u64> using status 429/503,
headers().get(RETRY_AFTER), to_str().ok(), parse_retry_after, then Duration::as_secs. Existing
parse_retry_after and retry-budget code remain unchanged.

### Verification inventory

Decision 119 adds dispatch regressions for simple/opaque URL imports and saved queries in JSON and
NDJSON, retaining a direct-search positive. Add exact sorted schema-required keys
[exit_code, message, type] separately from the five current emitted keys in main and phase 18. Add
http_status() assertions for direct context/bare causes and final Hybrid HTTP/fault legs, with no
status or delay on decoded fault legs. Deliberately break each seam, observe failure and restore.


- Error semantics and metadata: Mode: focused-test. src/error_tests.rs named recovery_metadata
  matrix verifies raw/config/API/XML-RPC/HttpStatus/wrapped API/oversize/TLS/error-code delegation,
  status and reserved keys; new booleans or context assertions fail before implementation.
  Green: make test-one T=recovery_metadata.
- Whole-operation proof: Mode: focused-test. src/error/recovery_tests.rs named replay_safe covers
  each proven inline read true, query/fragment (including empty) and invalid/non-HTTP base false,
  normal /bugzilla subpath true; named profiles, web/save/download/write/dry-run/unknown and
  pin-now false. Green: make test-one T=replay_safe. Before implementation positives fail.
  A recovery regression compares failed connections on /cert and /bugzilla and keeps actual
  certificate-cause evidence non-transient, without changing
  existing display hints or TLS trust behavior. Green: make test-one T=recovery_tls_cause.
- Header handling: Mode: focused-test. src/http_tests.rs named recovery_retry_after tests 429/503
  numeric including 0 and u64 max, noneligible 500/200, date/malformed/overflow/absent values
  omitted.
  Green: make test-one T=recovery_retry_after. Before implementation helper is missing.
- XML-RPC code preservation: Mode: focused-test. fault_tests.rs named recovery_fault_code tests
  numeric positive/negative/-1, missing, malformed string/bool/nonstruct, code_status and redaction.
  Green: make test-one T=recovery_fault_code. Missing api_code_status is the expected red failure.
  parse_response fixtures distinguish decoded string code from invalid <int>bad</int> syntax.
- Response/caller closure: Mode: focused-test. client/response_tests.rs and transport/resource
  siblings assert metadata-bearing failures preserve existing fallback/hint/annotation behavior.
  Green: make test-one T=recovery_response. Missing status/guidance is expected red observation.
  Cover fatal strict plain-text 429 plus numeric guidance and a valid per-request 4xx outcome;
  refused 400 body timeout/truncation on both protocols; Api 102 over 404 must not invoke whoami
  fallback. With no email, replacing the underlying error with Api 32614 guidance must retain
  response status/kind and a refused-body timeout. With email, return the actual lookup result
  independently. Api 32614/plain HttpStatus 404 retain fallback; code 900/32610/100500 unchanged.
  Check initial/retained 401 and selected relayed Api 120 over 401 and 403 against their chosen
  status and kind,
  alongside existing API-code and request-count expectations; proof 503/Retry-After 12 stays Auth/9.
  Hybrid server info with failed REST extensions and final XML-RPC 503/delay keeps api/4, both
  attempt names and final recovery fields. Final decoded numeric -1 and missing fault code retain
  their distinct fields through the same combiner; source redaction remains intact.
- Dispatch/public formatting: Mode: focused-test. tests/integration.rs named recovery_dispatch
  uses wiremock 429/503 for inline read and authenticated write, both JSON/NDJSON, confirms
  booleans,
  original seconds, redaction and no write replay. main_tests.rs recovery_startup asserts false
  fields on usage/output failures in both formats and schema types. Existing integration helper
  assert_startup_envelope checks the two false booleans and five keys, retaining JSON/NDJSON
  envelope rules. Run make test-one T=structured_startup_errors and affected command test filters.
  Green commands:
  make test-one T=recovery_dispatch; make test-one T=recovery_startup. Fields absent is red.
- Published schema: Mode: focused-test. Extend main_tests.rs schema drift set with new variants
  and boolean type check; schema validates HTTP kind/status/delay/code-state and version 4.0.4.
  Green: make test-one T=format_dispatch_error_json_family_matches_published_schema.
  Negative mutation remove a declared key or change boolean type; observe failure then restore.
- Embedded collector compatibility: Mode: focused-test. test_collect.py cases named recovery
  accept old/current valid records and API 101 as not_found, reject unknown keys, string booleans,
  bool delays, negative delays and invalid enum values. Red: new fields currently rejected.
  Green: uv run --python 3.13 python -m unittest discover -s
  content/skills/bzr-dependency-analysis/tests -p test_collect.py.
  Run full ruff check and ty check --python-version 3.13 on the two scoped Python paths.
  Apply Ruff's documented --range to changed logical sections only, at --line-length 100;
  verify those ranges with --check. No repo gate requires full-file Ruff formatting. Disclose
  pre-existing file-wide formatting differences instead of absorbing approximately 464 unrelated
  changed lines. Baseline collector tests pass (49); ruff check passes. Add assert analysis is
  not None before the optional subscripts at test_collect.py:978/1018 to close the two exact ty
  diagnostics; unittest assertions do not narrow types. No new dependencies/floor changes.
- EDITOR direct reader: Mode: focused-test. Execute the editor-encoding Python block from
  tests/functional/phases/17-global-options.sh against the built binary. Red: the old exact
  three-key equality rejects both new false flags. Green: extend that object only and rerun
  the same block; bash -n and shellcheck check the changed phase. The required full real-container
  run also executes editor-encoding for bug create and comment add.
- Live path: Mode: focused-test. Extend 18a functional tests for credentialless REST/XML-RPC
  not-found errors (false/false, numeric 101), invalid input and startup usage in both formats.
  Green: make functional-test-all. Remove transient field on a test build to demonstrate assertion
  failure through focused functional phase test when available; otherwise direct red dispatch
  assertions already prove the shared field seam and full container run proves integration.
- Documentation/version examples: Mode: task-test-not-applicable for explanatory prose (no
  executable consumer). Embedded examples/schema pins are checked by make skills-test and the
  functional envelope checks, with build regeneration before guardrails.

### Execution steps

1. Stage tests by seam. First add public structured_detail/fault/formatter/collector assertions,
   run actual behavior-red on existing interfaces, then add missing-helper tests only alongside
   their seam implementation. Retain red observations without treating expected compile failures
   as behavior proof. Build no production behavior before design/scope approval.
2. Implement the enum/accessors/context helpers and classify structured metadata at the current
   error owner. Insert false defaults at main::format_error using map.entry().or_insert(false).
   Keep table display and numeric exit codes unchanged. Add the explicit replay proof and wire
   dispatch through from_operation; require error/replay tests green. Response/fault/end-to-end
   tests are expected red until their integrations below.
3. Snapshot status and parsed header before each consumed HTTP response. For normal REST,
   perform pinned auth hint annotation before wrapping. For strict adjacency decorate outer errors
  of the client-status resource parser as well as
   non-client errors; preserve valid per-resource outcomes. In read_refused_body capture kind
   inside refused_body_read_error before it is formatted into the existing HttpStatus, then attach
   outer status/delay without losing that kind. In transport.rs attach context to initial/retained
   401 and selected relayed 401/403 before direct returns bypass the response checker. In
  valid_login.rs
   decorate terminal proof refusal with its own status/delay while retaining Auth/exit 9. Keep
   display, fallback predicates, alternate-auth request counts and retry decisions unchanged. For
  XML-RPC wrap refused HTTP errors; on body read failure retain context.
   Do not wrap successful parsing errors solely because they followed HTTP 200.
4. Replace API-code guard patterns in client/resources/bug.rs (100500), group.rs (32610), and
   user.rs (32614/404) with accessors. In whoami use the original two variant patterns on
   underlying(); a generic http_status()==404 guard would incorrectly catch Api 102 over 404.
   If no email is configured, replace only *error.underlying_mut() with Api 32614 guidance and
   return that owned error, preserving the original response context. If email is configured,
   use the final user lookup result independently. Update runtime-only assertions in the mapped
   direct command tests, not just compile errors. For
  mutable message annotation use underlying_mut() to edit
   Api/HttpStatus fields in place, then return the original owned context. Preserve auth fallback
   predicates and all retry decisions; run existing affected test filters with new closure tests.
5. In fault_to_error distinguish members.get("faultCode") absent from present noninteger;
   preserve valid Value::as_i64 in Api including -1. Emit XmlRpcFault missing/malformed with typed
  code_status, serialized api_code=-1,
   existing faultString fallback, API-error display and redaction. Numeric real -1 has no status.
   Protocol parse errors, including invalid scalar syntax, stay unchanged. In server.rs construct
   XmlRpcFallback with the same combined REST/XML-RPC message and the owned final xml_err, keeping
   api/4/transport/non-permissive semantics and delegating only recovery detail to that final leg.
  Nonstruct stays XmlRpc.
  Require fault/response/full-dispatch tests green only after these steps.
6. Add schema boolean/kind/delay/code-state properties, retain decoded XML-RPC sentinel description
and document status distinction,
   bump 4.0.3→4.0.4 in source and exact current pin/example consumers, extend 18a live assertions,
   document conservative eligibility and runtime variant change. Update all strict functional
   readers and the installed reference, including capability_status undetermined as inconclusive
   rather than whole-command retryable. Explain the installed-collector upgrade order: rerun bzr
   skills install for the existing agent and scope before using the updated binary with collectors.
  In collect.py add ERROR_BOOLEAN_KEYS for transient and
   retryable, integer retry_after_secs >=0, and enum-checked kind/api_code_status; preserve old
   records and reject undocumented keys/types. Run collector recovery tests and Python gates; close
  the documented formatting/optional-type
   baseline findings only in changed logical sections; retain disclosed pre-existing full-file
   formatter differences.
  Regenerate embedded payload.
7. Run make check-commit, make lint, make skills-test and coordinated make functional-test-all.
   Retain failures and fix only evidence-backed causes. Run focused mutation proof and restore.
   Review diff complexity and name clarity; commit logical changes with green checks.
8. Independently review exact HEAD and static security controls, resolve defensible findings,
   simplify, rerun relevant gates on edits, publish only with exact-head review coverage and green
   CI. Hand off at MERGE-READY without merge or cleanup.

Rollback: revert the branch commits; there is no data migration or config format change.
Tests use numeric loopback/wiremock, placeholder keys, temporary configs with cleanup and current
thread Tokio; use sibling *_tests.rs, no inline modules. Never run bare cargo test.

# Shared credential declarations and safe HTTP diagnostics

Issue #1413; scope q1413-30d3d65f; approved design D153 (2026-12-20).

## Problem and scope

Sensitive request field constants, marker spellings and test inventories currently
change independently. REST and XML-RPC diagnostics accept ordinary strings after
sanitization. This change consolidates the existing policy and makes that boundary
visible in internal types. #1413 and parent #1412 supply the completion criteria;
D148 approves exclusions and D153 approves this internal design.

C1: Declare Bugzilla_api_key, Bugzilla_token and password once in bugzilla_auth.
Generate their request constants and existing =, %3D, %3d marker spellings from
that declaration. Keep CreateUserParams serialization canonical for password: the
declaration binds the existing field identifier at compile time and stringifies
that identifier, without duplicating the REST create wire layout (D155). Direct REST/XML-RPC field construction consumes those constants.
Focused tests enumerate the declarations rather than maintaining another field list.
C2: http owns crate-private safe URL and safe diagnostic text types, with private
storage and safe Display/Debug. Diagnostic constructors remove URL userinfo/query/
fragment, redact existing credential spellings and the active credential, and apply
existing preview boundary, byte cap, ellipsis and single-line policies. REST and
XML-RPC diagnostic sites consume these typed results. Public errors keep String
fields and their existing raw bounded data; typed redaction stays at Display for
HttpStatus and other server-text variants, before dispatch captures their messages.
C3: Existing intentional command output, diagnostic wording/counts, preview limits,
exit codes, structured metadata and ADR0180 dispatch redaction lifetime remain.

Excluded: Login corrections (#1332); lint/local/CI enforcement (#1414); independent
process proof (#1415). narrowed from issue: none. No config, schema, CLI, public
interface, dependency, toolchain or dispatch lifetime changes.

## Architecture and data flow

A small declaration macro emits AUTH_QUERY_PARAM, TOKEN_QUERY_PARAM,
PASSWORD_PARAM, CREDENTIAL_MARKERS and a test-only declared-field inventory.
The password entry names CreateUserParams.password and emits an anonymous
compile-time field-reference binding plus stringify!(password). REST create keeps
its existing Serialize implementation. Independent wire tests reject a serde
rename even though the compiler binding alone cannot inspect serde attributes.
Suffix spellings remain fixed policy in that macro; no runtime string construction
is added to the redaction scan. Existing preview lookahead derives from markers.
AUTH_HEADER_NAME and the Red Hat bearer-header policy retain their current role.

SafeDiagnosticUrl owns the already-safe origin/path or a static diagnostic label.
Only its URL constructor and static label constructor can initialize it. The REST
parse_body_to_value boundary takes &SafeDiagnosticUrl; labels replacing private
paths stay labels. SafeDiagnosticText owns already-redacted diagnostic text;
constructors handle ordinary text, bounded trace excerpts, bounded error previews
and single-line error previews. Display and Debug both emit safe text. No generic
From<String>, Deref or raw-text constructor bypasses these constructors.

Migrate direct URL/text tracing fields through safe as_str() accessors to retain
the original quoted, escaped string representation. Convert to String only for
already-rendered error messages or existing string APIs. Keep raw bounded
HttpStatus.body storage separate: bounded_response_preview returns the existing
unredacted bounded data and ellipsis; typed diagnostic_text redacts at Display. Error-chain collection stays in error.rs because TLS
classification uses its unredacted evidence; format_http_error still classifies TLS
before returning the same hinted diagnostic. Auth-probe formatting retains its
origin/path replacement and alternate Display mode before text redaction. Retry
reasons keep their existing fixed status text or already-rendered error message;
no second redaction pass changes literal prefixes. No raw response body,
request body or credential is newly retained or logged.

The current bare-key minimum (8 bytes), delimiter termination, credential-safe
preview cut and UTF-8 handling stay in bugzilla_auth/http. The XML-RPC
extension-name preview reuses the credential-safe prefix with its existing
128-byte cap, no ellipsis, and later XmlRpc Display redaction. Preserve the current
512-byte error and 2048-byte trace caps; labels count the original input characters
up to 512. Preserve output for ordinary text, including whitespace rules at each
call site. Intentional API payloads bypass diagnostic wrappers as before.

## Global Constraints

Rust/Cargo 1.89.0 MSRV and pinned toolchain. Current-thread Tokio runtime; no spawn.
No new dependencies. Release targets: x86_64/aarch64/powerpc64le/s390x Linux,
aarch64 macOS, x86_64/aarch64 Windows. Public interfaces, config, schemas, output,
exit codes and ADR0180 lifetime remain unchanged. Synthetic fixture values only;
no native keychain or actual operator credentials. Gate commands run bare.

## Failure model

- Actors and deployments: local CLI operators and CI tests using REST/XML-RPC
  servers; verification uses controlled mocks and synthetic local container data.
- Invariants/assets: C1 shared field policy; C2 typed safe diagnostics; C3 output,
  bounds, classification and dispatch lifetime; ordinary API results stay intact.
- Accepted failure classes: existing marker grammar is unchanged; adding recognition
  of unrelated spellings/formats is outside this maintenance slice. Existing safe
  URL behavior retains origin/path. No new universal credential-discovery promise.
- Covered elsewhere: login corrections #1332; enforcement against future raw sites
  #1414; independent CLI process/error/retry/verbose format matrix #1415; existing
  bounded-body and TLS/retry policy tests own unchanged transport semantics.

## Threat model

- Boundaries: existing response text and transport errors become operator diagnostics;
  request field names become REST query/XML-RPC keys. No boundary added or widened.
- Actors: local operators configure synthetic fixture credentials; remote servers may
  echo request data. Trust the existing dispatch guard for active credential lifetime.
- Controls: declaration-derived names/markers; existing active-key redaction and safe
  preview cuts; origin/path-only URL formatting; private typed formatter constructors;
  both Display and Debug safe; public error conversion occurs before guard release.
- Out of scope: credential discovery, exploitation/probes and new redaction grammars;
  actual credentials/keychains; #1414 enforcement and #1415 independent process proof.

## Success and validation

C1: table-driven synthetic tests exercise each declared field and suffix, request
construction and ordinary text. The D155 disposable-copy experiment must reject
an invalid bound field at compile time and reject a serialized rename through
the actual synthetic REST request test, restoring and rerunning each change. Remove the duplicated explicit field inventory.
C2: tests cover typed Display/Debug parity, safe origin/path, private label behavior,
trace and single-line preview semantics, UTF-8 and cuts at existing marker/key
boundaries. A deliberate temporary mutation to the actual formatter must fail.
C3: existing transport/error/dispatch/preview suites remain green. Extend the
existing functional phase with real-container REST/XML-RPC server errors and
credentialless requests showing diagnostic safety and useful ordinary messages.
This is bounded phase coverage, not #1415's independent proof matrix.
Run make check-commit, make lint, applicable skills-test and coordinated functional
runs. Observe a fresh detached-base baseline before implementation. Obtain root VM
allocation before live container work. If unavailable, record the missing tier.

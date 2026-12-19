# Machine-readable error recovery (#1370)

## Authority and success

Frozen charter:
[q1370-d99a2cf6](https://github.com/randomparity/bzr/issues/1370#issuecomment-7860071724).
Operator Decisions 105–111 approve additive variants, constructors, typed classifications, the
compatibility sentinel and direct-reader migration in this scope. Decision 117 adds only the
phase 17 EDITOR exact error-reader migration. Decision 119 keeps every URL-import search and
saved-query run non-retryable, including simple queries, and requires exact schema-required keys
and direct/Hybrid
HTTP-status accessor coverage. [ADR
0222](../../adr/0222-json-error-recovery-metadata.md) records the contract.
JSON and NDJSON error objects expose distinct boolean `transient` and `retryable`.
Only a transient failure of a known safe whole command can be retryable; uncertainty is false.
HTTP errors expose timeout/connect/request kind, with timeout taking precedence.
`Retry-After` numeric seconds appear only on HTTP 429/503; unsupported or absent values are omitted.
XML-RPC numeric codes, including real -1, survive. Decoded missing/malformed faultCode retains
serialized api_code=-1 plus api_code_status; real numeric -1 has no status. Protocol parse
failures remain unchanged (Decision 107).
Existing automatic retry and fallback behavior, exit codes, redaction, and table messages remain.
Decision 111 approves the dedicated XmlRpcFallback variant for Hybrid diagnostic preservation.
Startup usage/output errors carry both booleans false. Schema version becomes 4.0.4.

## Global Constraints

Rust 1.89.0 MSRV; current-thread Tokio runtime; no new dependencies or automatic retry changes.
Preserve existing BzrError constructors through additive variants; migrate in-repo policy matches.
Keep secrets behind existing bounded-body and dispatch redaction controls; add no raw response
fields.
Do not implement #1371 field attribution or #1372 per-item batch metadata.

## Architecture and data flow

Extend error.rs as the error-policy owner. Add HttpResponse holding a boxed BzrError, status,
optional retry_after_secs and optional typed HttpErrorKind for a refused-body failure. Its display
delegates to the source and its category/exit code,
transport-fallback and permissive-view semantics delegate to the source, not the HTTP status.
A 500 Api remains an API error for hybrid fallback. A refusal mapped to ResponseTooLarge remains
non-transient and does not trigger fallback. Store only parsed numeric guidance, not headers.
Expose underlying(), underlying_mut(), api_code(), and http_status() accessors so policy callers
can see the classified cause without losing metadata. Constructors of existing variants stay valid;
existing external direct matches may now see HttpResponse, a documented runtime change.

Capture response status/header before consuming the body, then attach context to the classified
error in normal REST status checks, strict REST adjacency outer failures (including fatal 429
client-status parsing), and XML-RPC HTTP failures.
The shared refused-body helper captures typed timeout/connect/request kind before flattening
its diagnostic into the existing HttpStatus disposition; response context preserves this kind.
Ordinary HTTP refusals publish kind=request, including when classified as Api.
A body-read transport failure retains its error kind and can carry HTTP guidance; an oversized
response remains non-transient. Auth fallback only replaces errors for the same reasons as before.
Metadata is added after decisions in the retry loop; the loop and transport retry predicate stay
unchanged. Numeric XML-RPC faults continue as Api. Missing/malformed faultCode uses an additive
XmlRpcFault variant with message and typed FaultCodeStatus missing/malformed, emitting
api_code=-1 and api_code_status. Its display preserves the existing API-error message with code -1.
Non-struct faults and invalid scalar syntax such as <int>bad</int> remain protocol XmlRpc errors
with no code/status. A decoded <string>bad</string> is a malformed fault code.

structured_detail supplies transient and conservative retryable=false for BzrError conversions.
DispatchError snapshots detail while the redaction context is alive. Dispatch explicitly supplies
whole-command replay proof from error/recovery.rs; only there can retryable become true.
main::format_error inserts default false booleans for startup errors lacking detail.

Retain metadata at terminal REST refusals which bypass check_response_status: initial/retained
401 and selected relayed 401/403 errors in client/transport.rs attach the chosen leg's own status
and
kind without changing alternate-auth predicates or request counts. Credential proof in
client/auth/valid_login.rs attaches a terminal refusal's status/header evidence around its existing
Auth error, preserving exit 9. A proof 503 is transient even though the category remains auth.

Hybrid server_extensions retains its existing combined REST/XML-RPC message, API category,
exit 4, transport-failure identity and non-permissive behavior through the dedicated
XmlRpcFallback { message, source } variant. The source is the final XML-RPC error, owned once;
its typed recovery details, code, status and transience are delegated. The first leg contributes
the existing diagnostic only. underlying() does not erase this policy identity. Dispatch snapshots
redacted display and safe typed detail, drops the source, and exposes no raw source afterward.

## Whole-operation safety

Use a conservative allowlist, not HTTP method or idempotence. Conservative false cases are
explicitly tested. Eligible commands require explicit
inline --server-url that parses as HTTP(S), with neither query nor fragment, and no
--server-tls-pin-now. A base subpath such as /bugzilla is allowed. Textual suffixes would land in
a query/fragment rather than the intended read route, so those bases are unproved and false.
Named profiles remain conservative because they may run credential helpers and persist
discovery state. Inline profiles cannot invoke credential commands or persist discovery.
The proven allowlist comprises bug view without --web, list, search without --save-as or
--from-url, my,
history, links and adjacency; comment list/search-tags; attachment list/view; product and
component list/view; user search; group view/list-users; field aliases/list; classification
list/view; server info/capabilities; and whoami. Source handlers call read resource methods and
output writers. accepted_bug_fields does not persist its result. URL-import searches and saved-query
runs can carry opaque raw parameters whose server semantics are unknown. All bug search --from-url
and query run invocations remain false, including simple queries without raw parameters (Decision
119). This conservative false negative avoids inferring safety from GET or current query contents.
All unlisted commands and new
actions default false, including dry-run mutations, downloads to stdout or files, auth operations,
query saves, browser launches and local changes. Progress/stdout are normal result streams, not a
promise of transactional output; callers must discard prior output before replay.

## Recovery semantics

Transient: reqwest timeout/connect, or HTTP 429/500–599 on HttpStatus/HttpResponse. A raw Api,
XML-RPC fault, TLS/config/input/auth/IO/not-found/deserialization/oversize/capability refusal is
not transient without qualifying transport evidence. ResponseTooLarge and TLS failures remain
false even when enclosed in HTTP context. A reqwest TLS exception uses underlying failure-cause
evidence only, excluding its URL-bearing top-level display; a plain HTTP path such as /cert must
not change ordinary connection-failure classification. Existing TLS hints and trust policy stay
unchanged. Request-kind errors are non-transient unless qualifying
HTTP status was actually received. Refused-body timeout/connect is transient even when its HTTP
status is not; truncated/body
request failure is non-transient on 4xx but transient on qualifying status. Guidance reports parsed
original seconds without backoff cap;
429/503 dates, invalid UTF-8 header values, overflow, malformed values and missing headers omit it.
Only transient AND eligible whole-command dispatch emits retryable=true. No automatic action is
triggered by these fields.

## Failure model

- Actors and deployments: CLI operators and scripts, local terminals/CI; REST, XML-RPC and hybrid
  on supported Bugzilla containers; public reads and configured authenticated mutations.
- Invariants/assets: safe replay must not duplicate mutations or local side effects; error identity,
  fallback behavior, published JSON contract, credentials and bounded-body behavior are preserved.
- Accepted failure classes: conservative false negatives for named profiles, all URL-import searches
  and all saved-query runs, even simple queries, plus other unproved read workflows; stdout may
  contain partial progress or NDJSON rows before failure, so consumers must discard before replay.
- Covered elsewhere: automatic retry policy belongs to transport maintainers; field attribution
  #1371; per-item batch structured metadata #1372; no new network security discovery or probing.

## Threat model

- Boundaries: existing untrusted HTTP status/headers/body and XML-RPC faults gain typed metadata;
  no new entry point or permission is added. CLI flags select proof of replay safety.
- Actors/trust: operator selects endpoint; Bugzilla/intermediaries may return malformed metadata or
  echo secrets. Credentials and configuration remain trusted local inputs.
- Controls: parse only u64 seconds using existing parser; accept only 429/503 guidance; use existing
  body bounds/previews and dispatch credential redaction; never retain headers, raw fault values,
  URLs or body strings in additional fields. API code is signed integer; code_status and kind
  serialize fixed enum values. The embedded collector
keeps closed field/type validation, adds documented optional recovery fields, and accepts records
without them; bool is distinct from integer. API 101 still classifies as not_found.
- Out of scope: live attack testing, actual credentials, server vulnerabilities, transport retry
  policy and TLS-policy changes. Security verification is defensive static conformance plus local
  synthetic fixtures with placeholder credentials.

## Verification and delivery

Migrate whoami by matching original Api 32614 or HttpStatus 404 patterns on underlying(),
not by broad HTTP status: Api 102 over 404 must not trigger its fallback. If no email is
available and whoami substitutes its Api 32614 guidance, mutate only the underlying cause and
retain the owned HTTP response context, including a refused-body timeout. With email, the actual
lookup's final result is independent of that original refusal. Existing code 900,
32610 and 100500 policies likewise see through HTTP context without broadening their predicates.

Installed collectors are separate programs: upgrading the binary alone leaves an older strict
reader in place, which rejects the new error fields. Documentation must tell existing users to
rerun bzr skills install for their existing agent and scope when upgrading, before using the
collector with the new binary. The new collector still accepts older records.

Direct tests cover error-category delegation, API/status accessors, redaction, XML-RPC numeric/-1/
missing/malformed faults, HTTP status/header boundaries, kind precedence, and safety negatives.
Dispatch tests prove equivalent transient read/write failures diverge only in retryable, both JSON
formats retain schema validation, and startup failures default false. Preserve optional schema
detail fields and update functional
readers which previously demanded exactly the three universal keys. Test collector old/current
records, API 101 and malformed field types with Python 3.13 via uv, plus applicable ruff/ty gates.
Preserve fallback tests, including terminal auth refusals and the Hybrid combined diagnostic.
Test query/fragment base negatives and a normal subpath positive in whole-operation safety.
Extend a functional phase for real REST/XML-RPC API faults and credentialless paths; synthetic
wiremock integration proves transient reads/writes and header omission cases without requiring a
live server to fail. Run make check-commit, make lint, make skills-test, functional-test-all before
PR.
Review the design set, audit scope, implement with focused red/green, independently review the full
branch, scan the specified controls, simplify, publish a green verified PR, and hand off without
merge.

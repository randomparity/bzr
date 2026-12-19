# 0222 — Distinguish temporary failures from safe whole-command replay

## Status

Accepted. Operator Decisions 105–111 and 119; issue #1370, 2026-12-18.

## Context

A transient HTTP failure does not establish that replaying a whole command is safe. Reads may
follow writes; commands may also save files, launch browsers or execute credential helpers.
Response classification currently discards HTTP headers and can replace status with Api.

## Decision

Publish transient and retryable separately, with retryable requiring temporary failure plus
explicit dispatch-level proof of a safe whole command. Unknown safety is false. HTTP kind is
timeout/connect/request; transient status is 429/500–599. Only numeric 429/503 Retry-After values
produce retry_after_secs. Startup failures have both booleans false. Numeric XML-RPC fault codes
remain signed integers. Decoded missing/malformed codes retain serialized api_code=-1 and add
api_code_status; real numeric -1 has no status (Decision 107). Protocol parse errors are unchanged.
Preserve existing BzrError constructors through additive contextual variants and accessors, and
migrate internal fallback/auth matches to see through context. Public HttpErrorKind and
FaultCodeStatus enums retain typed read-failure/code-state evidence. Preserve the refusal-body
HttpStatus disposition and keep these types out of automatic retry decisions. No automatic retry
rule changes. XmlRpcFallback preserves the Hybrid combined diagnostic, API/exit 4/transport
identity and non-permissive behavior; only recovery detail follows the owned final leg. Dispatch
returns a redacted snapshot and drops the source. Replay proof requires a parsed HTTP(S) base
without query or fragment, while preserving normal subpaths. All bug search --from-url and query
run commands stay non-retryable, including simple queries: these forms can carry opaque parameters
with unknown server semantics. Other proven reads remain eligible (Decision 119).
Advance schema 4.0.3→4.0.4 under ADR 0007.

## Consequences

Existing constructor expressions remain valid. Downstream direct variant matches may now observe
HttpResponse instead of Api/HttpStatus; use underlying(), api_code() or http_status() for policy.
The embedded dependency collector accepts the documented optional typed fields without
loosening its closed vocabulary; older records remain valid. Upgrading only bzr leaves an old
installed collector rejecting new fields: rerun bzr skills install for the existing agent/scope
before using the collector with the new binary. Conservative false negatives remain for
named profiles, URL-import searches and saved-query runs, even simple queries, and other workflows
without replay proof. Retryable is guidance,
not an instruction to retry automatically; consumers discard partial output before replaying.

## Considered & rejected

- Infer safety from status or GET alone. verified: src/http.rs at 3f5bb784 documents that connect
  errors after redirect/auth hops do not prove whole-operation non-execution; judgment:
  insufficient.
- Add fields to existing variants. verified: Api/HttpStatus have public named fields at 3f5bb784;
  Rust construction requires those fields; judgment: avoid this source-compatibility break.
- Add metadata via global mutable state. judgment: error ownership is clearer and prevents context
  escaping into a later dispatch.
- Keep prose-only guidance. judgment: fails the requested machine-readable recovery contract.

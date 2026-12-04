# Credential redaction in response diagnostics

## Problem

REST and XML-RPC trace diagnostics cut response bodies before applying the
existing credential redactor. XML-RPC errors also format server-controlled
details through a separate display path. Issue #1076 covers both display
boundaries.

## Scope

Use the existing credential-aware HTTP preview boundary for the three REST
trace and debug fields and the XML-RPC HTTP error debug field. Share the
boundary calculation with the existing displayed body preview. Keep the
truncation indicator on displayed body previews and preserve the byte limits,
event levels, and field names for tracing. Keep the body reader and response
classification at their current entry points. The credential boundary scans
only the excerpt and the lookahead needed to finish a marked or active bare
credential at the cut.

Apply the display redactor to the existing XML-RPC error variant. Preserve
its text prefix, variant payload, exit code, and API error classification.
Config display (#1075), dispatch lifetime (#1077), and preview allocation
(#1094) have separate owners. Bounded XML-RPC extension names belong to
#1179. ADR 0016 governs active credential context.
The existing architecture and redaction policy govern this repair.

## Failure model

- Actors and deployments — CLI operators, library callers within the documented
  redaction context, and Bugzilla or proxy servers returning response text.
- Invariants and assets — configured bare credentials and marked credentials
  covered by the existing redactor, UTF-8-safe excerpts, bounded reads, and
  stable error classification.
- Accepted failure classes — a cut may omit an intersected credential field
  and subsequent text. Bounded previews are excerpts.
- Covered elsewhere — credential lifetime and raw error payload policy remain
  governed by ADR 0016. Preview allocation belongs to #1094.

## Threat model

- Boundary inventory — response text enters trace events and XML-RPC error
  display. Both destinations already exist.
- Actor model — the server and its intermediaries control response text.
- Controls — before emitting a trace field, choose the existing UTF-8-safe
  credential boundary and apply the shared redactor. Apply that redactor
  to XML-RPC Display before emitting the server-controlled detail.
- Out of scope — new credential encodings, raw Debug, and new client or
  dispatch credential-context policies.

## Validation

Check exact trace fields and display strings with synthetic markers and
placeholders. Verify cutoff handling for UTF-8 and empty marked values.
Keep existing UTF-8 and bounded-read tests. Exercise verbose REST
diagnostics and XML-RPC error classification against disposable Bugzilla.

## Global constraints

Rust 1.89.0 and the current repository targets, dependencies, tracing fields,
response-read limits, and error codes are preserved.

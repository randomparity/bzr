# Bug update receipts (#1538)

## Problem and scope

[ADR 0285](../../adr/0285-bug-update-receipts.md) records the approved array shape.
Bugzilla 5.0.6's WebService/Bug.pm commits before sending notifications and
building the response. A lost reply can hide a real change. Keep acceptance,
receipt availability and tag recovery separate. #1539 owns incremental files and
saved identity. Leave collision reporting, reconciliation, undo and history alone.

## Global Constraints

Rust 1.89.0, current-thread Tokio, stock Bugzilla 5.0+, existing dependencies and
Linux, macOS and Windows targets. Keep JSON versioning per ADR 0007, error channels
per ADR 0014 and server error precedence per ADR 0015. Use Writers for CLI output.

## Design and success

1. The REST client shares the existing PUT and authentication path. Retain the
   public unit-returning update API for attachment privacy and library users.
   CLI bug writes request evidence instead. Inspect the bounded response once.
   Keep existing lossy envelope handling and body ceiling. Require valid UTF-8
   only for a verbatim receipt. Do not retry for a
   receipt, follow a write with a recovery read, or change transport retry policy.
2. A completed synchronous success with empty body or valid non-error JSON
   confirms the update. Missing or malformed receipt data leaves it confirmed.
   Accept a receipt only for one unambiguous matching bug, with a server timestamp
   in a supported REST datetime form and a changes object. Preserve field names,
   added and removed strings including controls, commas, whitespace and empty
   values, and timestamp spelling. An empty map is valid. A malformed field pair,
   wrong ID or incomplete row yields null for the whole receipt. Detect repeated
   JSON members in that same parse before a map can discard conflicting data.
3. Keep rejection errors and diagnostics, including HTTP 200 errors. A mixed
   error with genuine matching update data retains ADR 0015 warning behavior.
   Do not let unrelated data mask a refusal. Classify explicit API rejection and
   definite client-side refusals as failed. Treat inconclusive transport failures,
   HTTP 408, 429 or 5xx even with an API body,
   Bugzilla internal error 100500, non-final statuses, and unreadable envelopes that prevent
   establishing acceptance as unknown. On a non-final status such as 202
   or a redirect that already passed mutation checks, report unknown and null
   without changing the old exit or tag path. A followed redirect can end
   in a GET even at the original URL. The response exposes the final URL
   only, so observe the existing redirect policy during this one request.
   A final response cannot confirm or refuse the original write after a hop.
   Lossy but readable success
   envelopes get a null receipt. Preserve existing error type, status,
   redaction, recovery evidence and exit code. Neither class permits replay.
4. After existing validation, dry run, duplicate checks, confirmation and collision
   preflight, share one write/tag operation across single, positional batch and
   JSON array execution. JSON objects and convenience verbs already enter these
   paths. Consolidate the batch loop while preserving array progress and per-item
   payloads. Keep input order, earlier successes, partial exit 11, tag recovery
   warning and existing table output. A tag failure leaves the primary outcome
   intact. If unknown, advise checking history before tagging a comment.
5. JSON `data.updates` and bare NDJSON `updates` carry one entry per attempted
   write. Single write errors use `error.updates` instead. Batch and partial stderr
   summaries retain counts. No dry-run or preflight-only output claims a write.
   Preserve existing result fields. Publish additive schemas and a patch version,
   update CLI and bundled guidance, test the real binary on the sandbox server.

## Failure model

- Actors and deployments
  - Local operators and automation using supported Bugzilla REST updates, including
    REST writes under Hybrid and XML-RPC configurations.
- Invariants and assets at stake
  - No duplicate mutation for missing evidence. No fabricated receipt, hidden
    rejection or misattributed change. Preserve old fields, exits and safeguards.
- Accepted failure classes
  - Interrupted end-of-run reporting can lose in-memory output, as in #1502.
  - A server that lies coherently about its own changes cannot be detected by
    the response alone. Server evidence is descriptive, not proof of current state.
- Covered elsewhere
  - #1539 owns saved evidence. #1501 owns collision details. #1524 owns live
    reconciliation. Existing upload tests protect the separate privacy operation.

## Threat model

- Added boundary: server field data enters result payloads. Require matching
  identity and complete pairs. Emit only changes and timestamp from the row.
- Widened boundary: untrusted Bugzilla responses to local JSON readers. Reuse
  response limits and JSON control and bidi escaping. Keep receipt text off
  table and error diagnostics. Do not execute returned strings.
- Actors: the configured server and its contributors control text. Operators
  control destinations and should protect confidential output. Preserve existing
  auth, diagnostic redaction and terminal escaping on errors.
- Outside scope: validating a server's account against live state (#1524) or
  securing user-named files (#1539). No new endpoint, credential or storage.

# Validate collision evidence at the client boundary

## Problem

A malformed reply can look like a quiet thread or name the wrong editor.
Issue #1587 isolates the readers needed by #1501. See
[ADR 0291](../../adr/0291-collision-readers.md).

## Global Constraints

Rust 1.89.0, current-thread Tokio, existing dependencies, Bugzilla 5.0 and later.
Keep Linux, macOS and Windows support. Keep public interfaces and command call sites unchanged.

## Scope and success

- Stage crate-private history and comment reads under `cfg(test)`. Return existing
  row types or an error per source. Validate the complete collection before returning
  rows, including rows at or before the caller's cutoff. Pass canonical `new_since`
  through existing authenticated transports. #1501 owns cutoff selection, filtering,
  expansion, presentation, exit codes, docs and activation.
- Read history over REST in REST and Hybrid modes. XML-only history is unavailable.
  Require one matching positive bug ID, named events, nonblank authors and
  nonempty changes with named fields. Keep optional old and new values intact.
- Use XML-RPC first in Hybrid for comments. Preserve transport fallback and decoded
  faults. Reject malformed XML evidence without retrying via REST. Accept the
  requested bug key, or REST flat comments with absent or empty bugs map. A keyed
  response may include Bugzilla's auxiliary comments map. Reject conflicting parent
  IDs, supplied nulls and nonpositive or repeated comment IDs. Allow omitted parents.
  Require a nonblank creator and creation time. Discard comment text before returning evidence.
- Require named objects and explicit arrays, including empty history and comments.
  Reject duplicate member names before conversion can discard them. Use the complete
  XML parser, allowing bare empty arrays for comments. Keep other complete reads strict.
  Ordinary XML-RPC reads change only for a missing comments member on a present bug,
  which returns a deserialization error. Preserve ordinary wrong-type fallback.
- Require UTC activity timestamps with seconds. Canonicalize naive UTC and compact
  XML dates with times to extended UTC with Z. Apply the existing calendar and
  month-end leap-second checks. Reject date-only, offset and invalid times.
- Exercise these contracts with direct client tests and ordinary XML-RPC empty
  threads with and without credentials in the functional suite.

## Failure model

- **Actors and deployments** — Local users and automation, authenticated or anonymous,
  reading Bugzilla over REST, XML-RPC or Hybrid.
- **Invariants and assets** — Correct attribution, visibility, private bodies,
  typed server failures and the distinction between missing and empty.
- **Accepted failure classes** — The server can withhold rows or send plausible
  false values. Readers cannot independently establish server completeness.
- **Covered elsewhere** — Transport bounds and authentication (shared clients),
  warning-with-data handling (ADR 0015), collision refusal and output (#1501).

## Threat model

- **Boundary inventory** — Dedicated decoders receive untrusted response bytes.
  No new network endpoint, credential source or permission. Ordinary XML handling narrows.
- **Actors** — A server or proxy controls structure and authors control comment text.
  Trust the configured endpoint for visibility and explicit server error messages.
- **Controls** — Retain response and nesting bounds, enforce the identity and shape
  checks above and use existing request authentication. Require a successful final HTTP status.
  Suppress tracing during
  evidence reads, including fallback. Replace decoder messages and raw HTTP previews
  with body-free diagnostics. Preserve HTTP status and decoded API codes and messages.
  Only named error objects can supply REST refusal messages, including alternate auth.
- **Outside scope** — A server deliberately copying content into an explicit error
  message violates that trust assumption. Terminal escaping remains with output code.

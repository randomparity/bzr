# ADR 0230: Lazy environment server selection

## Status

Accepted (2026-12-21), issue #1375.

## Context

Named-server selection has explicit flags, saved queries and URL inference.
`BZR_SERVER` must follow those sources and precede the configured default.
Existing manual output/config/timeout handling has observable precedence and warnings.
Local `bug view --web` needs only the selected base URL.

## Decision

Capture `BZR_SERVER` once as an optional OS string in the invocation context.
Resolve it lazily through a crate-private fallible selection method after explicit
named/inline and inferred choices. Empty means absent. Reject non-Unicode input
with input-validation exit 7 only when it would select the server; retain existing
unknown-name errors. Commands that select no server do not validate this fallback.
Keep the public context getter's explicit/inferred meaning and verify helper-backed
inference against that value, including a saved query with no server.

Expose the four environment variables in help text while preserving manual parsing.
Local inline web view builds URLs before reading profile or credential state.
For this local inline path only, reject non-absolute HTTP(S) bases, missing hosts,
queries or fragments with exit 7; preserve ports, subpaths and alias encoding.
Build local inline links from the parsed URL serialization; default ports may be
omitted and host/ASCII whitespace spelling normalized. Named profiles and network
clients retain their existing URL behavior (D193).
For search execution, destination validation follows selection rather than URL
parsing. This qualifies ADR 0027's non-inline default-only fallback for searches;
query imports retain its existing behavior and hostname-derived metadata.
Search warnings observe the final trusted resolved target before connection probes,
using the same target as connection rather than reading configuration again.

## Consequences

Named selection consumers use the fallible resolver; inline connections bypass it.
Environment fallback cannot be confused with an explicit flag or inferred provenance.
No public Rust signature, persisted configuration model or dependency changes.

## Considered & rejected

- **Clap environment parsing.** judgment: coupling environment input to explicit
  flags complicates the required precedence and warning policy.
- **Eager rejection during dispatch.** judgment: rejects serverless commands and
  higher-priority choices that do not consume the malformed value.
- **Resolve in each command.** judgment: duplicates policy across the connector,
  auth and local web paths.

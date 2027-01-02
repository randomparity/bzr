# Verify attachment ownership before downloading a bug

## Outcome

For #1533, people and automation should be able to trust that a successful
`attachment download --bug` refers to the bug they requested. A missing entry
can look like an empty bug today. A wrong record can put files in another
directory. [ADR 0313](../../adr/0313-attachment-download-ownership.md) extends
the identity checks of ADR 0256 while preserving its list behavior.

## Global Constraints

Keep Rust 1.89.0, current-thread Tokio, existing dependencies, Writers and
the current Linux, macOS and Windows targets. Preserve positional downloads,
public `get_attachments`, list semantics and the batch output schema.

## Design and success criteria

1. Per requested bug, replace the unchecked metadata call with the existing
   `BugzillaClient::list_attachments`. It selects the requested REST or XML-RPC
   entry, rejects a missing entry or a conflicting record, and preserves
   supported flat REST arrays (including beside an empty `bugs` map).
   The scope is the selected list. Other keyed bugs are independent.
2. Download needs an explicit owner to choose a directory. Use the existing
   missing-owner error to validate the entire selected list before applying
   `--ignore-obsolete` or requesting bytes. An acknowledged empty list is valid.
3. On identity failure, emit the existing per-bug error with the requested ID,
   no files and one failed target. The batch continues and exits 11. Later
   errors while writing valid records keep the current partial success rules.

## Failure model

- Actors and deployments — CLI and CI callers with or without credentials on
  REST, XML-RPC and hybrid servers, including nonstandard replies from proxies.
- Invariants and assets — files and batch attribution for the requested bug.
  Even a late or obsolete bad record must prevent writes for that target.
- Accepted failure classes — the batch root can exist after failure because
  directory preflight is independent of per-target metadata.
- Covered elsewhere — attachment maintainers own positional and single-file
  behavior. Existing download stream checks govern subsequent by-ID payloads.

## Threat model

- Boundaries — server metadata determines local writes under a caller-selected
  directory. No added or widened boundary.
- Actors — do not trust the server or proxy to select the right bug. Trust
  the caller's request and output location.
- Controls — check the selected list before fetching bytes. Identity errors
  identify numeric IDs. Keep existing basename and payload validation.
- Out of scope — a server consistently mislabelling files or changing data
  between calls cannot be detected from a single metadata list.

## Verification

Wiremock tests at the command boundary cover malformed replies that stock
Bugzilla does not produce, on both transports. Check exit status, batch rows,
byte requests and the filesystem. Exercise a mixed batch anonymously on real
Bugzilla and retain the existing authenticated and successful download cases.

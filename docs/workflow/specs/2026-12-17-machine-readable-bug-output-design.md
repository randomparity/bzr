# Machine-readable bug read output

## Problem
Issue #1329 reports mixed stdout from saved URL searches and web views. The frozen charter is
[WORK:SCOPE](https://github.com/randomparity/bzr/issues/1329#issuecomment-7817258177).
Operator Decisions 16–18 and 60 govern the behavior; [ADR 0185](../../adr/0185-machine-readable-bug-read-output.md)
records it. Exclusions: Empty. narrowed from issue: none.

## Scope and design
Keep persistence and its confirmation policy in `runtime/search/execution.rs`. Only the
successful confirmation is conditional on Table; search results, save failures, update/insert,
and progress completion ordering retain their existing owners and sequencing.
Pass the selected format into the existing web handler. Resolve original IDs and encoded URLs
into ordered records. The bug output module owns serialization through existing JSON-family
helpers. Machine formats return records before browser selection; quiet returns before writing
or opening. Table retains URL lines and injected opener behavior. This clean extension needs no
ownership move or compatibility layer; remove the old machine-mode raw URL route.
Add `schemas/bug-web-url.json` and its registry entry. This is a closed object with required
string `id` and `url`. It describes a single NDJSON record or JSON array element, following
existing resource schemas; `envelope` continues to describe the outer document.

## Success
1. URL searches with --save-as produce one JSON document or homogeneous NDJSON records for list
   and count, including empty results. Creation/update persists, and failed saves propagate.
   Successful machine saves add no confirmation to stdout or stderr. Table remains unchanged.
2. Web view JSON uses the current schema version and an array of `{id,url}` records even for
   one ID; NDJSON emits one record per line. Preserve input order, duplicates and original
   string aliases, encoding reserved characters using existing `bug_web_url` behavior.
   Machine modes do not invoke the browser for interactive or noninteractive use. Quiet stays
   silent and skips the browser; table open-success, noninteractive and open-failure paths stay.
3. Tests parse actual output, reject schema-invalid records, exercise CLI dispatch and real
   functional paths (public credentialless server too). Document the contract in the CLI guide.

## Global Constraints
Rust 1.89.0 MSRV. No new dependencies, flags, persistence formats, or runtime threading.
Preserve declared release targets: x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc, aarch64-pc-windows-msvc.
Use Writers, sibling tests, existing percent encoding and JSON envelope version 4.0.2.

## Failure model
- Actors and deployments: local CLI operators at terminals; headless CI and redirected output;
  configured authenticated and public Bugzilla servers, supported REST/XML-RPC/hybrid modes.
- Invariants and assets: parsable success stdout; saved-query integrity and reported failures;
  original ID-to-URL correspondence; no unexpected browser side effect in machine or quiet modes.
- Accepted failure classes: existing output-writer I/O discard policy is retained; this issue
  does not promise transactional rollback of already-emitted results when a later save fails.
- Covered elsewhere: config validation/locking by Config store; network/API failures by client;
  URL percent encoding by existing bug_web_url tests; terminal escaping by output helpers.

## Threat model
- Boundary inventory: no new untrusted entry point; existing user IDs/base URL enter serialized
  URL records, and existing imported search data enters Config persistence.
- Actor model: local operator controls IDs/config; server data is untrusted. This change adds
  no network requests or credentials to web view and no credential resolution requirement.
- Controls: retain percent encoding for ID query values, unvalidated local config resolution
  for web URLs, serde serialization and JSON-family escaping, and locked query persistence.
  Errors retain existing propagation; machine mode bypasses opener regardless of terminal.
- Out of scope: hostile local filesystem/config ownership is held by Config store policy;
  browser implementation/security is unchanged and only used by the existing table path.

## Validation
Plan tasks cover every success criterion with focused red/green evidence, negative schema
cases, dispatch parsing and functional phases. Keep full baseline and final verification
separate; VM use waits for campaign grant. Run full supported functional versions before PR.

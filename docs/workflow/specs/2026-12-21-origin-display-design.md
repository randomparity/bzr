# Shared origin and diagnostic display operations

## Problem and authority

Issue #1428 requests shared URL operations for redirects and diagnostic display while
preserving their different contracts. Its parent #1425 keeps hostname selection,
endpoint identity and redirect origin distinct. D194 approved the four child scopes;
D198 approved this design. Scope token q1428-64dfcf39 binds the frozen issue annotation.

## Scope and architecture

[ADR0233](../../adr/0233-origin-and-display-operations.md) assigns parsed tuple-origin
comparison and origin/path serialization to `src/server_url.rs`. These operations consume
`url::Url`; they neither parse a request destination nor return a request builder.
TLS keeps its redirect policy: compare against the initial request, reject opaque origins,
refuse cross-origin redirects, distinguish existing HTTP-to-HTTPS upgrade guidance, and
cap history at ten. Only the equality predicate and origin serialization move.

HTTP keeps `SafeDiagnosticUrl` and its existing `safe_url` producer, delegating string
mechanics to the shared module. Client `safe_base_url` already delegates to that producer;
it keeps the invalid-input label and parse timing. Capability labels use the same producer,
then remove trailing path slashes exactly as before. Named profile labels stay unchanged.
The old duplicated origin/path format in capability is removed. The TLS upgrade predicate
remains specialized: its port comparison intentionally differs from same-origin equality.

Scope includes sibling tests, `tests/fixtures/server_urls.json`, existing synthetic CLI
fixtures, functional phases 02c/08f and the consumer inventory. Request construction is
owned by #1426; profiles/web by #1427; embedded consumers/enforcement by #1429;
server precedence/web behavior by #1375; profile edits by #1339. Narrowed from issue: none.
No dependency, public API, configuration, policy or request destination change is intended.

## Success

1. TLS redirects still use tuple origin (scheme, parsed host and effective port), not
   hostname matching or lexical endpoint identity; existing upgrade/limit errors are retained.
2. HTTP/client/capability diagnostics preserve origin/path spelling, default-port and IPv6
   handling, their existing fallbacks and slash formatting. Userinfo, query and fragment
   are absent from these URL displays. The diagnostic result is never used as a request URL.
3. Shared fixtures exercise scheme, host, port and display; existing redirect and diagnostic
   checks and synthetic CLI fixtures run. The inventory explains retained specialized checks.

## Global Constraints

Rust/MSRV/toolchain 1.89.0; current-thread Tokio runtime; existing url 2.5.9 and
percent-encoding 2.3.2 dependencies; no dependency, policy or declared-target changes.
CLI output uses Writers; test modules remain sibling files; functions at most 100 lines,
complexity at most 8 and lines at most 100 characters unless existing policy justifies otherwise.

## Failure model

1. Actors and deployments: local CLI operators using named or inline Bugzilla servers;
   real servers and deterministic synthetic fixtures on supported CLI hosts.
2. Invariants and assets: credential routing, initial tuple-origin redirect boundary,
   diagnostic redaction and existing display/error compatibility.
3. Accepted failure classes: malformed base parsing keeps existing client/capability fallback;
   unusual non-HTTP diagnostic serialization retains the existing URL-library behavior.
   These are compatibility cases, not newly accepted redirect destinations.
4. Covered elsewhere: request compatibility #1426, endpoint/hostname policy #1427,
   embedded/enforcement #1429; TLS certificate validation remains in tls/verifier.rs.

## Threat model

1. Boundaries: existing configured URL and server redirect inputs enter parsed URL mechanics;
   diagnostic serialization reaches logs/errors. No added or widened boundary.
2. Actors: operator-supplied URLs and remote Bugzilla redirect responses; trust the existing
   parser, not arbitrary server routing suggestions. Verification uses synthetic credentials.
3. Controls: preserve tuple-origin and redirect-limit checks; construct URL diagnostics from
   origin/path only; retain typed HTTP display facade and client parse-failure labels.
   Redirect rejection prints origin only; capability prints origin/path with existing trim.
4. Out of scope: new TLS/auth policy, credential stores and probing external systems;
   certificate enforcement stays with existing TLS modules, request construction with #1426.

## Validation

The plan maps each changed executable contract to focused fixture tests. Run existing TLS
redirect tests, HTTP safe URL tests and client/capability tests. Deliberately violate origin
comparison and diagnostic filtering to observe failures, then restore. Run `make check-commit`,
`make lint`, and the mandatory push-hook suite. Embedded payload unchanged: skills-test is
not applicable. Build a committed release binary and run full default-version functional
suite with the assigned image, extending 02c/08f display assertions as needed. Record binary,
commit and image identity before/after, and verify checkout-scoped container cleanup.

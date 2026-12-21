# Shared request URL construction

## Problem and authority

Issue #1426, child of #1425, requires shared Rust URL operations for request construction
while preserving wire behavior. Frozen authority is the complete WORK:SCOPE at
https://github.com/randomparity/bzr/issues/1426#issuecomment-7928625526.
D195: "Approve the library design with one fallback". The approved separator-before-parse
variant was checked against 186 base/suffix comparisons without differences.

## Global Constraints

Rust MSRV 1.89.0; existing url =2.5.9 and percent-encoding =2.3.2 only.
No new dependency, public interface, persisted model, request-policy or behavior change.
Current-thread runtime; synthetic credentials only; no real keychain access.
Release targets remain x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc and aarch64-pc-windows-msvc.

## Architecture and ownership

The private server_url module owns endpoint extension and current identifier encoding.
Its rest(base, encoded_path) and xmlrpc(base) return String, preserving constructor
signatures, lazy reqwest parse errors, and request/error timing.
One endpoint helper trims only trailing literal '/' from the original base, adds '/',
parses with url::Url, and for HTTP(S) without query/fragment calls set_path with
parsed.path() plus the operation suffix. It does not trim the parsed path.
One fallback returns the original prepared base plus suffix for invalid prepared URLs,
non-HTTP(S), query or fragment. No second parser or candidate-comparison guard.
Raw identifiers stay raw: a%2Fb becomes a%252Fb. Existing broad percent escaping
and rejection of empty, '.' and '..' exact REST identifiers move unchanged.

REST client URL assembly, auth whoami/valid_login/user probes and version discovery,
and XML-RPC send_call delegate to this owner. Resource callers import encoding there.
Remove the old client-local encoder and per-consumer endpoint concatenation.
Keep base-string storage, auth placement, query building, retries and fallback policy.
D196: "Expand the checker to the shared module". Include src/server_url.rs in the
existing diagnostic scanner, preserving its current roots. Update its synthetic fixture,
add positive/negative coverage, move the unchanged classified validation expression and
document the new root. This preserves diagnostic coverage after the owner moves.
See ADR0231 and the production consumer inventory for bounded sibling ownership.

## Success

The named request builders share one endpoint implementation; received REST, XML-RPC,
auth and discovery requests preserve their paths, query pairs and synthetic credentials.
Shared fixture cases cover ports/IPv6, trailing slashes, subpaths, encoded subpaths,
raw/encoded-looking identifiers, dot segments, spaces, backslashes and unusual bases.
Invalid identifier errors and invalid URL error category/timing remain unchanged.
Inventory records production consumers and exceptions, including embedded consumers.

## Failure model

- Actors and deployments: local operators and CI run the CLI or in-crate/test-helper clients
  against configured Bugzilla REST/XML-RPC servers; local synthetic HTTP fixtures.
- Invariants/assets: request destinations, identifier meaning, credential placement,
  constructor/error timing, diagnostic conformance and endpoint-bound discovery/TLS metadata.
- Accepted failure classes: existing invalid/non-HTTP and query/fragment behavior
  remains unchanged under the approved fallback, rather than becoming newly supported.
- Covered elsewhere: profile/endpoint/import/web policy #1427; redirects/diagnostics
  #1428; embedded implementations/enforcement #1429; selection #1375; profile edits #1339.

## Threat model

- Boundary inventory: existing operator base and identifier inputs cross into outbound
  URL construction; no added or widened entry points.
- Actors: local operator controls bases/identifiers; configured remote server answers.
- Controls: preserve exact identifier escaping and validation, existing reqwest request
  parsing, auth query/header/body placement and existing TLS/redirect policy. No new
  secret diagnostics; the diagnostic gate covers the moved validation site. Tests use
  synthetic values and observe only local fixtures.
- Out of scope: discovering/probing third-party weaknesses, changing trust policy or
  credential routing, and accessing real keychains; sibling owners above retain policy.

## Validation

The implementation plan assigns a single deliverable with contract-specific evidence.
Run focused URL fixture and received-request tests, existing invalid-identifier/error
regressions, mandatory make check-commit and make lint, and real-container functional
tests. Add server-auth phase coverage for trailing slash bases in both protocols and
credentialless discovery. Embedded payload is unchanged; skills-test applicability is
recorded from the final diff. Verify a deliberate regression fails before restoring.

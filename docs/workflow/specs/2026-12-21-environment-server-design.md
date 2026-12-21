# Environment settings and server selection

Authority: [issue #1375](https://github.com/randomparity/bzr/issues/1375),
[frozen scope](https://github.com/randomparity/bzr/issues/1375#issuecomment-7925499986),
operator decisions D181–189/D193; [ADR 0230](../../adr/0230-environment-server-selection.md).

## Problem

Help does not expose the four supported environment settings. Server selection
cannot use `BZR_SERVER`, and local inline web view currently reads a profile.

## Scope and ownership

Extend the existing invocation context as the policy owner. Dispatch captures an
optional OS-string environment fallback once; a crate-private fallible resolver
selects explicit/inferred names before that fallback. Explicit inline URL bypasses
named selection. Config retains default lookup and unknown-name errors.
`with_server_selection` loses its unused flag argument; query/search pass inference
and origin only. The stored explicit/inferred name remains distinct from fallback
so credential-helper verification checks its original source, including None.
No compatibility path is needed; remove the obsolete argument.
For bug search, extract shared URL-to-query parsing so destination checks run
after context selection. Existing query-import entry point retains its routing
policy. Search hostname metadata and trusted no-match verification remain
independent of the request destination (D183). Warnings name the actual chosen
server; unmatched hosts no longer require a default when an explicit or environment
name is available. See ADR 0230 for the qualification of ADR 0027.
The shared connector observes its final trusted URL/name before connection probes,
without another config read, so setup failure cannot hide mismatch diagnostics (D188).
Local inline web bases require an absolute HTTP(S) URL with a host and no query or
fragment, exiting 7 otherwise. Ports/subpaths and alias encoding remain; global
connection and named-profile URL behavior are unchanged (D188–189).
Local inline construction uses the parsed URL serialization (D193), so host spelling,
ASCII edge whitespace and tab/newline characters normalize and default ports may be
omitted. Tests retain explicit non-default ports, installation paths and encoded aliases.

Named consumers are the shared connection target, auth commands, local web view and
minor-update cached-version warning. The warning remains best-effort and may skip
invalid selection; the actual update connection fails before credential use/network.
The connector resolves the name before loading selected credentials, reuses that
name across its trusted config check, and preserves inferred snapshot verification.

Help documents BZR_OUTPUT, BZR_CONFIG, BZR_TIMEOUT and BZR_SERVER using literal
annotations, without enabling clap env resolution or displaying ambient values.
CLI reference and embedded setup/reference guidance explain the same selection order.
The functional runner clears ambient BZR_SERVER; phases set it explicitly per case.

## Success

1. For server-selecting paths named above, order is explicit --server/--server-url,
   saved-query/URL inference, BZR_SERVER, configured default. Unknown selected names
   retain the config error. Explicit named and inline flags remain exclusive.
2. Empty fallback means absent. Selected non-Unicode fallback returns exit 7 with a
   BZR_SERVER diagnostic and remedy, omitting its raw value. Higher-priority choices
   and commands without server selection do not reject it (D181).
3. Existing output/config/timeout precedence and warnings remain unchanged, and root
   help exposes the four names. No dependency or public Rust signature changes.
4. Local inline bug view --web uses its URL before profile/credential/network access,
   with missing/broken profile, conflicting default and BZR_SERVER. Named/default
   paths, alias encoding/input order, output formats and browser rules are retained.
5. Saved queries without server use the fallback/default while trusted-helper
   verification continues to reject a changed saved server or URL mapping.

## Global Constraints

Rust/Cargo 1.89.0; current-thread Tokio runtime. No dependency or toolchain changes.
Release targets: x86_64/aarch64 Linux, powerpc64le Linux, s390x Linux,
aarch64 macOS, x86_64/aarch64 Windows. User output uses Writers. Tests use sibling
files and synthetic credentials only; no real keychain access. No ADR index edit.

## Failure model

- Actors and deployments: local terminal operator and CI invoking the CLI on its
  supported platforms; configured profiles, public reads and synthetic helper fixtures.
- Invariants and assets: selected endpoint and corresponding credentials; unchanged
  precedence/warnings; local inline URL path independent of profile and credentials.
- Accepted failure classes: none introduced. Existing unknown names and malformed
  profiles remain explicit errors when those profiles are needed.
- Covered elsewhere: TLS checks and credential source validation remain owned by
  existing tls/credentials modules; browser launch behavior by existing web tests.

## Threat model

- Boundary inventory: adds ambient BZR_SERVER to named selection; retains config
  and saved-query/URL inputs and local alias-to-URL construction. No new network
  endpoint or credential source. Environment is controlled by the invoking operator.
- Actor model: operator/CI controls argv and environment; profile data may change
  between initial selection and trusted helper loading. Trust existing helper path
  validation and credential resolution, rather than adding a second policy.
- Controls: capture fallback once, validate UTF-8 only when consumed, resolve names
  through Config, keep explicit/inferred provenance and trusted-snapshot verification.
  Inline web branches before reading config; existing percent encoding handles IDs.
  Error for malformed env names the variable and remedy without its raw bytes.
- Explicitly out of scope: replacement TLS/browser/helper authentication policies
  remain covered by their existing modules; no actual credentials or keychain access
  are required for verification of this change.

## Validation

Focused context tests inject OS strings directly, covering selection precedence,
empty fallback and inferred provenance including saved None. Unknown and non-Unicode
server input is exercised by isolated processes in tests/environment_server.rs.
Search cases include matched and unmatched hosts, with and without a configured
default, explicit/environment/inline selections and accurate fallback warnings.
Import cases retain their no-match behavior. Existing default-dependent subprocess
fixtures clear ambient BZR_SERVER. In-process tests use the test-only dispatch
façade sharing the private production implementation with an absent fallback
(D184); actual environment capture remains covered by isolated child processes.
Subprocess integration tests isolate the profile and BZR_* variables, covering
actual env capture, help names, exit codes, serverless commands and CLI precedence.
Local web tests use missing/broken config and synthetic inline credential settings
and preserve the established output/browser tests. Auth routing gets synthetic
fixture coverage. Functional phases exercise actual binary routing against the
container and credentialless reads; the runner fixture proves ambient isolation
and explicit phase override. Run make check-commit, make lint, make skills-test
and coordinated make functional-test-all (minimum functional-test if constrained).

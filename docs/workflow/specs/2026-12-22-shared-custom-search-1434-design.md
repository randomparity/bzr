# Shared custom-search evidence (#1434)

## Problem and authority

The importer and dependency collector consume search URLs under different rules.
Issue #1434 requires shared examples, declaration mismatch proof, encoded installed paths,
and public/authenticated live roots. Scope q1434-1d1bd8ad and operator D208 authorize
“Approve the #1434 test design”. This is the first of the #1429 split deliveries.

## Global Constraints

Rust/Cargo remain pinned to 1.89.0. Runtime behavior, dependencies, policy, and toolchains
remain unchanged. Use existing Python standard-library and Bash harnesses. Tests use
synthetic local data and disposable Bugzilla fixtures; no real keychain or credentials.

## Design and ownership

Extend tests/fixtures/server_urls.json with collector acceptance and importer acceptance
as independent expectations. Base cases retain their endpoint, origin, and display meanings;
the collector adds a separate acceptance observation. One Python-version-dependent
leading-space case records an explicit skip reason rather than changing parser rules.
Custom-search cases cover encoded paths, nondefault ports, IPv6, duplicate/blank values,
Unicode, alternate paths, synthetic credential stripping/rejection, invalid text, and schemes.
Add three otherwise-valid product URLs whose missing, wrong, or extra declared allowlisted
names fail validate_scope with the declaration mismatch error. Rust still imports them.
The sibling Rust tests assert acceptance, hostname and product values. Python asserts URL
validation separately from scope validation; the mismatch proof cannot pass on URL rejection.

Extend installed-runtime-test.sh using the copied binary and installed sibling scripts,
from a temporary project outside the checkout. A Python -I driver starts a loopback HTTP
fixture and launches the collector with -E -s. The fixture sees /bz%20one/rest endpoints,
decoded product filtering, and the final root (fixture,1). It shuts down and joins its thread.
Extend phase 18d using its existing disposable root: custom-search policies for public and
test identities must yield exactly those two root identities and known depth-zero nodes.

Existing fixture readers and harness entry points remain owners. No caller migration,
obsolete path, compatibility layer, public interface or persisted model is introduced.
An ADR is unnecessary: no accepted contract or ownership decision changes.
Separate language fixtures were considered; judgment: duplicate examples weaken shared proof.
Changing the consumers was rejected because runtime behavior is excluded.

## Success

The named shared cases pass independently in Rust and Python. Missing/wrong/extra names
reach the named mismatch error. Isolated installed searches preserve the encoded path and
selected product. Live custom searches return the expected public and authenticated roots
on Bugzilla 5.0, 5.2 and 5.3 using the controller-assigned images.

## Failure model

- Actors and deployments: maintainers running unit/installed checks on supported developer
  hosts; local CI; disposable real Bugzilla containers for the supported matrix.
- Invariants and assets: independent URL contracts, installed sibling resolution, encoded
  endpoints, server identity and credentialless coverage; no production-state mutations.
- Accepted failure classes: unavailable container service blocks matrix completion and is
  reported; Python-version-specific leading-space recognition is explicitly skipped because
  it is not a common validation case and no normalization contract is being added.
- Covered elsewhere: Python scanner/UTF-8/Make/CI #1435; Rust scanner/inventory #1436;
  URL runtime #1426–#1428; precedence/web #1375; profile edits #1339.

## Threat model

- Added boundary: test driver to local loopback fixture and disposable Bugzilla service.
  No production trust boundary is widened.
- Actors: trusted test operator; synthetic responses and policies are fixture-controlled.
- Controls: existing validate_custom_url and validate_scope; synthetic credential inputs;
  isolated Python flags; temporary paths; bounded child timeout; HTTP/thread cleanup.
- Out of scope: production parser/security changes and external hostile services, which
  are neither changed nor contacted by this test-only delivery.

## Validation

Controlled expectation mutations must fail Rust and Python shared tests, installed root
assertions and live root predicates before restoration. The Python mutation bypasses only
the mismatch comparison to prove the new missing/wrong/extra cases detect its absence.
Run scoped tests, make check-commit, make lint and make skills-test. Retire the transient
plan after Forge, preserving its reviewed commit and private archive. Rebuild release after
retirement. Run the fixed-image Bugzilla matrix, independent branch review, applicable
security conformance review and simplification, then exact-candidate pre-push checks and CI.

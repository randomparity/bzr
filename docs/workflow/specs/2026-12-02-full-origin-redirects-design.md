# Ordinary API redirects stay within the initial origin (#1011)

## Problem and scope
The TLS client factory currently compares hostnames, leaving scheme and effective
port outside its redirect boundary. Restore that boundary in the existing owner.
C1–C4 and exclusions are frozen in issue #1011, scope q1011-8534f617.
Only ordinary API redirects change; strict/probe clients continue refusing redirects.

## Design
Rename the private policy to `same_origin_redirect_policy`. A private validator
consumes the history and target URL, requires an initial tuple origin, and compares
`Url::origin()` values. The validator retains the ten-history-entry limit;
the callback adapts its result into follow/error actions. Display the target through the
existing credential redactor. Keep client construction and TLS trust modes intact.
No ownership transition, dependency, persisted format, or public interface is needed.
No ADR is warranted: this restores the already intended credential boundary.
The TLS proxy fixture gains three reserved path prefixes: same-origin, downgrade,
and cross-port. Anonymous CLI server-info requests exercise the resulting policy
against the existing real Bugzilla backend; rejected redirects need no destination.

## Success
C1: scheme, host and effective-port differences refuse ordinary redirects.
C2: path changes and normalized default ports remain eligible; initial history
wins over later entries and the existing redirect bound remains intact.
C3: missing/opaque origins reject; marked credentials in rejection diagnostics
remain redacted; strict/probe client policy remains disabled.
C4: isolated assertions and real-container tests cover the changed boundary.
The guarantees concern HTTP(S) redirects processed by this factory only.

## Failure model
- Actors and deployments: local CLI operators contacting configured HTTP(S)
  Bugzilla services, including TLS reverse proxies; remote services control Location.
- Invariants/assets: credentials stay within the configured request origin;
  ordinary same-origin behavior, redacted errors, and strict clients are preserved.
- Accepted failure classes: DNS/address trust within an origin remains the existing
  TLS/transport concern; rejecting a legitimate cross-origin deployment requires
  configuring its final endpoint, a deliberate boundary consequence.
- Covered elsewhere: #1002 transport consolidation; #1012 auth replay; #1016 retry
  safety. Existing TLS verification and no-redirect strict clients own their checks.

## Threat model
- Boundary inventory: existing remote Location-to-next-request boundary narrows;
  no new production boundary is added or widened.
- Actors: configured Bugzilla/reverse proxy controls Location; it is trusted only
  for destinations within the initial tuple origin.
- Control: tuple-origin equality before follow, existing hop cap, credential
  redaction on errors; rejection returns a redirect transport error.
- Out of scope: DNS changes and compromised same-origin services (existing trust);
  retry/auth replay remain with the named excluded issues.

## Global Constraints
Rust 1.89.0; current-thread Tokio; no new dependencies or toolchain changes.
Use sibling unit tests and existing functional phase; no credential interception.

## Validation
Sibling unit tests cover C1–C3 with isolated observations. The existing TLS
functional phase covers C4 using anonymous CLI requests against real Bugzilla.
Verify with `make lint`, `make test`, and Docker-backed `make functional-test`.

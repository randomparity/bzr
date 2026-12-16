# Comment-tag REST selector validation (#1191)

## Problem
The comment-tag search fallback treats rejected dot selectors like empty queries.
URL normalization can change the intended endpoint. Field lookup already validates
empty and dot selectors after resolving aliases.

## Scope
Keep validation in the client resource. Commands and callers need no migration.
Preserve the empty-search request and its existing no-alternate behavior, ordinary
path encoding, and the field validation policy. See ADR 0178.

## Success
- Whole `.` and `..` tag queries return InputValidation before an HTTP request.
- Empty tag queries retain the trailing-slash request and no alternate credential route.
- Ordinary queries remain one encoded path segment.
- Field empty/dot validation and alias lookup retain their existing behavior.

## Failure model
- Actors/deployments: CLI and library callers using supported Bugzilla REST servers.
- Invariants/assets: caller-selected endpoint, structured validation errors, existing
  authentication route selection, and ordinary/empty search semantics.
- Accepted: server-specific tag support or empty-query responses remain server policy;
  this change preserves request construction rather than defining server results.
- Other owners: shared transport owns authentication, retries and response parsing;
  field lookup retains its current validation and alias resolver.

## Threat model
- Boundary inventory: existing caller-controlled tag text enters a REST path;
  no added or widened boundary. Field selectors use the existing separate validator.
- Actor model: local CLI/library callers control query text; configured server and
  credential selection remain trusted transport configuration.
- Control: the shared identifier encoder rejects whole dots before network use and
  encodes ordinary text; empty alone retains the existing raw trailing-slash request.
  Errors include the offending selector using the existing structured error policy.
- Outside this change: server authentication, response limits and transport retries
  remain covered by shared transport; no authorization or credential policy changes.

## Validation
Use synthetic wiremock fixtures for zero-request dot errors, successful empty and
ordinary encoding, and existing alternate-route tests. Exercise the real binary
against a Bugzilla container for authenticated and credentialless dot selectors.
Run make lint, make check-commit, pre-push make test and make functional-test.

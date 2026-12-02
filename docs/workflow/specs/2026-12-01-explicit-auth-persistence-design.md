# Preserve a newer explicit auth method during detection

## Problem and success criteria

A named connection resolves a profile before detection. While the request is pending,
an operator can use `config set-server --auth-method` on that same profile and URL.
The pending writer must preserve the explicit method and its pinned provenance together,
even when the method itself matches the earlier method. A successful version result
can still update the mode and version in the same transaction.

## Persistence decision

Capture the explicit method, if present, when resolving the named target. The existing
method plus the exact pinned source represent an explicit choice. A source marker
without a method represents no choice. Carry this optional method in the private
connection context alongside the probed endpoint. The persistence decision needs only
that initial explicit choice, so it can ignore differences between non-explicit sources.

After the existing locked name and URL check, derive the explicit method again from the
reloaded profile. If it is present and differs from the initial explicit choice, skip
both auth fields and the method-change warning. Otherwise apply the existing auth
eligibility, warning and probe/fallback stamp rules (ADRs 0066 and 0069). Evaluate the
existing version-success gate independently. ADR 0086 preserves the original bytes
when the resulting transaction has no changes.

## Failure model

- Actors and deployments include local CLI operators and automation sharing a named profile.
- The protected asset is the explicit auth pair on the same endpoint at the locked write.
- An edit restoring an identical explicit choice is indistinguishable from no edit.
  Existing detection eligibility applies to that pair. Store errors follow existing handling.
- Endpoint identity belongs to #972, TLS pin writes to #976, store and schema to config
  maintainers, and live client selection and network probes to auth owners.

## Threat model

The existing boundary is detection metadata entering the operator's local profile.
The server supplies observations. The validated profile under the config lock supplies
the current explicit choice. Comparing that value with the target snapshot constrains
the writer without widening a boundary or recording credentials. A skipped auth change
produces no warning claiming that the method changed.

## Verification

Use temporary profiles and inert settings to cover changed explicit methods and same-method
provenance changes, independent mode/version persistence, warnings and unchanged bytes.
Exercise unchanged explicit and non-explicit eligibility, including probed and fallback
stamps. Extend the real-container pinned-connect check for version persistence.

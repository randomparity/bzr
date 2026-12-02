# Endpoint-bound TLS decisions (#976)

## Problem

A saved profile can change destination while its connection awaits a trust decision.
The current pin writer and rotation issuer read select the profile by name alone.
A decision for the old endpoint must not mutate or borrow trust from its replacement.
Authority: [frozen scope](https://github.com/randomparity/bzr/issues/976#issuecomment-7347763914).

## Scope and success

Extend ConnectContext's existing pin persistence boundary, without moving ownership.
Both TOFU and rotation use it. Under the existing config lock, resolve the named
profile and compare its URL with the connection URL, trimming trailing slashes on
both sides as existing detection persistence does. Only a match runs the mutator.
A replaced or removed profile skips saving; its original file bytes remain intact.
The connection continues with its accepted session trust for the captured endpoint.
Inline targets continue to skip config access.

Rotation reads retained issuer DER inside the same guarded mutator that updates
its fingerprint and display issuer. Return that optional DER to its session TLS
config; a missing, replaced or inline profile supplies none. Preserve existing
prompt, issuer-change, pin formatting, and persistence-error behavior.

No schema, CLI, locking, serialization, detection/cache, login, or keyring changes.
[ADR 0087](../../adr/0087-endpoint-bound-tls-decisions.md) records the boundary choice.

## Architecture and errors

ConnectContext owns captured name, URL, and config path; Config owns locking.
Add endpoint filtering to persist_pin_update's locked lookup. A small rotation
persistence helper captures DER in that callback and returns it after success.
Remove the unguarded Config::load_at issuer read from the rotation handler.
Existing Result propagation remains in force; no new public interface is needed.

## Failure model

- Actors and deployments: local CLI operator and concurrent config editor on supported hosts.
- Invariants and assets: a replacement profile's trust and file bytes; session issuer provenance.
- Accepted failure classes: same endpoint reconfigured in other fields is still the same target;
  the operator's accepted trust applies by endpoint, not by profile generation.
- Covered elsewhere: interactive/issuer-change policy (TLS maintainers); config locking and
  serialization (config maintainers); detection/cache (#972/#980/#965), login (#975),
  keyring (#977).

## Validation

Use inert metadata fixtures for changed scheme, host, port, path and removed profiles;
assert skipped callbacks and byte-for-byte preservation. Cover matching and trailing-slash
URLs, mutation success, idempotence, inline no-I/O, and propagated config errors.
Test rotation's returned DER and saved metadata for matching/replaced/removed/inline targets.
Extend the existing TLS functional phase with a credentialless saved-pin connection and
byte preservation after warming detection caches before the snapshot. Live concurrent
retargeting and adversarial testing are outside this run.
Run make lint, make test, and the default real Bugzilla functional tier (repo minimum).

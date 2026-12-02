# Bind detected settings to the probed Bugzilla endpoint

A named connection resolves its profile and probes its URL before taking the config lock.
Issue #972 requires that the current owner of a profile name can receive settings only
when its URL still identifies the probed endpoint.

The connection context already owns the URL supplied to detection. Pass it to the private
settings writer. Inside the validated conditional transaction from ADR 0086, look up the
name and compare the current and probed URL strings after trimming trailing slashes from
both. This follows the connected-cache convention and preserves path, scheme and port.
Return the existing skip outcome on a missing name or mismatch, before any auth warning
or mutation. A match follows the existing field and provenance rules. Inline connections
continue to bypass config persistence.

## Failure and threat model

A concurrent local profile edit can replace or remove the entry during a probe. The locked
reload supplies the current URL. A mismatch preserves the replacement bytes, including
comments, and the original command can finish using its connection. Lock, parse and
validation errors keep their existing handling. Identity is the configured name and endpoint.
A profile recreated with the same name and URL can receive the result. TLS pin updates,
login, keyring cleanup and capability or field caches have separate owners.

## Verification

Use private temporary config files and inert detection metadata to check a changed endpoint
and a matching URL with trailing slashes. Check warning suppression and unchanged bytes for
the replacement. Exercise an ordinary credentialless named connection against the default
Bugzilla container and verify its observed version is persisted under the selected profile.

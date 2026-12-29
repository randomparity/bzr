# 0298. Bind release creation to the replayed archive

## Status

Accepted

## Context

#1520 requires the packaged Linux x86_64 GNU executable to pass the canonical
suite on stable and prerelease tags. Release creation needs write access.

## Decision

Run the packaged candidate in a separate read-only job after the build matrix.
Pass its archive SHA-256 to Release only after the full replay succeeds. Require
the same digest on the file staged for upload. Keep ADR 0140 downstream.

## Consequences

A second download costs time. A rerun can reuse a successful upstream result
only when it provides the matching digest. A changed tarball requires a new
replay even if the executable inside is identical.

## Considered & rejected

- **Keep the weekly check alone.** judgment: It cannot establish which archive
  will ship.
- **Run inside Release.** judgment: Saving one download would put fixture and
  candidate execution in a job with publication permissions.
- **Compare only executable versions.** judgment: A version cannot distinguish
  two packages built from the same commit.

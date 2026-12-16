# Private weekly live fixture (#1323)

## Scope and success

The weekly driver in `tests/functional/phases/18c-skills-install.sh` owns the directory
containing its temporary config. Under umask 022 plain `mkdir` requests a directory that
ends up 0755. The CLI checks that immediate parent even inside a private temporary root.

Create it with `mkdir -m 700 "$work"` before setup. This targets only the config directory.
Changing the driver’s umask would also affect report files. The runner and production
permission warnings stay unchanged. Verify mode 0700 and a successful installed,
credentialless weekly capture without config directory warnings under umasks 022 and 077.

## Global Constraints

Use the existing Bash functional harness and Rust 1.89.0 toolchain. Add no dependencies.

## Failure model

- Actors and deployments — developers and CI running the Unix functional harness.
- Invariants and assets — private fixture config directory and visible CLI diagnostics.
- Accepted failure classes — none.
- Covered elsewhere — the functional runner owns temporary root cleanup.

## Threat model

- Boundaries — the trusted harness supplies a local work path. None added or widened.
- Actors — other local accounts have no role in the fixture.
- Control — request owner-only access at creation. A failed mkdir aborts the driver before
  config writes and reports the filesystem error.
- Out of scope — a compromised runner already controls its temporary root.

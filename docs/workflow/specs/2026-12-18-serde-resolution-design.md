# Restore fresh serde resolution (#1386)

## Problem

Cargo 1.89 cannot generate a fresh workspace lockfile because serde 1.0.229 is yanked.
Existing locked builds still work. The root and xtask manifests require that exact release.

## Scope

Use serde =1.0.230 with derive in Cargo.toml and xtask/Cargo.toml. The live crates.io
index lists serde, serde_core and serde_derive 1.0.230 as non-yanked, requiring Rust 1.71.
Update only their version/checksum entries in Cargo.lock and fuzz/Cargo.lock.
The manifest owners and consumers remain unchanged; no migration or obsolete path exists.
Decision95 approves this choice; the frozen WORK:SCOPE token is q1386-fc400681.
Retaining 1.0.229 fails fresh resolution; relaxing the exact pin conflicts with #1386.
No ADR is needed: this restores an existing dependency policy without changing a contract.
Timing behavior (#1366), unrelated updates, CLI and toolchain changes remain excluded.

### Failure model

- Actors and deployments: local maintainers and CI resolving/building this workspace and
  standalone fuzz package; Rust 1.89 for the workspace, installed nightly for fuzz.
- Invariants and assets: matching exact derive pins, unchanged Rust floor, coherent locked
  dependency graphs and no unrelated committed dependency updates.
- Accepted failure classes: registry/network outages can fail resolution; retry belongs to
  the operator. Future registry yanks require a later dependency maintenance change.
- Covered elsewhere: existing CLI behavior by repository tests and default functional suite;
  timing tooling by #1366; toolchain changes by the operator.

### Threat model

- Boundary inventory: registry metadata and crate archives enter Cargo resolution/builds;
  no boundary is added or widened by this patch.
- Actor model: registry publishers control upstream artifacts; Cargo and crates.io are trusted
  for package distribution. Bugzilla inputs retain the existing parsing boundary.
- Control per boundary: Cargo validates registry checksums and locked graphs; exact pins and
  restricted lockfile diff constrain selection. Existing tests exercise serialization use.
- Explicitly out of scope: registry compromise and upstream vulnerability discovery; this
  maintenance patch relies on existing distribution trust and defensive review.

## Success

Both manifests pin serde =1.0.230 with derive. Both committed lockfiles resolve serde,
serde_core and serde_derive 1.0.230, with no other dependency changes. Fresh workspace
resolution and the workspace/fuzz locked builds pass with their existing toolchains.

## Validation

- Mode: focused-test. Contract: fresh workspace resolution at Rust 1.89. In disposable base
  archive remove Cargo.lock and run cargo generate-lockfile: expected red exit101, yanked
  serde1.0.229 (reproduced). Apply both pins in disposable archive, then run
  cargo +1.89.0 generate-lockfile: expected green; fresh resolution is evidence only.
- Mode: focused-test. Contract: matching derive pins and coupled lock graphs. Parse manifests
  and compare original/candidate lock package records: reject mismatched pins, disabled derive
  or changes outside serde/core/derive version/checksum fields; base fails expected1.0.230.
  Validate real artifacts with cargo +1.89.0 build --locked --workspace and
  RUSTFLAGS='--cfg fuzzing' cargo +nightly build --locked --manifest-path fuzz/Cargo.toml --bins.
- Integration: make check-commit, make lint and default make functional-test; existing
  mandatory hooks remain enabled. No new executable application behavior requires a phase.

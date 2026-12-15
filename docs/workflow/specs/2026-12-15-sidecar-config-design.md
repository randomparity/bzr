# Host config isolation for comparison runners

## Problem

Stock and RHBZ comparison phases use the host CLI after sidecar startup.
The shared XDG directory lets a sidecar process change what the next CLI call reads.

## Scope

For #1249, adopt [ADR 0158](../../adr/0158-sidecar-config-boundary.md).
Each runner owns one fresh root and traps cleanup immediately after allocation.
The comparison library creates sibling host and work directories before staging.
Only work becomes FUNC_CONFIG_DIR. The adapter still exchanges files in work/compare
and TLS fixtures remain in work. A setup failure stops the run and triggers cleanup.
Keep the runners' existing exit status handling. No exclusions from #1249.

## Global Constraints

Use the existing Bash harness on macOS and Linux, Docker or Podman, and Rust 1.89.0.
Keep umask 077, ADR 0044's writable /work layout and the #995 BZR_CONFIG isolation.
Use only existing dependencies.

## Success

1. Both runners load the disposable host config outside the exchange. The caller's
   config stays unchanged and explicit disposable config selection still works.
2. The real sidecar can read and write exchange files. Its /work contains neither
   bzr/config.toml nor the host directory. The host marker survives sidecar writes.
3. Cleanup targets the private root on success or staging failure.

## Failure model

- Actors and deployments — Developers and CI running stock and RHBZ comparisons.
- Invariants and assets — Host config integrity and privacy across sidecar operations,
  working exchange paths, private temporary files and runner cleanup.
- Accepted failure classes — Forced termination can leave private files behind because
  EXIT cannot run on an uncatchable signal.
- Covered elsewhere — The #995 integration fixture covers caller config precedence.
  ADR 0044 governs the sidecar network and cache.

## Threat model

- Boundaries — No new or widened boundary. Narrow the host bind mount. The host
  stages fixtures and reads comparison output. The sidecar can modify exchange data.
- Actors — Trust the host runner, local filesystem and container runtime to enforce
  the bind mount. Treat sidecar processes as untrusted with respect to host config.
- Controls — Create private siblings before startup, clear inherited BZR_CONFIG
  and bind only work. Setup errors may identify a path but need no config contents.
  Use synthetic data to test visibility and exchange access.
- Limits — This file visibility fix does not conceal deliberately supplied test
  credentials or authenticate comparison results. The protocol needs shared inputs
  and writable outputs. Host or container runtime compromise bypasses mount isolation.

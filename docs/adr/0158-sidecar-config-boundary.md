# ADR 0158 — Keep the host comparison config outside the sidecar mount

## Status

Accepted

## Context

Both comparison runners let the sidecar write the directory where the host CLI reads
its server and authentication settings. Issue #1249 requires the config to stay private.

## Decision

Give host XDG configuration and the sidecar exchange separate sibling directories
under one private temporary root. Only the exchange becomes the writable /work bind
mount defined by [ADR 0044](0044-python-bugzilla-comparison-sidecar.md).

## Consequences

The runners can clean up both directories together. The sidecar still receives test
credentials deliberately supplied to comparison operations. It has no mount of the
host configuration, even while the host CLI updates that configuration between phases.

## Considered & rejected

- **Keep the current mount.** verified: at 53edca72, both runners export FUNC_CONFIG_DIR
  as XDG_CONFIG_HOME and tests/functional/compare-lib.sh binds it read-write at /work.
- **Bind just compare at /work/compare.** verified: tls_fixture_start in
  tests/functional/lib.sh also prepares TLS material directly under FUNC_CONFIG_DIR
  for pybz_proxy_start in tests/functional/compare-lib.sh at 53edca72.
- **Use two independent temporary roots.** judgment: unnecessary cleanup complexity.

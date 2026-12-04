# ADR 0137: Allocate host functional proxy ports at bind time

## Status

Accepted (2026-12-04)

Implementation approval was contingent on #1049 landing.
[Approval record](https://github.com/randomparity/bzr/issues/1048#issuecomment-7409263746)

## Context

[ADR 0030](0030-dynamic-functional-test-container-ports.md) assigns container
host ports through the container runtime and keeps fixed offsets for the
host TLS and Red Hat response-shape proxies. Distinct backend ports can still
yield proxy ports occupied by other listeners. A readiness probe to an
occupied port can receive a reply from another process.

## Decision

Each host functional proxy asks the kernel for a loopback listen port by
binding port zero. It publishes its actual port after initializing the
listener, and the owning harness uses that port. An explicit host proxy
port override still requests the supplied port.

This decision supersedes ADR 0030's host proxy fixed-offset
policy. ADR 0030 continues to govern container names and container host
port allocation. [ADR 0050](0050-run-comparison-proxies-in-sidecar-namespace.md)
continues to govern comparison-sidecar listeners.

## Consequences

Concurrent host fixtures can start against the same backend without
coordinating default proxy ports. Operators who need a predictable debugger
port can use the existing overrides. A comparison profile that saves a
host proxy URL keeps the listener alive for the lifetime of that profile's
probe.

## Considered & rejected

- Keep offsets and fail when occupied. verified: the base functional
  startup helpers derive identical ports for repeated launches against the
  same backend, and the focused phase case fails with overlapping launches
  at commit `25cb14f1`.
- Reserve a candidate with a short-lived socket and pass its port to the
  proxy. judgment: releasing the candidate before the proxy binds leaves
  a window in which another process can claim it.

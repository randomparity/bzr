# Exclusive functional proxy ports

## Problem

An operator who pins a proxy port expects the fixture to own that endpoint.
The threaded HTTP servers inherit socket reuse settings. Depending on the OS,
a competing bind can succeed and send test traffic to the wrong process.
Issue #1245 reports the configuration risk without claiming a macOS reproduction.

## Global Constraints

Keep the Python standard library, standalone sidecar staging, and Bash harness.
Preserve loopback, port zero, explicit overrides and readiness under ADR 0137.

## Design and success

- C1 (#1245). Each script owns its listener. Use a local threaded server subclass
  and derive the Red Hat drain server from it. Before constructing a nonzero
  listener, disable address and port reuse on that instance. On address conflict
  exit nonzero before readiness, naming the port and retaining the text
  `Address already in use` consumed by `compare-lib.sh`. Propagate unrelated errors.
- C2 (#1245). In the isolated comparison fixture, try the TLS, Red Hat plain and
  Red Hat drain commands against a real socket during startup and while listening.
  Check failure, diagnostic and empty stdout. A listener alone can reject a second
  bind even on the permissive implementation.
- C3 (#1048, ADR 0137). Leave kernel allocation and readiness untouched. Existing
  reuse and rollback tests verify explicit success after release. No caller changes.

A probe followed by closing and rebinding would race the other process. A shared
Python module would change the single-file staging in `run-compare.sh`. The two
small local classes keep that packaging intact. No exclusions from #1245.

## Failure model

- Actors and deployments — local operators and CI on macOS or Linux, including
  Linux comparison namespaces and concurrent checkouts.
- Invariants and assets — the intended listener receives test credentials.
  A failed bind publishes no ready port.
- Accepted failure classes — a recently closed explicit port may remain busy.
  The operator can wait or choose another port.
- Covered elsewhere — ADR 0137 and the existing rollback fixture cover
  startup publication and child cleanup.

## Threat model

- Boundary inventory — existing harness arguments, kernel bind and child output.
  No boundary added or widened.
- Actor model — trust the harness and kernel. Another local process may already
  own the requested port.
- Controls — keep existing integer parsing and loopback binding. Let the kernel
  arbitrate without reuse. A collision reports the port and reason without keys.
- Outside this control — a process taking over after the fixture exits requires
  a separate lifetime guarantee. The issue addresses bind-time ownership.

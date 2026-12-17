# Functional container init (#1387)

## Problem

The concurrent matrix on an 8 GiB no-swap guest loses large transfers to global
OOM kills. The existing entrypoints exec Apache as PID 1. Apache2::SizeLimit
0.97 treats a worker whose parent is PID 1 as the main process and logs rather
than recycling it. The observed workers retain large Perl allocations.

## Scope and design

Use the runtime's existing `--init` switch in setup-bugzilla.sh's container
creation. The init becomes PID 1; Apache becomes its child; worker PPIDs exceed
1, allowing SizeLimit's existing after-request child_terminate path to work.
No change to images, entrypoints, SizeLimit thresholds, worker pool sizes,
version concurrency, test fixtures, API modes, assertions, or transfer retries.
Existing-container reuse remains reuse: reset recreates a pre-change container.
The existing setup command owns the addition; callers and cleanup keep their
current boundaries. See [ADR 0218](../../adr/0218-functional-container-init.md).

Authority: #1387 and WORK:SCOPE q1387-49cee32f, operator decision
“DECISION: Approve the init-first design”. Product startup (#1328), xtask timing
and Makefile (#1366), and VM provisioning (operator) remain excluded.

## Success and validation

- A newly created functional container requests init under Podman or Docker.
  A mock-runtime regression exercises actual setup start for each runtime;
  removing --init must fail that regression. Runtime creation failure remains
  fatal and must not proceed to health probing.
- Current bz50, bz52 and bz53 definitions are built sequentially under private
  tags without replacing shared tags. A private validation shim maps only the
  existing three default image names to these private images.
- Original `make functional-test-all` passes with the unchanged 49 MiB public
  and private fixtures, modes, transfer shapes and byte comparisons. Capture
  guest journal OOM counters and each container's memory peak/events, process
  parentage and SizeLimit recycling evidence while it runs. Require no new
  guest OOM kills or container OOM kills. A failed run is evidence, not success;
  return to the operator before changing scheduling or pool settings.
- Run make setup, make check-commit and make lint; obtain branch review and CI.

## Failure model

- **Actors and deployments:** local developers/CI using Podman or Docker;
  acceptance deployment is the approved 8 GiB no-swap Podman guest and three
  current source images, with no unrelated concurrent functional workload.
- **Invariants and assets:** complete fixture/mode/byte coverage, completed
  requests, existing version concurrency/limits, container teardown, shared images.
- **Accepted failure classes:** none for the stated matrix success criterion;
  transient registry/build service failures block validation rather than justify retries.
- **Covered elsewhere:** product startup #1328; xtask/Makefile #1366; VM provisioning
  operator; existing cleanup and runtime-removal checks retain their owners.

## Threat model

- **Boundary inventory:** existing operator-to-runtime container creation gains
  a literal --init switch; no new data source, network exposure or permission.
- **Actor model:** local operator and runtime host are trusted; test Bugzilla
  traffic retains the existing fixture credentials and reachability.
- **Control per boundary:** existing quoted container/image/port arguments and
  runtime create errors retain their behavior. The runtime supplies its installed
  init binary; a missing init fails creation rather than selecting a fallback.
- **Explicitly out of scope:** malicious replacement runtimes/images and VM
  provisioning remain operator responsibilities; no weakened runtime isolation.

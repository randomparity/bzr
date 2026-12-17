# Functional matrix memory isolation (#1387)

## Problem and authority

Concurrent full-version coverage exhausted the 8 GiB no-swap guest. Init alone
did not prevent OOM. Sequencing with init eliminated observed OOM kills but
still failed the large REST bug-batch transfer on each version at 684550b3.
A matched 5.2 no-init control passed; it supports a retirement/reuse hypothesis
without proving it or satisfying the integrated acceptance gate.

WORK:SCOPE q1387-49cee32f and Decisions 57, 58 and 61 govern this design:
“DECISION: Remove --init and keep verified sequencing”. Withdraw the initial
init change; make no other container, worker-pool or host change. Decision 58
authorizes only AGENTS.md:246–252 runtime guidance, preserving every testing
requirement. See [ADR 0218](../../adr/0218-functional-container-init.md).

## Design

Leave setup and version images identical to main. Remove the discarded init
regression and its gate invocation, and remove the README init instructions.
Structural comparison against integrated main proves that startup is unchanged;
the end-to-end large-transfer coverage remains the behavior proof.

Build once using the existing release override/fallback. Run bz50, bz52 and
bz53 in their existing order, one foreground complete suite at a time. Stream
output. After each start/suite outcome, call existing setup stop and require
its verified-removal result before the next start, including inherited KEEP.
That command already checks absence and runtime reachability.

Startup or suite failure remains a failed version; after verified shutdown,
continue remaining versions and retain aggregate failure. A shutdown failure
fails that version, records later versions as not run, and prevents startup.
Retain ownership for a final EXIT cleanup attempt. No transfer retry.
Only the current started/partially-started version is owned for teardown.
Remove obsolete parallel PIDs, temporary logs and buffered output. TERM and
INT exit 143/130. TERM waits for the foreground suite before cleanup and exit,
without starting another version. Existing inner fixture cleanup is unchanged.

## Success and validation

- Execute the actual scheduler against mocked setup/suite/build boundaries:
  exact start/run/end/stop order with KEEP, build-once/prebuilt reuse,
  startup/suite failures, failed shutdown halting progression, build failure
  before startup, and TERM waiting for foreground completion. Bypass shutdown
  deliberately to prove the sequencing regression fails.
- Structural startup equivalence to main must fail while init remains and
  pass after its withdrawal; restore the flag temporarily to prove it bites.
- Integrate 405f1272 without rewriting history. Original make functional-test-all
  must pass against the private current-source images with unchanged 49 MiB
  fixtures, modes, shapes and byte comparisons, including main's new startup
  cases. Obtain the VM grant first. Capture guest OOM counters/kernel and
  container memory events/peaks before teardown. Require no new OOM kills.
  Failed measurements and diagnostic controls remain evidence, not acceptance.
- Pass canonical lint/check-commit and final review before PR delivery.
- Update only the approved AGENTS runtime paragraph after successful validation:
  sequential scheduling and observed duration/build context; retain testing
  obligations, additional-time and stale-image/rebuild guidance.

## Failure model

- **Actors and deployments:** local developers/CI using Podman or Docker;
  acceptance is the 8 GiB no-swap guest and three private source images with
  no unrelated concurrent functional workload.
- **Invariants and assets:** complete version/fixture/mode/byte/startup coverage,
  no overlapping owned servers, honest results, shared images/other checkouts.
- **Accepted failure classes:** none for matrix success; unavailable runtime or
  unverified removal blocks progression and exposes incomplete coverage.
- **Covered elsewhere:** product startup #1328 (integrated main); timing/Makefile
  #1366; host/VM and other instruction-file coordination operator; fixtures
  remain owned by the existing inner runner.

## Threat model

- **Boundary inventory:** existing quoted setup/suite invocations, no new input.
- **Actor model:** operator/runtime trusted; fixture network/auth unchanged.
- **Control per boundary:** explicit outcomes, checked stop, current-version
  ownership; no silent teardown success or fallback startup behavior.
- **Out of scope:** malicious runtime/images and VM provisioning operator-owned.

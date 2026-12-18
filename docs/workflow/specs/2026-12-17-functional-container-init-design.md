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

Leave startup and version images identical to main. Decision 69 authorizes only
the stop verification correction described below. Remove the discarded init
regression and its gate invocation, and remove the README init instructions.
Structural comparison of startup and version sources against integrated main proves
that startup is unchanged;
the end-to-end large-transfer coverage remains the behavior proof.

Build once using the existing release override/fallback. Run bz50, bz52 and
bz53 in their existing order, one foreground complete suite at a time. Stream
output. Decision 81 sets KEEP=1 only for each inner suite invocation: the
matrix owns the first container shutdown check, while the inner runner still
cleans its files and standalone warning-only cleanup is unchanged.
After each start/suite outcome, call existing setup stop and require
its verified-removal result before the next start, including inherited KEEP.
Decision 69 requires positive absence verification: after the existing force-removal
attempt, capture one successful `ps -a --format '{{.Names}}'` listing. A failed
listing returns nonzero with an unable-to-confirm diagnostic. Compare complete
name lines exactly with the selected runtime-canonical container name
(`${CONTAINER_NAME#/}` removes the optional leading slash only for comparison): a survivor returns nonzero
with the existing refused-removal diagnostic; an absent exact name succeeds,
including when only similarly named containers exist. Decision 82 requires
literal case-sensitive comparison, independent of inherited nocasematch. This replaces the ambiguous
negative inspect plus independent version probe in cmd_stop only. Start/status,
operator-selected names and removal policy remain unchanged. ADR 0067 already
requires honest removal status; no supersession or prefix confinement is needed.
Decision 100 scans the captured names in memory with a newline delimiter and
literal comparison. No input redirection or temporary input file is needed, so
resource exhaustion cannot skip the comparison and turn a survivor into success.

Startup or suite failure remains a failed version; after verified shutdown,
continue remaining versions and retain aggregate failure. A shutdown failure
fails that version, records later versions as not run, and prevents startup.
Retain ownership for a final EXIT cleanup attempt. No transfer retry.
Only the current started/partially-started version is owned for teardown.
Remove obsolete parallel PIDs, temporary logs and buffered output. TERM and
INT exit 143/130. TERM waits for the foreground suite before cleanup and exit,
without starting another version. Existing inner file cleanup is unchanged.

## Success and validation

- Execute the actual scheduler against mocked setup/suite/build boundaries:
  exact start/run/end/stop order with caller-unset and inherited KEEP, build-once/prebuilt reuse,
  startup/suite failures, failed shutdown halting progression, build failure
  before startup, and TERM waiting for foreground completion. Bypass shutdown
  deliberately to prove the sequencing regression fails. A first matrix stop
  failure must keep the aggregate failed and later versions NOT RUN even if
  the final EXIT cleanup succeeds.
- Structural startup equivalence to main must fail while init remains and
  pass after its withdrawal; restore the flag temporarily to prove it bites.
- Integrate 405f1272 without rewriting history. Original make functional-test-all
  must pass against the private current-source images with unchanged 49 MiB
  fixtures, modes, shapes and byte comparisons, including main's new startup
  cases. Obtain the VM grant first. Capture guest OOM counters/kernel and
  container memory events/peaks before teardown. Require no new OOM kills.
  Failed measurements and diagnostic controls remain evidence, not acceptance.
- Cover successful removal, already absent, surviving exact name, similar names,
  failed listing after failed removal and failed listing after successful removal
  using the actual stop command with a fake external runtime under nocasematch,
  including a case-only neighbor. The first run must
  expose the prior false success; deliberate verification bypass must fail.
- After a successful survivor listing, exhaust scan setup descriptors in an
  isolated shell-only fixture. Both stop and reset must fail without reporting
  removal or invoking the harmless start sentinel. The actual copied stop/reset
  functions remain the test subject; no real runtime is called.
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

- **Boundary inventory:** existing quoted setup/suite invocations; regression
  fixture subprocesses cross inherited environment and executable lookup boundaries.
- **Actor model:** operator/runtime trusted; fixture network/auth unchanged.
  A developer may export a runtime wrapper or use a temporary path containing a colon.
- **Control per boundary:** explicit outcomes, checked stop, current-version
  ownership; successful exact-name inventory before accepting teardown, with no silent
  teardown success or fallback startup behavior.
- **Fixture control (Decisions 74/82):** copied setup and scheduler run via absolute Bash and a
  clean environment. Their PATH contains only the fake runtime/build boundary
  and the explicitly staged existing helper executables required by each fixture.
  Reject non-absolute or colon-containing fixture paths before setup invocation.
  Harmless exported runtime/build/lookup sentinels must remain uncalled in normal
  and TERM launches; reject an unsafe TMPDIR
  through the actual fixture entry point. Never probe a real runtime to prove isolation.
- **Out of scope:** malicious runtime/images and VM provisioning operator-owned.

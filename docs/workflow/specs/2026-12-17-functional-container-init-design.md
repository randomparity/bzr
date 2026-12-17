# Functional matrix memory isolation (#1387)

## Problem and authority

An unchanged concurrent matrix on the 8 GiB no-swap guest still OOM-killed
workers after init corrected Apache parentage. The measured init-only code at
f0235077 produced 8 transfer failures in 505 seconds and 18 new guest OOM kills.
The installed SizeLimit 0.97 retired some workers, while final idle pools still
retained individual workers up to 455/627/518 MiB across bz50/bz52/bz53.

WORK:SCOPE q1387-49cee32f and operator Decision 57 govern the revised design:
“DECISION: Approve sequential versions with verified shutdown”. Preserve init;
no worker-pool, host, fixture, mode, assertion or retry changes. Decision 58
authorizes only AGENTS.md:246–252 runtime guidance, preserving testing requirements.
See [ADR 0218](../../adr/0218-functional-container-init.md).

## Design

Build once using the existing release override/fallback. Run bz50, bz52 and
bz53 in the existing order, one foreground complete suite at a time. Stream
version output directly. After each start/suite outcome, call the existing
setup stop command and require its verified-removal result before the next
start, including when BZR_FUNC_KEEP is inherited. That command already checks
container absence and runtime reachability; do not duplicate runtime logic.

Startup or suite failure remains a failed version; after verified shutdown,
continue the remaining versions and retain the aggregate failure result. A
shutdown failure fails that version, records later versions as not run, and
prevents their startup. Retain current ownership for a final EXIT cleanup
attempt; cleanup failure cannot turn a failure into success. No transfer retry.

Only the current started/partially-started version is owned for cleanup. Remove
the obsolete parallel PID array, log directory and buffered-output path. TERM
and INT exit 143/130. A trapped TERM waits for the foreground suite to return,
then stops the current container before exiting, without starting another.
Existing inner-runner phase and fixture cleanup remain unchanged.

## Success and validation

- Mock external setup/suite/build boundaries while executing the actual matrix
  runner: exact start/run/end/stop ordering for three versions with KEEP=1;
  one build, prebuilt reuse, startup/suite failures, shutdown failure halting
  progression, build failure before startup, and TERM after foreground completion.
  Deliberately remove the shutdown call to prove the sequencing regression fails.
- Original make functional-test-all must pass with the unchanged 49 MiB public
  and private fixtures, modes, shapes and byte comparisons against the existing
  private images of the current three source definitions. Wait for the explicit
  VM grant. Collect guest OOM counters/kernel and container memory events/peaks,
  parentage/recycling evidence before teardown. Require no new OOM kills. The
  concurrent per-container peaks are not isolated upper bounds; serial memory
  fit and wall time remain unmeasured until this run succeeds.
- Canonical make lint/check-commit and reviewed final candidate must pass before
  PR delivery; no PR while the functional criterion is incomplete. Preserve the
  prior init-focused regression and its red/green/mutation evidence.
- Correct only the approved AGENTS.md runtime paragraph: describe sequential
  scheduling and, after successful validation, cite the observed full-run duration
  with its warm/cold build context. Preserve every functional-testing requirement.

## Failure model

- **Actors and deployments:** local developers/CI on Podman or Docker; acceptance
  deployment is the approved 8 GiB no-swap guest, three current private images,
  and no unrelated concurrent functional workload.
- **Invariants and assets:** full version/fixture/mode/byte coverage; no overlapping
  owned servers; honest aggregate outcomes; shared images and other checkouts.
- **Accepted failure classes:** none for matrix success; unavailable runtime or
  failed removal blocks progression and records incomplete coverage.
- **Covered elsewhere:** product startup #1328; timing/Makefile #1366; host/VM and
  other instruction-file coordination operator; existing inner cleanup owns fixtures.

## Threat model

- **Boundary inventory:** existing quoted setup/suite invocations, no new input.
- **Actor model:** operator/runtime trusted; fixture network retains existing auth.
- **Control per boundary:** explicit operation outcomes, checked stop result, current
  version ownership; no silent teardown success or alternate runtime fallback.
- **Out of scope:** malicious runtime/images and VM provisioning remain operator-owned.

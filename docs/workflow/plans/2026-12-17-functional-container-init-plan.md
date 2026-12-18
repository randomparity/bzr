# Final sequencing implementation (#1387)

Expected implementation size: 450–600 changed lines (M frozen complexity).
Branch feat/functional-memory-1387; BASE_BRANCH main; integrate405f1272 without rewriting.
Fixed denominator250 from live #1387/run-all-versions45 assessment. Full-spec,
one tightly coupled Cast unit; no deferrals. Decisions57/58/61/69 are authoritative.
No VM or nested reviews before separate grants. Only Decision 69 stop verification is additionally authorized; no startup/host/pool changes.
Guardrails: make lint, make check-commit, make functional-test-all.

## Starting evidence

The scheduler and seven-case regression are already implemented at 684550b3.
Initial concurrent-scheduler red, shutdown-bypass mutation red, focused green,
environment regression and local lint/check-commit proof are retained privately.
Do not recreate that implementation or rerun a completed step merely for a new phase.
The full serial matrix with init at that commit failed2264pass3fail31skip with
zero new OOM kills. One matched no-init 5.2 control passed757/0/9; that is diagnostic
evidence and is not a final gate. Keep both failed and control evidence.

## Task 1: Withdraw the discarded startup change

Files: tests/functional/setup-bugzilla.sh; delete
tools/functional-container-init-tests.sh;
remove its single invocation from tools/functional-runtime-env-tests.sh;
remove the init-specific paragraph from tests/functional/README.md.
Interfaces: original setup start/stop must match integrated main; no image or
entrypoint changes. The scheduler consumes the same existing start/stop boundary.

Verification: Mode: focused-test. Case startup-equivalence uses:
```bash
git diff --exit-code 405f1272de3e80870f90fe11b0d6dc0be58269da -- \
  tests/functional/setup-bugzilla.sh tests/functional/versions/
```
Expected red exit1 while --init remains; remove the sole line and expect exit0.
Temporarily restore that flag, observe exit1, then restore and expect exit0.
This structural check proves withdrawal of an unmerged startup change; the
full matrix remains the executable transfer proof.

The resulting setup launch remains exactly:

```bash
    $CONTAINER_RT run -d \
        --name "$CONTAINER_NAME" \
        -p "$port_publish" \
        "$IMAGE_NAME"
```

Remove exactly:
`bash "$ROOT/tools/functional-container-init-tests.sh"`
from the runtime-env self-test. Run trash tools/functional-container-init-tests.sh
for recoverable deletion of the complete owned file. It tests discarded init support and
has no remaining caller. Do not replace it with an unrequested startup abstraction.
Remove the complete README paragraph:
“Newly created containers use the runtime's init process so Apache workers
can recycle after large requests. Recreate an existing container with
tests/functional/setup-bugzilla.sh reset to receive this behavior. Podman
needs its container-init binary installed in the runtime host or VM.”
The source paragraph retains Markdown code-span delimiters around the reset command;
remove that whole paragraph and no adjacent setup instructions.

## Task 2: Verify retained scheduler and integration

Files consumed unchanged: tests/functional/run-all-versions.sh,
tools/functional-matrix-tests.sh and its existing runtime-env gate invocation.
Interfaces: cleanup_current() verifies stop and clears ACTIVE_VERSION only on
success; record_version(version) aggregates results and prevents later starts
after failed shutdown; run_version(version) runs startup plus the foreground suite.
The inner runner retains fixture cleanup and single-version KEEP semantics.

Verification: Mode: focused-test. Run bash tools/functional-matrix-tests.sh:
seven cases must pass for ordering/KEEP, build-once/prebuilt, startup/suite/stop/build
failures and TERM waiting for foreground completion. The existing deliberate
shutdown-bypass proof at 684550b3 already failed this same test; preserve that evidence.
Run bash tools/functional-runtime-env-tests.sh: environment and seven scheduler
cases pass, with no invocation of the deleted init test.
Run canonical make lint and make check-commit after the startup withdrawal
and main integration; expect no warnings and all tests green. Keep hooks.
Review the final source diff: it must retain sequencing and contain no launch
or image changes relative to integrated main.

## Task 3: Prove and document the final solution

Files: tests/functional/README.md and AGENTS.md:246–252 runtime paragraph only.
Interfaces: existing make functional-test-all and KEEP; no new settings.
Verification: Mode: task-test-not-applicable. Human runtime/README guidance describes
the executable contracts covered above; prose snapshots cannot establish truth.
Preserve README sequencing, streamed output, aggregate failures, verified teardown
despite KEEP, and NOT RUN coverage on failed stop; remove only discarded init prose.

After VM grant, rebuild the release binary at the tested commit, record version
and checksum, and run original make functional-test-all using the retained private
all-three source images. Preserve fixtures/modes/assertions and no transfer retries.
The integrated main startup cases must execute. Capture before/after guest OOM
counter/kernel, per-container memory events/peaks and process evidence before
teardown. Expect exit0 and no new OOM kills. A residual failure is not green:
return its evidence to the operator without another policy change.

After success, update only the approved AGENTS runtime paragraph: sequential
versions and observed real duration rounded up to minutes, with actual image/build
context; preserve the additional-time and mod_perl/stale-CGI rebuild guidance and
every testing obligation. Check the changed paragraph against approved base blob
f1c5f5f793cb1c3e9cf22252cbf7d3565dca628c. No other instruction edit.

Reconcile contracts/evidence, retain the Forge result only after acceptance, then
obtain final branch/security reviews and CI-green mergeable PR. No merge.
Clean only owned observers/temporary artifacts; retain private images while further
validation may be needed and leave shared images/other checkouts untouched.

## Task 4: Decision 69 positive absence verification

Supersedes Task 1’s whole-setup equivalence requirement only for cmd_stop.
Startup region and version sources must remain equal to integrated main.
Files: tests/functional/setup-bugzilla.sh; tools/functional-stop-tests.sh;
tools/functional-runtime-env-tests.sh existing gate invocation.
Current and intended owner: setup cmd_stop owns removal and its verification;
all stop callers remain unchanged. Delete its inspect-negative/version-probe path.
Keep the existing rm -f attempt, operator-selected name and refused-removal diagnostic.
Require successful `ps -a --format '{{.Names}}'` captured into a local variable.
Listing failure emits unable-to-confirm and returns 1. Compare complete names
exactly with `${CONTAINER_NAME#/}` using a Bash read loop, no regex or substring
matching. Preserve the original rm/start argument. Include slash-prefixed survivor
and slash-prefixed similar-name-only cases because runtime listings omit that slash. Survivor returns 1;
empty inventory or only similar names returns 0. No retries or new dependencies.

Verification: Mode: focused-test. New tools/functional-stop-tests.sh copies real
setup/container-env into a private fixture with fake podman external boundary.
Six cases: successful removal; absent after failed removal; exact survivor after
failed removal/inspection with responsive version; only similar names; failed listing
after failed removal; failed listing after successful removal. Assert statuses and
no successful-removal message on failure. Run bash tools/functional-stop-tests.sh:
expect red on prior false success, implement, green. Deliberately bypass listing
failure check and prove red, then restore and prove green. Add the test to the
existing runtime-env entry point without Makefile edits. Retain seven matrix cases
including failed stop blocking the next start and final cleanup retry.
Run canonical lint/check-commit, rebuild release at revised commit, execute original
full three-version matrix with the granted VM and unchanged private images, collect
guest/kernel/container/deployment/shutdown evidence as before, then release VM.
Earlier green matrix is retained evidence but does not substitute for this gate.
No ADR 0067 edit or change to single-version warning-only cleanup semantics.

## Decisions 81/82: close first-check and fixture boundaries

The extra size is authorized fixture coverage and isolation, not a production
abstraction. Keep M250 denominator and prior review consumption unchanged.
Set KEEP=1 only on run_version’s inner run-tests invocation; setup start/stop
retain the caller environment. Standalone run-tests warning semantics stay intact.
Use case-sensitive [ equality in cmd_stop, preserving canonical slash handling.

Verification: focused-test. Matrix fixture uses absolute Bash/env-i and a PATH
containing fake Cargo plus explicitly staged dirname/chmod/cat/unlink/sleep.
Export harmless Cargo/dirname sentinels, reject unsafe temporary paths, and
check normal and TERM subprocess isolation. Explicit assertion exits are required
under Bash 3.2. Cover success with caller KEEP unset and inherited, plus first
stop failure with successful EXIT retry for both states: aggregate1, no later
starts and two NOT RUN results. Stop fixture runs under nocasematch and includes
a case-only neighbor. Prior production behavior must fail these checks.
Deliberately bypass KEEP, restore [[ comparison and each subprocess’s env-i
guard, observing red then restored green. No real build/runtime security probes.
After canonical local gates, obtain VM capacity for the authorized one integrated
full matrix, record deployment/kernel/container/shutdown evidence and release VM.
Request reviewer capacity for the authorized correctness/security pair. No merge.


## Decision 100 correction

Replace the here-string name scan with an in-memory complete-line scan after the
successful runtime listing. Preserve literal case-sensitive identity under
nocasematch, optional leading-slash handling, startup and removal policy.
The isolated regression copies the actual stop/reset functions, injects a
three-descriptor soft limit only after listing succeeds, and uses shell-only
runtime/start stand-ins. Prove both operations refuse a surviving target without
success output or restart. The former here-string implementation must fail each
regression; no real runtime probe is allowed.

Retain existing successful matrix evidence and all consumed review history.
Run local lint/check-commit, build and verify the revised deployed candidate,
then one authorized full three-version matrix after explicit VM transfer. Follow
with the expressly approved independent correctness and defensive-control pair
when review capacity transfers. No further main integration or runtime estimate
edit. Keep both ADR 0067 accepted-policy disclosures.

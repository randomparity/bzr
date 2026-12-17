# Final sequencing implementation (#1387)

Expected implementation size: 250–350 changed lines (M frozen complexity).
Branch feat/functional-memory-1387; BASE_BRANCH main; integrate405f1272 without rewriting.
Fixed denominator250 from live #1387/run-all-versions45 assessment. Full-spec,
one tightly coupled Cast unit; no deferrals. Decisions57/58/61 are authoritative.
No VM or nested reviews before separate grants. No other container/host/pool changes.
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

The resulting setup launch is exactly:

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

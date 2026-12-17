# Functional container init implementation (#1387)

Expected implementation size: 70–110 changed lines (M frozen complexity).
Branch feat/functional-memory-1387; BASE_BRANCH main at 011532581400ef645208299b19da71875fb68ae6.
Guardrails: make setup, make check-commit, make lint, make functional-test-all.
Fresh detached-base make setup/check-commit green, 228 seconds; exact-base CI green.
Frozen denominator250 from WORK:SCOPE q1387-49cee32f live issue/source assessment.
No deferrals. Execute as one tightly coupled Cast unit; no parallel implementation.

## Task 1: Cover and request runtime init

Files: new tools/functional-container-init-tests.sh; modify
 tools/functional-runtime-env-tests.sh and tests/functional/setup-bugzilla.sh.
Interfaces: existing setup-bugzilla.sh start invokes runtime run -d; new test is
an executable Bash self-test, invoked by the existing runtime-environment gate.
Verification: Mode: focused-test. Newly created containers request init under
both runtimes; creation failure remains fatal before port/health probing.
Expected red: bash tools/functional-container-init-tests.sh fails its --init
assertion against unchanged setup. Green: same command exits0 for four cases.
Create the following complete self-test, then run it before the production edit:

```bash
#!/usr/bin/env bash
# Exercise actual container creation without a runtime daemon or network.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
trap 'rm -r "$workspace"' EXIT
runner="$workspace/checkout/tests/functional"
mkdir -p "$runner" "$workspace/bin"
cp "$root/tests/functional/"{setup-bugzilla,container-env}.sh "$runner/"
for tool in dirname cksum cut seq grep head python3; do
  ln -s "$(command -v "$tool")" "$workspace/bin/$tool"
done
cat >"$workspace/bin/curl" <<'SH'
#!/bin/bash
printf '{}\n'
SH
cat >"$workspace/runtime" <<'SH'
#!/bin/bash
set -euo pipefail
printf '%s\n' "$*" >>"$TRACE"
case "$1 $2" in
'container inspect') exit 1 ;;
'image inspect') exit 0 ;;
'run -d')
  printf '%s\n' "$@" >"$ARGV"
  exit "${CREATE_EXIT:-0}" ;;
'port '*) printf '0.0.0.0:12345\n' ;;
'exec '*) exit 0 ;;
*) exit 90 ;;
esac
SH
chmod +x "$workspace/runtime" "$workspace/bin/curl"
export TRACE="$workspace/trace" ARGV="$workspace/argv"
for runtime in podman docker; do
  ln -s "$workspace/runtime" "$workspace/bin/$runtime"
  for status in 0 42; do
    : >"$TRACE"
    actual=0
    PATH="$workspace/bin" CREATE_EXIT=$status BZR_BZ_VERSION=bz52 \
      BZR_FUNC_CONTAINER=init-fixture BZR_FUNC_PORT=12345 \
      BZR_FUNC_IMAGE=fixture-image /bin/bash "$runner/setup-bugzilla.sh" start \
      >"$workspace/out" 2>"$workspace/err" || actual=$?
    if [[ $actual != "$status" ]]; then
      cat "$workspace/out" "$workspace/err" >&2
      echo "$runtime: expected $status, got $actual" >&2
      exit 1
    fi
    grep -qx -- --init "$ARGV"
    grep -qx -- fixture-image "$ARGV"
    if [[ $status == 42 ]] && grep -q '^port ' "$TRACE"; then
      echo 'failed creation reached health probing' >&2
      exit 1
    fi
  done
  unlink "$workspace/bin/$runtime"
done
printf 'Functional container init checks passed (two runtimes, success and failure).\n'

```

Add `bash "$ROOT/tools/functional-container-init-tests.sh"` at the end of
 tools/functional-runtime-env-tests.sh. Change only container creation to:

```bash
    $CONTAINER_RT run -d \
        --init \
        --name "$CONTAINER_NAME" \
        -p "$port_publish" \
        "$IMAGE_NAME"
```

Run bash tools/functional-runtime-env-tests.sh: expect existing cases and four
new cases green. Run shellcheck -s bash on the three edited/new scripts and
shfmt -d -i 2 tools/functional-container-init-tests.sh: expect no diagnostics.
Remove --init temporarily, observe the focused failure again, then restore.

## Task 2: Document and prove the matrix

Files: tests/functional/README.md. Interface: existing manual reset/start and
make functional-test-all; no new public settings or compatibility path.
Verification: Mode: task-test-not-applicable. Explain the runtime-owned init and
reset requirement; no executable consumer reads this human-facing prose.
Add after the manual-steps code block:

> Newly created containers use the runtime's init process so Apache workers
> can recycle after large requests. Recreate an existing container with
> `tests/functional/setup-bugzilla.sh reset` to receive this behavior. Podman
> needs its container-init binary installed in the runtime host or VM.

Build fresh bz50/bz52/bz53 images sequentially under private unique tags.
Use an external shim mapping the exact default image names to those tags;
retain original argv otherwise and record image IDs. Run original make
functional-test-all with the checkout release binary, unchanged phase scripts,
and only this task's containers. Record start/end guest kernel OOM counters;
collect per-container cgroup memory.peak/memory.events, process PPIDs, and Apache
SizeLimit logs during the run before existing teardown removes containers.
Expect suite exit0, no new guest/container OOM kills, Apache non-PID1, workers
parented by Apache and observed after-request recycling. Preserve raw evidence
privately. If limits are still exceeded or requests fail, return evidence to
the operator without changing worker/scheduling settings or retrying transfers.
Clean only this task's observer/shim processes and private validation artifacts.

Run make setup, make check-commit and make lint before committing. Review the
complete diff, run required design/branch/scope reviews through quest, then
push/open the PR and await CI; hand off without merge. Any incomplete functional
success criterion blocks completion and goes back to the operator.

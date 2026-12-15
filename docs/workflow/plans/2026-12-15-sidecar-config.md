# Separate the host config from the pybz exchange

Protect the stock and RHBZ host config from sidecar writes (#1249).
One comparison library helper creates sibling directories. Existing runners own
the root lifetime and the existing sidecar start function binds only the work child.
The stack is Bash, the bzr binary and the python-bugzilla container.

Expected implementation size: 85–160 changed lines (M) — shared setup, two runners and fixtures

## Global Constraints

Use the existing Bash harness on macOS and Linux, Docker or Podman, and Rust 1.89.0.
Keep umask 077, ADR 0044's writable /work layout and the #995 BZR_CONFIG isolation.
Use only existing dependencies.

## File map

Under tests/functional, move the duplicated XDG and exchange setup in run-compare.sh
and run-rhbz-compare.sh to compare-lib.sh (success 1). Runners keep cleanup (3).
Use pybz/container-tests.sh to exercise the same layout against the sidecar (2, 3).
Update tools/compare-config-isolation-tests.sh at the repository root to follow XDG
(1, 3). Correct tests/functional/README.md. Remove the old shared XDG assignment.

## Task 1 — Isolate the host config in both comparison paths

### Interfaces

Add comparison_directories ROOT in compare-lib.sh. It initializes FUNC_CONFIG_DIR,
COMPARE_EXCHANGE_DIR and XDG_CONFIG_HOME. Preserve pybz_sidecar_start RUNTIME DONOR,
resource_init and the existing CLI config precedence. No other tasks depend on it.

### Verification

- Mode: focused-test — Both runners, real host config and cleanup. Run
  `BZR_BIN="$PWD/target/debug/bzr" bash tools/compare-config-isolation-tests.sh`
  after make setup. Expect the shared-directory assertion to fail first, then both
  config checks and the RHBZ cleanup status checks to pass.
- Mode: focused-test — Real mount and failed staging cleanup. Run
  `bash tests/functional/pybz/container-tests.sh` with Docker or Podman running.
  Expect the host marker to be visible on the old layout, then absence and read/write
  checks to pass. The existing staging failure test must leave no root.
- Mode: task-test-not-applicable — README guidance has no executable consumer.

### Steps

1. In the tools fixture before the existing config existence assertion add

   ```bash
   if [[ $XDG_CONFIG_HOME == "$FUNC_CONFIG_DIR" || $XDG_CONFIG_HOME == "$FUNC_CONFIG_DIR/"* ]]; then
       echo 'host config is inside the sidecar mount' >&2
       exit 1
   fi
   ```

   Replace FUNC_CONFIG_DIR with XDG_CONFIG_HOME in the config assertions, backup
   and explicit config paths only. Keep the executable check on FUNC_CONFIG_DIR.
   Run the host command and confirm red.
   Also exercise RHBZ staging failure in the same tools fixture. Append these
   functions to the lib.sh fixture before its LIB delimiter. Keep the temporary
   root inside the fixture so the parent can clean it after a failing assertion.

   ```bash
   if [[ ${FIXTURE_STAGE_FAILURE:-0} == 1 ]]; then
       mktemp() {
           if [[ $* == '-d /tmp/bzr-rhbz-compare-config.XXXXXX' ]]; then
               mkdir "$FIXTURE_CAPTURE_DIR/staging"
               printf '%s\n' "$FIXTURE_CAPTURE_DIR/staging"
           else
               command mktemp "$@"
           fi
       }
       cp() {
           if [[ $1 == */python-bugzilla-adapter.py && $2 == "$COMPARE_EXCHANGE_DIR/" ]]; then
               return 42
           fi
           command cp "$@"
       }
   fi
   ```

   Before the first entry loop, test the setup error independently. Run the host
   command again with this test. Expect a leftover root until the trap moves.

   ```bash
   status=0
   PATH="$FIXTURES/bin" FIXTURE_STAGE_FAILURE=1 BZR_COMPARE_BIN="$BZR_BIN" \
     BZR_BZ_VERSION=rhbz bash "$RUNNER/run-rhbz-compare.sh" || status=$?
   [[ $status == 42 && ! -e $FIXTURE_CAPTURE_DIR/staging ]] || {
     echo 'RHBZ adapter staging failure lost its status or left the root behind' >&2
     exit 1
   }
   ```
2. In run_container_fixture, after installing the trap, initially mirror the old
   runner with `export XDG_CONFIG_HOME="$FUNC_CONFIG_DIR"`. Before startup seed

   ```bash
   mkdir -p "$XDG_CONFIG_HOME/bzr"
   printf 'host-only\n' >"$XDG_CONFIG_HOME/bzr/config.toml"
   printf 'from-host\n' >"$config_dir/input"
   ```

   Replace the proof write with the following, retaining the proof readback.
   Run the sidecar command and confirm red.

   ```bash
   "$runtime" exec "$sidecar" sh -ec '
       test ! -e /work/bzr/config.toml
       test ! -e /work/host
       test "$(cat /work/input)" = from-host
       printf %s exchange-proof > /work/proof'
   assert_equals host-only "$(<"$XDG_CONFIG_HOME/bzr/config.toml")" "host config"
   ```
3. Add the shared setup in compare-lib.sh.

   ```bash
   comparison_directories() {
       FUNC_CONFIG_DIR="$1/work"
       COMPARE_EXCHANGE_DIR="$FUNC_CONFIG_DIR/compare"
       export XDG_CONFIG_HOME="$1/host"
       unset BZR_CONFIG
       mkdir -p "$XDG_CONFIG_HOME" "$COMPARE_EXCHANGE_DIR"
   }
   ```

   In both runners keep the existing mktemp call but assign to COMPARE_ROOT.
   Install `trap cleanup EXIT` immediately after it (move the RHBZ cleanup definition
   ahead of allocation). Replace exchange assignment, mkdir and the old XDG and
   BZR_CONFIG lines with `comparison_directories "$COMPARE_ROOT"` right after the trap.
   Change the cleanup target to COMPARE_ROOT in both runners and the tools fixture's
   removal failure injection. Preserve status handling.
4. In run_container_fixture add `local fixture_root`, replace allocation and temporary
   XDG setup with

   ```bash
   fixture_root=$(mktemp -d)
   trap 'cleanup_container_fixture "$runtime" "$donor" "$fixture_root"' EXIT
   comparison_directories "$fixture_root"
   config_dir="$FUNC_CONFIG_DIR"
   ```

   Retain BZ_VERSION=bz50. Keep collision_error under fixture_root. Retarget the
   failed cp in run_adapter_staging_cleanup_fixture to
   `"$residue/work/compare/python-bugzilla-adapter.py"`.
   Replace the obsolete README sharing claim with “Stock and RHBZ comparison
   runners mount only the exchange at /work. Host bzr configuration stays in a
   separate private directory.”
5. Run both focused commands. Review the diff and run `make lint`, `make test`
   and `make functional-test` in sequence. Expect exit zero and no test failures.
   Commit the single fix after checking the three success criteria. Revert the fix
   as a unit if rollback is needed.

# Confirm comparison proxy startup (#1289)

Goal — wait for this launch to bind its requested port.
Architecture — the shared Bash launcher checks the staged Python proxy's fresh log.
It retains the sidecar socket and PID checks.

Expected implementation size: 35–65 changed lines (M) — launcher condition plus fake runtime and launch cases

## Global Constraints

Keep Bash 3.2 support, Docker and Podman, and ADR 0050's private mount and sidecar probes.

## File map and interfaces

- `tests/functional/compare-lib.sh` keeps `pybz_proxy_start kind port [cert_dir]`.
  Replace the socket-only entry to PID confirmation. The returned path and callers
  in `compare/06-auth-config-tls.sh` stay unchanged.
- `tests/functional/pybz/container-tests.sh` extends `run_namespace_proxy_helper_fixture()`.
  Its fake runtime receives kind at argument 7 and port at 9.

## Task 1 — gate both launches

### Verification

- Mode: focused-test. The namespace fixture must reject a live, reachable proxy
  with stale or incorrect evidence and wait for delayed evidence. Expect early
  success on the old code. Run `bash tests/functional/pybz/container-tests.sh`
  before and after, expecting exit zero after the fix with Docker running.

1. In the fixture, replace the one-line sleep stub and simulate a delayed bind.

   ```bash
   local signal=ready retries=0
   sleep() {
       if [[ $1 != 1 ]]; then
           /bin/sleep "$1"
           return
       fi
       retries=$((retries + 1))
       if [[ $signal == delayed ]]; then
           printf 'BZR_PROXY_READY 18080\n' >"$COMPARE_EXCHANGE_DIR/redhat.proxy.log"
       fi
   }
   ```

2. Replace the fake start's error write with these cases. Change the empty log
   assertion to expect `BZR_PROXY_READY 18080`.

   ```bash
   local evidence="$COMPARE_EXCHANGE_DIR/$7.proxy.log"
   case "$signal" in
   ready) printf 'BZR_PROXY_READY %s\n' "$9" >"$evidence" ;;
   wrong) printf 'BZR_PROXY_READY 1844\n' >"$evidence" ;;
   busy) printf 'OSError: Address already in use\n' >"$evidence" ;;
   esac
   ```

3. After stopping TLS and before invalid-input cases, add these calls. Set
   `signal=busy` for the existing port-unavailable failure. Run the red test.

   ```bash
   signal=delayed
   FAKE_PROXY_ALIVE=1
   printf 'BZR_PROXY_READY 18080\n' >"$COMPARE_EXCHANGE_DIR/redhat.proxy.log"
   pybz_proxy_start redhat 18080 >/dev/null
   assert_equals 1 "$retries" "delayed launch retries"
   pybz_proxy_stop redhat

   signal=wrong
   retries=0
   FAKE_PROXY_ALIVE=1
   reject_proxy_call 'wrong port accepted' pybz_proxy_start tls 18443 tls-fixture
   assert_equals 30 "$retries" "wrong port retries"
   assert_equals 0 "$FAKE_PROXY_ALIVE" "wrong port cleanup"
   [[ ! -e $COMPARE_EXCHANGE_DIR/tls.proxy.pid ]]
   signal=ready
   FAKE_PROXY_ALIVE=1
   FAKE_PROXY_READY=0
   reject_proxy_call "failed socket probe accepted" pybz_proxy_start redhat 18080
   assert_equals 0 "$FAKE_PROXY_ALIVE" "failed probe cleanup"
   FAKE_PROXY_READY=1
   ```

4. In the launcher declare `local attempt=0 ready_line`. Prefix the socket
   condition inside the retry loop with the complete-line and decimal checks.

   ```bash
   if IFS= read -r ready_line <"$log" &&
       [[ $ready_line == "BZR_PROXY_READY $((10#$port))" ]] &&
       "$PYBZ_RUNTIME" exec "$sidecar" python -c \
   ```

5. Run the green test, `make lint`, `make test`, `make functional-test`,
   `make functional-compare` (includes phase 06) and `make functional-compare-rhbz`
   (separate core coverage). Require zero exits. Keep fixture traps and sidecar
   cleanup intact. Commit both scripts together so reverting restores the pair.

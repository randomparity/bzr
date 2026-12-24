# Plan: comparison sidecar file ownership

Goal: sidecar files on the host belong to the caller, per the
[design](../specs/2026-12-24-sidecar-file-ownership-1456-design.md).
Architecture: one ownership check in `pybz_sidecar_start`; two `exec` calls name root.
Stack: Bash.

Expected implementation size: 70–110 changed lines (S) — about 25 in the library, 60 in checks, 10 in the README

## Global Constraints

Bash 3.2 syntax. No new dependency, mount or mode change. `make lint` passes with CI's shellcheck.

## Task 1: Run the sidecar as the caller when container root is someone else

Files: `tests/functional/compare-lib.sh`, `tests/functional/compare/06-auth-config-tls.sh`,
`tests/functional/pybz/container-tests.sh`, `tools/functional-reclaim-tests.sh`,
`tests/functional/README.md`.

Interfaces: `pybz_sidecar_start <runtime> <container>` keeps its signature and return codes.

Verification:

- User selection and start failures — Mode: focused-test. `bash tools/functional-reclaim-tests.sh`.
  Red: `foreign-owned files did not select the calling user`. Green: `Functional reclaim checks passed.`
- Real ownership — Mode: focused-test. `bash tests/functional/pybz/container-tests.sh` with podman
  hidden from `PATH`. Red: `auth-login.output.json: Permission denied`. Green: exit 0.
- Root for `/etc` — Mode: focused-test. The same script installs the alias in the real sidecar;
  red without `--user 0`: `/etc/hosts: Permission denied`. `make functional-compare` on Docker
  covers the `bugzillarc` command.
- README — Mode: task-test-not-applicable. It is prose that no program reads.

Steps:

1. In `functional-reclaim-tests.sh`, teach the fake runtime `run --rm`: fail if
   `$STATE/probe-fails` exists, do nothing if `$STATE/probe-unshared` exists, link the file to
   `/etc/passwd` (owned by root) if `$STATE/foreign-root` exists, otherwise create it. Assert no
   `--user` for a caller-owned file, `--user <uid>:<gid> --env HOME=/tmp` for a foreign one, a
   removed file, and a refused start without a sidecar for both failures. Skip the foreign case
   when the checks themselves run as root. Limit the existing one-mount assertion to `run -d`
   and keep its count at 1. Run it and see it fail.
2. In `pybz_sidecar_start`, after the stale sidecar is removed:

   ```bash
   local options=(--volume "${FUNC_CONFIG_DIR}:/work:Z")
   local owner_probe="$FUNC_CONFIG_DIR/.sidecar-owner"
   if ! "$runtime" run --rm --network none "${options[@]}" "$image" \
       touch /work/.sidecar-owner || [[ ! -e $owner_probe ]]; then
       printf 'pybz_sidecar_start: a container could not create a file in %s\n' \
           "$FUNC_CONFIG_DIR" >&2
       return 1
   fi
   if [[ ! -O $owner_probe ]]; then
       options+=(--user "$(id -u):$(id -g)" --env HOME=/tmp)
   fi
   rm -f "$owner_probe" || return 1
   ```

   Pass `"${options[@]}"` to `run -d` in place of its `--volume`.
3. Add `--user 0` to the `exec` calls in `pybz_redhat_alias_install` and `r11_bugzillarc_control`.
   Match the new argument order in the fake runtime of `run_namespace_proxy_helper_fixture`.
4. In `container-tests.sh`, limit the unstartable command to `run -d`, install the alias in the
   real sidecar, and fail if `find "$FUNC_CONFIG_DIR" ! -user "$(id -u)"` prints anything.
5. Update the README. Run the focused checks, then `make lint`, both scripts on both runtimes,
   and `make functional-test`. `run-compare.sh` ignores a failed removal of its directories, so
   after each comparison also check that no new one is left. Commit.

Rollback: revert the commit; there is no persistent state.

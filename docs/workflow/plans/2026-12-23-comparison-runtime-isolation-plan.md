# Comparison runtime/config isolation implementation plan

Goal: make stock and RHBZ comparison fixtures work with normal macOS Podman lookup
and physically reachable exchange paths while keeping caller and host CLI config private.
Architecture: directory setup owns explicit physical paths; the shared CLI invocation
boundary scopes comparison config to host CLI children. Runtime children inherit the
operator environment. Tech stack: Bash, existing Rust CLI integration wrapper, Python
artifact staging and existing Podman/Docker fixtures; no new dependencies.

Expected implementation size: 260–380 changed lines (M) — six shell files including fixture acquisition, cleanup status, partial-staging and read-only proofs

## Global Constraints

- Rust/Cargo 1.89.0 stays pinned; no dependency or toolchain changes.
- Shell code remains compatible with macOS Bash 3.2 and Linux Bash.
- Preserve existing explicit `--config` precedence and non-comparison CLI behavior.
- Preserve ADR 0158's sibling config/work layout and existing `/work` mount.
- Preserve ADR 0246's image identity, sidecar ownership and cleanup behavior.
- No new user environment setting or global Podman configuration changes.

- Stage only lib.sh, container-env.sh, test-ids.sh, tls-proxy.py and
  redhat-shape-proxy.py for the read-only fixture source mount.

The range includes the approved test-only ownership and status correction in
container-tests.sh; the fixed M250 design denominator remains unchanged.

## File map

| Path | Current owner | Intended change |
| --- | --- | --- |
| `tests/functional/lib.sh` | Host CLI launch/capture | Initialize internal path, scope env at both launch sites |
| `tests/functional/compare-lib.sh` | Comparison directory/sidecar setup | Physical paths, explicit host config, no global config mutation |
| `tests/functional/run-compare.sh` | Stock orchestration/cleanup | Remove comparison-only snapshot/restoration paths |
| `tests/functional/run-rhbz-compare.sh` | RHBZ orchestration/cleanup | Consume shared physical directory setup |
| `tests/functional/compare/06-auth-config-tls.sh` | Auth fixture | Address explicit host config directory |
| `tests/functional/pybz/container-tests.sh` | Real sidecar fixtures | Remove workaround; stage five public source assets, test physical paths/mounts/cleanup |
| `tools/compare-config-isolation-tests.sh` | Both real-runner regression | Runtime/config sentinels, both launch paths, physical roots/spaces |

No files move. Remove the stock runner's obsolete FUNC_*_ORIG snapshot and
with_runtime_environment wrappers only there. Ordinary functional runner restoration
remains because that runner still globally isolates its own configuration.

## Task 1 — Preserve runtime lookup while isolating CLI configuration

This is one verifiable task because directory setup, host launch and both callers
share the config boundary; splitting them would leave a broken comparison runner.

### Interfaces

- Existing `comparison_directories ROOT`: sets FUNC_CONFIG_DIR and
  COMPARE_EXCHANGE_DIR; now also sets initialized BZR_HOST_CONFIG_DIR. Takes the
  same owned temporary root and returns nonzero on creation/resolution failure.
- New internal `_invoke_bzr [ARGS...]`: subshell wrapper around BZR_BIN, preserving
  command exit status and writing existing stdout/stderr streams.
- Existing `run_bzr [ARGS...]` and `run_bzr_raw [ARGS...]`: signatures, capture
  semantics and handled command errors unchanged.
- Existing `with_runtime_environment COMMAND [ARGS...]`: unchanged for ordinary
  functional runners and SQL helpers; comparison setup unsets FUNC_HOME_ORIG_SET and FUNC_XDG_ORIG_SET
  so inherited ordinary-runner snapshots cannot select restoration.

### Verification

- **CLI isolation and precedence — Mode: focused-test.** Extend
  `tools/compare-config-isolation-tests.sh` and its existing
  `comparison_runners_isolate_inherited_config` integration case. Use caller
  BZR_CONFIG/XDG sentinels, JSON and raw host invocations, explicit --config and
  both real entrypoints. Red: caller config is touched or private host config
  is absent. Green: `make test-one T=comparison_runners_isolate_inherited_config`.
- **Runtime lookup and cleanup — Mode: focused-test.** Extend the same runner
  fixture's sidecar-start/runtime and lifecycle stubs to require the original
  unset/empty/value HOME/XDG/BZR_CONFIG state and preserve failure cleanup cases.
  Red: current global XDG mutation reaches sidecar startup. Green: same focused
  command. This checks Python artifact staging's runtime children as well.
- **Physical paths and mount boundary — Mode: focused-test.** Extend
  `tests/functional/pybz/container-tests.sh` and the real-entrypoint fixture with
  a symlinked root containing spaces; assert physical host/work/exchange paths,
  mount bytes and hidden host config. Red: a logical or relative mount path
  remains. Green: `bash tests/functional/pybz/container-tests.sh` plus the focused
  integration command. Requires normal Podman and its existing share.
- **Non-comparison behavior — Mode: focused-test.** Source real lib.sh with an
  inherited comparison-path sentinel, call both launch functions against a
  synthetic executable and assert inherited XDG/BZR_CONFIG remains unchanged.
  Red: ambient path selects isolation. Green: the focused integration command.
- **Design explanation — Mode: task-test-not-applicable.** The spec/plan are
  human-readable design records, with no executable prose consumer. Review their
  consistency and links; do not add text snapshots.

- **Fixture source mount and cleanup — Mode: focused-test.** Extend existing
  container-tests.sh fixtures to use an explicit staged source path, assert the
  five-file allowlist, read-only behavior and root removal; inject copy failure
  before any runtime operation. Red: current real macOS run exits125 because its
  source checkout is unshared. Green: `bash tests/functional/pybz/container-tests.sh`
  from the Mac checkout and the exact committed Linux guest checkout.

### Steps

1. Extend the real-runner fixture before changing production scripts. Keep its real
   binary and existing cleanup failure scenarios. Replace the stub's assumption
   that XDG_CONFIG_HOME names the private config with BZR_HOST_CONFIG_DIR. Add raw
   `config show` alongside JSON. Add a runtime sentinel function used by sidecar
   startup and external runtime stubs; compare unset, empty and explicit values
   without printing caller values on failure. A mismatch exits nonzero.
2. Make the fixture's temporary comparison root a physical directory addressed via
   a symlink whose path contains spaces. Its mktemp shim must create only owned
   fixture roots; assert directory variables equal `cd ROOT && pwd -P` suffixes.
   Keep existing failure injection for staging, sidecar refusal and cleanup.
3. Add a non-comparison launch fixture that sources lib.sh after exporting a bogus
   BZR_HOST_CONFIG_DIR. A synthetic executable prints the supplied JSON marker and
   the effective XDG_CONFIG_HOME/BZR_CONFIG values, and both launch functions must
   retain the caller environment. The source initialization must defeat the bogus
   inherited selector. Run focused tests and retain the expected red failure.
4. Unset and initialize BZR_HOST_CONFIG_DIR to empty next to lib.sh's command state,
   removing its inherited export attribute. Add this
   complete internal helper and use `_invoke_bzr --json "$@"` and
   `_invoke_bzr "$@"` at the existing two host binary call sites:

   ```bash
   _invoke_bzr() (
       if [[ -n $BZR_HOST_CONFIG_DIR ]]; then
           export XDG_CONFIG_HOME="$BZR_HOST_CONFIG_DIR"
           unset BZR_CONFIG
       fi
       "$BZR_BIN" "$@"
   )
   ```

   Keep existing capture redirections and status handling outside the helper.
5. Replace comparison_directories with this complete implementation:

   ```bash
   comparison_directories() {
       local root
       mkdir -p "$1/host" "$1/work/compare" || return 1
       root=$(cd "$1" && pwd -P) || return 1
       BZR_HOST_CONFIG_DIR="$root/host"
       FUNC_CONFIG_DIR="$root/work"
       COMPARE_EXCHANGE_DIR="$FUNC_CONFIG_DIR/compare"
       unset FUNC_HOME_ORIG_SET FUNC_XDG_ORIG_SET
   }
   ```

   Host root ownership and umask remain the entrypoints' responsibilities. Retain
   the existing work mount in pybz_sidecar_start without changing its contents.
6. Remove FUNC_HOME_ORIG/FUNC_XDG_ORIG and their SET snapshots from run-compare.sh.
   In reclaim_bugzilla call pybz_sidecar_running and setup-bugzilla.sh directly,
   preserving arguments, KEEP logic, error propagation and early EXIT trap.
   RHBZ uses the same setup and retains its ownership/cleanup behavior. Set the
   cached-token fixture's config_file to `$BZR_HOST_CONFIG_DIR/bzr/config.toml`.
   After the _pair_stage branches join, assign `_pair_stage=$(cd "$_pair_stage" && pwd -P)`;
   preserve _compare_private_stage and matrix cleanup ownership. Test a symlinked
   stage with spaces and the default macOS binary requiring the Linux build.
7. Remove prepare_container_directories' function-local XDG_CONFIG_HOME/BZR_CONFIG
   workaround; set fixture_host_dir from BZR_HOST_CONFIG_DIR. Also change the auth
   fixture mkdir and check_host_login_fixture host_config to BZR_HOST_CONFIG_DIR.
   Verify unset XDG and a disposable caller sentinel. Match adapter-staging failure
   injection against COMPARE_EXCHANGE_DIR, assert injected status42 and a marker.
   Test SQL through its runtime stub with stale exported snapshot selectors. Keep its original
   runtime-environment assertions and extend them to physical roots/spaces.
   Existing container mount fixture must still prove private host config absent
   and bidirectional work bytes present.
8. In run_container_fixture, allocate with
   `fixture_root=$(mktemp -d /tmp/bzr-pybz-fixture.XXXXXX)`. Install its existing
   root-only cleanup trap immediately: donor_owned and sidecar_owned start false.
   Extend cleanup_container_fixture with explicit donor/sidecar ownership and
   incoming status arguments. When both ownership flags are false, make zero runtime
   calls; remove only the owned root. Guard owned removals and root removal so every
   applicable cleanup is attempted; verify root absence. Return the original failure
   when nonzero, otherwise fail on cleanup error. Keep production helpers unchanged.
   Refuse an existing donor instead of deleting by matching name; arm its creation
   only after that refusal check. Set sidecar ownership from a successful start or
   PYBZ_RUNTIME's failed-create signal after collision refusal. Keep that flag through
   the intentional collision test, independently of its PYBZ_RUNTIME reset. Give
   run_failed_sidecar_start_fixture a local EXIT cleanup gated by its own acquisition
   signal, preserving status on error. Resolve the root into a separate variable
   before replacing fixture_root,
   so a resolution failure retains the original path for cleanup. Before the
   runtime image calls, stage the fixed public assets:

   ```bash
   fixture_source_dir="$fixture_root/fixture sources"
   mkdir "$fixture_source_dir" || return
   for file in lib.sh container-env.sh test-ids.sh tls-proxy.py redhat-shape-proxy.py; do
       cp "$PYBZ_DIR/../$file" "$fixture_source_dir/$file" || return
       chmod 600 "$fixture_source_dir/$file" || return
   done
   ```

   Change only the existing formatter signature to
   `pybz_fixture_source_volume RUNTIME SOURCE_DIR`, with this complete body:

   ```bash
   local runtime="$1"
   local volume="$2:/work:ro"
   if [[ $runtime == podman ]]; then
       volume+=',z'
   fi
   printf '%s\n' "$volume"
   ```

   Pass the explicit staged path at both real calls; use a path with spaces in
   formatter fixtures. Before sourcing /work/lib.sh, the real Linux child checks
   exactly the five allowed regular files and that a write under /work fails.
   Add a synthetic stage-copy failure fixture: use an owned known temporary root,
   mock only the runtime boundary and cp of the second staged asset, after asserting
   lib.sh exists with mode0600. Inject status42 and a marker outside that root;
   assert status42, marker, removed root and zero runtime calls. Add cleanup cases
   for no ownership, owned resources, failed owned removal and failed root removal,
   proving root cleanup still runs and primary42 survives while an otherwise clean
   status becomes failure. Prove foreign collision refusal never acquires ownership,
   and an already-owned sidecar stays owned through the intentional reset.
   This runs without real resources and prevents a later runtime error masking
   an ineffective injection. Keep existing image identity and root cleanup owners.
9. Run the focused integration command and shell syntax/lint on the seven touched
   files. Expect exit zero and the integration test passing. Deliberately restore
   the old global XDG mutation, confirm focused failure, then restore the fix.
   Deliberately restore a logical directory path, confirm physical-path failure,
   then restore the fix. Retain first-red and green evidence privately.
10. Run `make check-commit`, `make lint`, `make skills-test` sequentially. Expect no
   warnings, all unit/integration tests passing and all shell/skill guards green.
   Commit this logical change only after those pass.
11. On the exact committed candidate run the sidecar fixture, functional matrix,
    stock comparison (BZR_COMPARE_BIN unset) and RHBZ comparison using normal macOS
    Podman, checkout-private server images/containers, the unchanged shared
    digest-tagged sidecar image, and the tested binary. Record commit/binary identity and results. Verify
    Linux through the separately authorized guest checkout and retain its exact results;
    do not change runtime connection or path defaults to bypass this requirement.

### Acceptance and cleanup

The observed runtime environment remains the caller's across both entrypoints,
startup, Python artifact staging, phase runtime calls and cleanup. The host CLI
uses its sibling config only inside its invocation, including raw output. Explicit
--config still overrides the sibling location. Host config is absent from the
sidecar mount, and physical paths handle symlink parents and spaces. Ordinary
functional launches ignore inherited comparison selectors. Existing resource
lifetime and cleanup status remain tested. Remove only fixture-owned resources.

Archive the complete reviewed plan under owner-only `.agent/sdd/`, then remove this
new public plan after Forge before branch review. Check that no repository links
point to it. Coordinate the latest base with the campaign root before final branch
review or push. Independent design/scope/branch reviews and green CI remain required;
no merge is authorized.

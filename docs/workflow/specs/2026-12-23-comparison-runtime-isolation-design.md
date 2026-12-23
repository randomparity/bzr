# Keep comparison runtime configuration and exchange paths usable

## Problem

Issue [#1447](https://github.com/randomparity/bzr/issues/1447) reports that macOS
Podman loses its connection after `comparison_directories` replaces
`XDG_CONFIG_HOME`. The sidecar subsequently sees a logical `/tmp` pathname whose
physical `/private/tmp` location is the directory shared with the guest.
At `17143fb5`, the stock runner restores the runtime environment only during some
cleanup operations; the RHBZ runner does not restore it. The container fixture
uses function-local environment variables to avoid the production failure.

## Scope and outcome

Both comparison entrypoints must use the operator's normal runtime configuration
through startup, phases and cleanup. Host CLI invocations must use a private
comparison config, honoring explicit `--config` precedence and leaving inherited
configuration untouched. Resolve the physical exchange location before mounting
it, including when a parent is a symlink or a pathname contains spaces.

The change extends the existing CLI invocation boundary in `lib.sh`; it does not
introduce an operator setting. `compare-lib.sh` continues to own directory setup.
Both entrypoints and their direct fixtures migrate to that ownership.
[ADR 0158](../../adr/0158-sidecar-config-boundary.md) and
[ADR 0246](../../adr/0246-comparison-resource-lifetime.md)
remain authoritative: private host config is a sibling of the writable work tree,
the existing work tree alone is mounted, and checkout-private resource lifetime
and cleanup do not change. No new architecture or ADR is needed.

Excluded: logging (#1448), production CLI config behavior, broader mounts, global
Podman configuration, or replacement of another checkout's resources.

The operator also approved “Include the fixture mount fix in #1447” after the
first macOS fixture run showed that its checkout path is outside the guest share.
The full fixture suite is required by `make functional-compare-all`.

## Global Constraints

- Rust/Cargo 1.89.0 stays pinned; no dependency or toolchain changes.
- Shell code remains compatible with macOS Bash 3.2 and Linux Bash.
- Preserve existing explicit `--config` precedence and non-comparison CLI behavior.
- Preserve ADR 0158's sibling config/work layout and existing `/work` mount.
- Preserve ADR 0246's image identity, sidecar ownership and cleanup behavior.
- No new user environment setting or global Podman configuration changes.

- Stage only lib.sh, container-env.sh, test-ids.sh, tls-proxy.py and
  redhat-shape-proxy.py for the read-only fixture source mount.

## Design

Unset and initialize internal `BZR_HOST_CONFIG_DIR` to empty when `lib.sh` is sourced,
so inherited variables cannot select comparison behavior for ordinary functional
runs. A shared `_invoke_bzr` subshell executes the host binary. If the initialized
path has been explicitly populated by `comparison_directories`, that subshell
sets `XDG_CONFIG_HOME` to it and unsets `BZR_CONFIG`. Otherwise it inherits the
existing environment. Both `run_bzr` and `run_bzr_raw` use this helper; their
capture, exit-status and envelope behavior stays intact.

`comparison_directories ROOT` creates `ROOT/host` and `ROOT/work/compare`, resolves
`ROOT` through `cd` and `pwd -P`, and stores physical absolute paths. It assigns
`BZR_HOST_CONFIG_DIR`, `FUNC_CONFIG_DIR` and `COMPARE_EXCHANGE_DIR` without changing
parent `HOME`, `XDG_CONFIG_HOME` or `BZR_CONFIG`. Setup fails before sidecar
ownership on a directory creation or resolution error. Existing callers supply
an owned private root created with umask 077. Comparison setup clears the legacy
ordinary-runner snapshot selector so inherited snapshot variables cannot redirect SQL.

The stock runner removes its now-unnecessary environment snapshot and runtime
restoration wrappers. Runtime commands, Python artifact staging and cleanup then
inherit the operator's environment directly. Resolve `_pair_stage` physically after
its selection branches join, including a matrix-provided stage; retain its existing
cleanup owner. Its early EXIT trap, foreign-sidecar
check and ownership order stay unchanged. RHBZ adopts the same directory setup.
The auth comparison's cached-token fixture and its container-test directory setup
and checks use the explicit host config path. Staging-failure injection compares
the physical destination and proves its distinct injected failure. Neither runner exports the internal path as a user setting.

The real-runner regression fixture verifies isolated config writes, explicit
config override, both JSON/raw launch paths, original runtime environment at
startup and cleanup, symlinked roots with spaces, and preserved failure cleanup.
The sidecar fixture removes its function-local workaround and checks the same
normal setup plus mounted exchange bytes and hidden host config.

## Comparison-fixture source mounting

The existing fixture source bind points at the checkout under `/Volumes`, which
this macOS guest does not share. `run_container_fixture` owns a private root created
with `/tmp/bzr-pybz-fixture.XXXXXX`, resolves it physically and installs cleanup
before resolution or copying. It stages the five allowed files in a sibling
`fixture sources` directory, outside the host config and the writable exchange.
The existing volume formatter takes this explicit owned source directory as its
second argument and preserves `/work:ro` plus Podman's existing `z` label option.
Its two real callers and formatter fixtures migrate together. No runtime settings,
guest shares or production sidecar mount change.

Copy only the five literal asset names from the trusted checkout, with mode0600.
A failed directory creation or copy returns before a runtime container is started;
root cleanup is armed immediately with donor and sidecar ownership false. Cleanup
makes zero runtime calls until fixture acquisition. Create the donor using the
runtime's atomic name refusal, validate its returned ID, then acquire that ID before
starting it. Start and cleanup use the acquired ID, so a failed creation cannot grant
ownership of an existing name and a failed start still cleans up the created donor.
A small receipt helper owns ID validation; lookup errors are not evidence of absence.
Controlled collision, invalid-receipt and failed-start checks preserve the original
status, remove the owned root and prove zero unacquired donor removals. D271 approved
“Use the returned ID and verify both fixtures”; rerun the full macOS and Linux fixtures.
Sidecar ownership follows the existing PYBZ_RUNTIME
acquisition signal after collision refusal, including a failed create. Retain the
fixture-owned sidecar flag through the intentional collision test, independently
of its temporary PYBZ_RUNTIME reset. The failed-start helper cleans up only the
sidecar its own invocation acquired. Guard owned cleanup operations so a removal
failure does not prevent another cleanup or root removal. Preserve the incoming
failure status; a cleanup error fails a previously clean fixture. The Linux fixture verifies the exact
five regular files and rejects a write through the read-only mount. After cleanup,
the fixture checks its root is absent. Preserve an existing failure status; a
residual root turns a successful fixture into failure. A synthetic failure on the second asset copy proves mode0600 partial staging,
its specific status, zero runtime calls and root removal. Synthetic cleanup cases
prove ownership gating and failure precedence.

Verify the corrected fixture directly from the Mac checkout and from an exact
committed Linux guest checkout. Retain the original macOS limitation as evidence,
and verify owned checkout/root cleanup. This narrows the existing read-only
fixture input; ADR0158's private config and writable work boundary remains intact.

## Fresh auth request files

The full macOS stock comparison exposed a second shared-filesystem boundary:
a removed auth request pathname reused by the host can remain absent to the guest.
A reduced probe reproduced a guest `FileNotFoundError` while the host could read valid
JSON at that path. Twenty fresh-name macOS inputs and twenty reused-name Linux inputs
passed. This establishes the observed pathname-visibility difference without claiming
a specific filesystem cache mechanism.

The operator approved “Use unique input files and verify both platforms” (D270).
Keep the existing auth helper, request contents, adapter interface and mount. Only
`compare/06-auth-config-tls.sh` and `pybz/container-tests.sh` change code for this
correction. `r11_write_auth_request` creates a fresh private file for each call with
`mktemp` under the existing exchange directory. Its operation-specific name prefix
allows the cached-login control to reject a leftover login request. A successful
writer transfers that one path to `r11_auth_control`, which removes it after the
adapter attempt. A failed writer removes its acquired partial file and preserves its
failure status. A failed removal fails an otherwise successful auth control while
preserving an existing failure. No polling, retry, share setting or transport changes.

Exercise the real helper through a mocked adapter boundary for distinct names,
request contents, mode0600, cached-login absence and success/failure cleanup. Use a
real container loader on both macOS and Linux to verify repeated fresh input names.
Rerun the complete stock comparison once after the correction. A failed correction
or need for a broader design returns to reassessment. Ordinary functional matrix
results may be reused only after proving their source inputs and runtime unchanged.

## Failure model

1. **Actors and deployments**
   - Trusted local developer or CI running stock/RHBZ comparisons on macOS Podman
     or Linux Podman/Docker, with caller-owned config and temporary directories.
   - A sidecar writes the existing work mount; it must not receive host config.
2. **Invariants and assets at stake**
   - Caller config bytes, runtime connection lookup, sibling host-config boundary.
   - The run's sidecar ownership and cleanup status; other checkout resources.
3. **Accepted failure classes**
   - A missing/stopped runtime, unavailable server image or unsupported guest share
     still fails through existing runtime diagnostics; the change does not create
     machines, change shares, or select a different connection.
   - Abrupt uncatchable process termination remains outside existing EXIT cleanup.
4. **Covered elsewhere**
   - Resource lifetime: ADR 0246; command config semantics: existing CLI tests.
   - Logging: #1448; shell and functional layout: `make lint`.

## Threat model

- **Boundary inventory:** existing host CLI/config and host/sidecar mount boundaries;
  no widened boundary. The fixture stages five public inputs on an existing shared
  physical path and mounts them read-only. Runtime lookup stays in the caller scope.
- **Actor model:** trust the invoking developer, repository scripts and existing
  runtime configuration. Sidecar writes are confined to its existing exchange tree.
- **Controls:** initialize comparison selection locally; scope CLI environment in
  a subshell; keep host config outside `/work`; quote physical mount paths; retain
  sidecar collision checks and its ownership-before-create cleanup.
- **Out of scope:** a malicious host operator, compromised runtime or filesystem,
  and active replacement of the owned private root; these are outside the trusted
  local fixture deployment. Logging is owned by #1448.

## Success and validation

The two real entrypoints preserve caller config and runtime lookup while creating
host CLI config only in the private sibling directory. Explicit `--config` still
selects its requested disposable file. Ordinary functional runners ignore inherited
comparison-path sentinels. Symlinked roots with spaces produce physical mount paths.
Cleanup retains existing success/failure status and foreign-sidecar behavior.

Run the focused real-entrypoint regression and container fixtures. Deliberately
restore a global XDG mutation and a logical mount path in temporary mutation runs
to establish that the new checks fail. Run `make check-commit`, `make lint` and
`make skills-test`, then the full functional matrix and actual stock/RHBZ comparisons.
Record exact source/binary identity for live tests. Linux verification needs the
separately authorized host; it must not bypass the normal runtime lookup.

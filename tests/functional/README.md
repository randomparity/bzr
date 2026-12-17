# bzr Functional Tests

End-to-end tests that exercise `bzr` CLI commands against real Bugzilla containers. The default target is Bugzilla 5.0, and the repo also includes Bugzilla 5.2 and 5.3 coverage.

## Prerequisites

- `podman` or `docker` (podman preferred; docker used as fallback)
- `jq`
- `curl`
- `cargo` + Rust toolchain
- `python3` for the response-shape proxy fixtures. Phase 08f also uses its POSIX
  `fcntl` module to coordinate the default-profile change and skips that case when unavailable.
- `openssl` with `python3` for the ad-hoc TLS phase. That phase skips when either
  tool is missing (see the TLS Fixture section below).

## Quick Start

```bash
# Build the Bugzilla container image (one-time, ~5 min)
make functional-build

# Start the default Bugzilla 5.0 container and run the standard test suite.
# The run reclaims its container on exit; BZR_FUNC_KEEP=1 keeps it warm.
make functional-test

# Run complete suites sequentially across the supported Bugzilla versions.
# Each container is removed and shutdown verified before the next starts.
make functional-test-all

# Run the isolated RHBZ catalogue and core-behavior comparison.
make functional-compare-rhbz

# Reclaim a container the runner did not: one started by hand, one kept with
# BZR_FUNC_KEEP, or one left by make functional-compare
make functional-stop
```

The full matrix builds once and streams each version's output. A failed startup
or suite still permits later versions after verified shutdown. If shutdown cannot
be verified, the matrix fails and reports later versions as not run. This applies
even when `BZR_FUNC_KEEP` is inherited; single-version KEEP behavior is unchanged.

## Manual Steps

```bash
# Build the image
tests/functional/setup-bugzilla.sh build

# Start the container (waits for Bugzilla to be ready)
tests/functional/setup-bugzilla.sh start

# Run the tests (reclaims the container on exit; set BZR_FUNC_KEEP=1 to keep
# it, which the status and logs steps below need)
tests/functional/run-tests.sh

# Check container status
tests/functional/setup-bugzilla.sh status

# View container logs
tests/functional/setup-bugzilla.sh logs

# Stop and remove the container
tests/functional/setup-bugzilla.sh stop
```

Newly created containers use the runtime's init process so Apache workers
can recycle after large requests. Recreate an existing container with
`tests/functional/setup-bugzilla.sh reset` to receive this behavior. Podman
needs its container-init binary installed in the runtime host or VM.

## Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `BZR_FUNC_PORT` | `(runtime-assigned)` | Host port mapped to container port 80 (overrides the runtime-assigned default when set) |
| `BZR_FUNC_CONTAINER` | `bzr-func-test-<version>-<checkout-id>` | Container name. The runner force-removes this container when it exits, unless `BZR_FUNC_KEEP` is set |
| `BZR_FUNC_IMAGE` | `localhost/bzr-func-<version>:latest` | Image name |
| `BZR_FUNC_TIMEOUT` | `90` (`240` for bz52/bz53) | Health check timeout in seconds |
| `BZR_FUNC_KEEP` | `(unset)` | Any non-empty value keeps the container after `run-tests.sh` exits; the full version matrix requires verified teardown |
| `BZR_BIN` | `target/release/bzr` | Pre-built checkout release binary; see path requirement below (skips cargo build) |
| `BZR_FUNC_TLS_PORT` | (listener-assigned) | Host port for the ad-hoc TLS proxy |
| `BZR_FUNC_REDHAT_PORT` | (listener-assigned) | Host port for the Red Hat response-shape profile |

The full suite requires the selected binary's directory-canonicalized path to be
`<checkout>/target/release/bzr`, matching the installed dependency-analysis proof.
Unset `BZR_BIN` to let the runner build release, or point it to that executable.
Explicit release paths, paths relative to the invocation directory (such as
`target/release/bzr`), and directory symlinks to release with basename `bzr` are
supported. File symlinks at other paths and debug/alternate binaries are rejected
in phase 00 before the runner's Bugzilla check and test fixtures. The check
canonicalizes the containing directory, without resolving file-symlink targets.
Absent or non-executable overrides retain the default release-build fallback.

## Test Structure

Tests run in dependency order. Each phase is sourced in a foreground Bash subshell by
`tests/functional/run-tests.sh`:

1. Build and isolated config setup
2. Server/auth detection and fixture capability setup
2c. Ad-hoc TLS trust flags over an HTTPS fixture (see below)
3. Products and components
4. Fields, classifications, users, and groups
5. Bug create/read/update/search/paging/relationships/collision/clone workflows
6. Batch updates and convenience verbs
7. My-bug filters, templates, and saved queries
8. Comments and attachments, including private-resource hybrid/XML-RPC paths
9. Global options, argument validation, completion, schema, and sequence tests

The suite creates real Bugzilla data in the running container and reads it back
through the CLI. Count and paging assertions use per-run unique whiteboard
markers so repeated runs against an already-started container stay stable.

The runner shares the selected binary, bug fixture IDs, cumulative test results,
the isolated configuration, installed skills and fixture files. Other shell
variables, functions, working-directory changes and traps end with each phase.
A TERM sent only to the runner PID waits for the foreground phase to finish;
the runner then cleans up and exits 143 before starting another phase.

## Stable Test References

Every test prints a stable `<phase>/<slug>` reference independently of its
human-readable description, for example:

```text
TEST  [08-bugs/bug-create-bug-one] bug create (bug one) ... PASS
```

Phase files declare tests with two literal arguments:

```bash
test_begin "bug-create-bug-one" "bug create (bug one)"
```

The runner supplies the phase group. Slugs must be lowercase ASCII words
separated by single hyphens (`[a-z0-9]+(-[a-z0-9]+)*`), must not use shell
expansion, and must be unique within their phase. Choose a slug for the tested
behavior rather than its position or transient fixture data. Descriptions may
change without changing the reference; inserting or reordering a test never
requires renaming other references. Run `make check-functional-test-ids` after
adding or moving a functional test.

## TLS Fixture (ad-hoc `--server-tls-*` flags)

Phase `02c-tls-inline` exercises the stateless TLS trust controls
(`--server-tls-insecure`, `--server-tls-ca-cert`, `--server-tls-pin-sha256`,
`--server-tls-pin-now`) against a real Bugzilla server over HTTPS.

The Bugzilla containers serve HTTP only, so the phase starts a small
TLS-terminating reverse proxy (`tests/functional/tls-proxy.py`, python3 stdlib)
that fronts the running container:

```
bzr --(HTTPS, 127.0.0.1:$TLS_PORT)--> tls-proxy.py --(HTTP, container)--> Bugzilla
```

`openssl` generates a throwaway CA and a leaf certificate (with an
`IP:127.0.0.1` SAN so `--server-tls-ca-cert` passes hostname verification), and
the leaf's `sha256//<base64>` pin is computed for the pin cases. The proxy and
certs are created in a temp dir and torn down at the end of the phase.

The phase is **default-safe**: it runs automatically when `python3`, `openssl`,
and `curl` are present and skips cleanly otherwise, so `run-all-versions.sh`
stays predictable on hosts without TLS tooling. It runs against the single
container for the active `BZR_BZ_VERSION`.

Note: a wrong `--server-tls-pin-sha256` is rejected with exit 5 (a transport
error), not exit 13; the test asserts rejection without hard-coding the code.
Clap-level mutual-exclusion and require-`--server-url` validation lives in
`phases/17b-arg-validation.sh` (tests 125b/125c).

## Config Isolation

Tests set `XDG_CONFIG_HOME` to a temp directory, so they never touch `~/.config/bzr/config.toml`.

## Stock comparison executables

Run `make functional-compare` for one server or `make functional-compare-all` for
5.0, 5.2 and 5.3. The runner copies the selected executable into a private staging
directory under `/tmp` (mode 0700, outside the sidecar's writable `/work` mount) and
runs host commands only from there. It streams the same bytes into a sidecar-private
path and tries them in the actual Linux python-bugzilla sidecar. Compatible Linux hosts
use their selected executable throughout, including the authentication controls.
Stock and RHBZ comparison runners mount only the exchange at `/work`. Host bzr
configuration stays in a separate private directory.

On macOS, keep Docker Desktop or the Podman machine running with `/tmp` shared. The
first incompatible executable triggers a rebuild from a snapshot of the working
sources: tracked and untracked, non-ignored files under `Makefile`,
`tests/functional/pybz/native-release.mk`, `Cargo.toml`, `Cargo.lock`,
`rust-toolchain.toml`, `build.rs`, `src`, `content`, `schemas` and `xtask`, tracked
files under `.cargo`, and the current commit ID. Other checkout files, untracked
`.cargo` files and the Git directory are not copied. The snapshot is checked against the
checkout after copying, so edit sources only before or after the preparation step. Both
the native and the Linux executable are compiled from the snapshot. The Linux build uses
the project's pinned Rust toolchain, lockfile and default features plus
`vendored-keyring`. Allow registry access and space for the Rust Bookworm image, Cargo
dependencies and release output. Each preparation recompiles the bzr package on both
sides; dependencies are reused. The three versions share a single pair and each sidecar
checks its staged executable.

`BZR_COMPARE_BIN` explicitly selects a file or a command on PATH; an environment value
is used literally, including through Make. When the selected binary cannot execute in
the sidecar, the run stops before any build: unset the override to build this checkout for
both locations, or use the selected release on a compatible Linux host. The default native
rebuild uses the same trusted Make `CARGO` recipe and Cargo configuration as
`make release`, including shell assignments and quoted arguments. Compilation and
provenance errors stop the run before any comparison phase.

The default native rebuild keeps its Cargo target in `target/bzr-compare-native`; remove
that directory to reclaim it. The builder prints its cache name, which follows the
checkout, builder image ID, toolchain and platform, so a refreshed Rust image starts
new volumes. Reclaim them with `docker volume rm NAME-target NAME-registry` (or
`podman volume rm`), replacing NAME with the printed cache name; list older ones with
`docker volume ls --filter name=bzr-compare-`. The runner removes its staging
directory and snapshot.

## RHBZ Core Comparison

`make functional-compare-rhbz` builds the pinned RHBZ image, runs the isolated
extension catalogue and core journey, then stops the RHBZ container even when a
phase fails. It is intentionally outside the stock bz50/bz52/bz53 arrays.
The runner prints the RHBZ server source revision plus the current binary source
revision and SHA-256 before its stable `compare/` test IDs; retain that output
when diagnosing a scheduled RHBZ job.

## Troubleshooting

**Container build fails with Perl dependency errors:**
The Containerfile installs Perl modules via dnf + cpanm. Network issues or missing repos can cause failures. Retry, or check container logs with `tests/functional/setup-bugzilla.sh logs`.

**Health check times out:**
Bugzilla's `checksetup.pl` can take 30-60s on first run. Increase timeout with `BZR_FUNC_TIMEOUT=120`.

**Port conflict:**
No longer occurs by default — each invocation gets a runtime-assigned
host port. Set `BZR_FUNC_PORT` to pin an exact one if needed (e.g. to
attach a debugger to a known address).

**`BZR_FUNC_PORT` does not match the running container's actual port:**
If a container from a prior run is still up, a follow-up `start` invocation
with `BZR_FUNC_PORT` set to a different port now errors instead of silently
proceeding, since the running container's port cannot change (`status` only
reports `REST API: unknown` and exits 0 in this case). Run
`tests/functional/setup-bugzilla.sh stop` first, then start again with the
desired `BZR_FUNC_PORT`.

**Orphaned containers left behind by a deleted worktree or clone:**
Container names are checkout-scoped, so a container started from a worktree
or clone that no longer exists is not discoverable by any make target or
`setup-bugzilla.sh` invocation. Find them with `podman ps -a --filter
name=bzr-func-test-` (or `docker`) and remove with `podman rm -f <name>`
(or `docker`). Since ADR 0067 the runner reclaims its own container on exit,
so this applies to containers left by runs predating that change, by runs with
`BZR_FUNC_KEEP` set, or by `make functional-compare`, whose runner does not
reclaim its container.

**Tests fail after image rebuild:**
The container starts fresh each time. If tests fail, check `tests/functional/setup-bugzilla.sh logs` for Bugzilla errors — the run reclaims its container on exit, so re-run it as `BZR_FUNC_KEEP=1 make functional-test` first to keep the container available for that inspection.

**`setup-bugzilla.sh stop` (or `make functional-stop`) exits non-zero:**
`stop` reports whether the container is really gone. It fails when something is
holding the container, and also when the container runtime is not answering at
all — a stopped Docker Desktop, say — because removal cannot be confirmed then.
Start the runtime and retry.

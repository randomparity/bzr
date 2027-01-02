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

# Reclaim a container the runner did not: one started by hand or one kept with
# BZR_FUNC_KEEP
make functional-stop
```

The full matrix builds once and streams each version's output. A failed startup
or suite still permits later versions after verified shutdown. If shutdown cannot
be verified, the matrix fails and reports later versions as not run. This applies
even when `BZR_FUNC_KEEP` is inherited. The matrix keeps the inner suite’s
container for its own first checked teardown; inner file cleanup and single-version
KEEP and warning-only cleanup behavior are unchanged.

## Live smoke with bzr-live

Run `make live-test` from the bzr checkout on Linux or macOS. This adds a
multi-actor replay to the mandatory Bugzilla 5.0, 5.2 and 5.3 matrix. Keep
running the functional tests above.

Use the normal [build prerequisites](../../CONTRIBUTING.md#development-setup),
Python 3, Git, Make, Bash 3.2+, curl, OpenSSL and uv with access to Python
3.11. Start local Docker Engine or Docker Desktop with a Unix socket. Check
that `docker compose up --help` lists both `--wait` and `--wait-timeout`.
Allow network access for GitHub, Cargo, uv and image builds. Leave
`BZR_LIVE_BZR` unset. Each invocation builds a locked release from the working
tree, including uncommitted changes, in a new temporary directory.

The runner fetches [bzr-live](https://github.com/randomparity/bzr-live) at
the full commit in [PIN](../live/live_test.py). It uses a fresh Compose
project, temporary profile and loopback port. Smoke verifies the scenario
before and after a checkpoint restore. Search policy checks the same database.
The runner checks the executable and both results, then asks the fixture to
remove the project, including its volumes. Cancellation waits for the current
command before cleanup.

To reproduce, use a separate checkout of the printed bzr revision with the
same local edits and run `make live-test` again. Compare both revisions, the
binary version and SHA-256, scenario digest and boundary. Check the first
`FAILED` stage and timings. A port collision during startup fails that run.
A retry selects a fresh port. After interrupted or failed cleanup, inspect
only the reported project with `docker compose ls --all` before removing
leftovers. Keep fixture files, actor keys and raw output private.

To update the pin, review the upstream changes including the project name,
port mapping, cleanup, scenario loader and output markers. Replace `PIN` with
the reviewed full commit. Check `python3 -B tests/live/test_runner.py` and
`make live-test` before proposing the update.

## Canonical release replay

Use the [smoke prerequisites](#live-smoke-with-bzr-live) with Python 3.11 and 3.13
available to uv. Run `make live-canonical` to build this checkout or
`BZR_LIVE_BZR=/absolute/path/to/bzr make live-canonical` to test a trusted
executable directly. Supply a regular, executable file at the same revision.
An invalid selection fails without rebuilding. The weekly and manual
**Canonical release replay** workflow allows three hours including setup.

First, the selected binary runs the [triage checks](../live/triage.md) in
a separate fresh project. Both readers check the review and attachment
feedback queues (#1529). Grant and clear run independently with a restore
after each. Expect `flag queues passed and restored` after triage cleanup.
A failed check or restore stops the run, including packaged verification.

The blocker check (#1530) runs before the queue changes. The member sees the
open path. The nonmember sees an inaccessible dependency, or an undetermined
one with the same key and no email. Only the independent clear example has
a complete empty report. Expect `blocker visibility passed` after cleanup.

Between active triage and release analysis the replay pauses when shipping
depends on warehouse, cart and inventory in sequence. Depth two must report
an incomplete traversal. Depth three must show the full path. After inventory
resolves, only warehouse and cart remain open. Expect `blocker traversal passed`.

The canonical project then covers 301 bugs and 1,396 events. Intake, active triage,
release-blocker analysis and cleanup require at least 722, 998, 1,130 and
1,174 checks respectively, with no divergences or unverifiable results.
Rosa's reads cover search, triage history, depth-three links, six open
sign-offs followed by resolution, and the [payments transition](../live/payments.md)
from 37/0 to 27/10. At active triage expect `duplicates passed` for the
photo pair (#1526) described below. The runner then saves a private checkpoint, checks
Devon's stale single and batch writes after Priya edits the cart bug and
comments, then restores the same journal and verifies both bugs before
continuing. The undo check (#1525) uses the same saved boundary after
collision rollback. Expect `collision passed and restored` followed by
`undo passed and restored`. At blocker analysis
the runner checks the payments receipts described below (#1524). Expect
`receipts passed and restored` before the original ten moves.
For #1527, Rosa saves both payments queries with a limit of three. The
runner checks both complete snapshots, rejects two incomplete copies, then
tests a controlled entry, departure and comment-only change. Expect
`query snapshots passed and restored` before sign-offs.

For #1528, Chloe saves her own 4.0 snapshot. Rosa restricts one visible
bug to the partner group. Chloe's `query compare --explain-left` must report
only that ID as inaccessible, with no cause or private details. Expect
`query visibility passed and restored` before sign-offs. At cleanup expect
`query comparisons and history passed` after checking retained changes and
matching all ten moves to Rosa's recorded edits from 4.0 to 4.1. The private
files expire with the run and are separate from weekly status data.

For #1531, the runner installs the candidate's skills into a fresh private
project at each release stop. At blocker analysis, expect
`installed dependencies passed` after the installed helpers traverse resolved
bugs in both directions, three hops from storefront to the insights export.
At cleanup, expect `installed readiness passed` after matching the installed
query and history recipes to six signed, fixed trackers, the separate open
coordination bug and ten open 4.1 payments bugs. Both cases check for changes
to the private profile and to bug data using MariaDB table checksums inside
the disposable Compose project. Missing evidence fails the run, including
packaged acceptance.

For #1532, have `sh`, `jq`, Python 3.9 or newer, standard filesystem tools
and `sha256sum` or `shasum` on PATH. Rosa runs the installed project and weekly
reporting recipes on one saved payments query spanning both milestones.
At analysis expect `installed reporting baseline passed`. At cleanup expect
`installed reporting comparison passed` after checking 37 distinct bugs,
ten milestone changes, three closures and rejection of a mismatched weekly
snapshot. Both RESOLVED and VERIFIED count as closed in this scenario.
Verification of an existing fix must leave the reopening count at zero.
The run keeps these private reports outside the restored fixture and checks
the same profile and database invariants as #1531. Both lines are required
for packaged acceptance. Success ends with `live-canonical passed` after cleanup.

On failure compare both revisions, binary and scenario digests, and the first
failed stage. Diagnose project leftovers as for smoke. Reproduce from scratch
with the same candidate. A prebuilt checkpoint cannot qualify. When changing
the pin, run both targets and review the four baselines and the alias mappings.

## Focused checks from local checkpoints

**Focused checks replace the active database, Bugzilla data volume and entire
`state/` directory.** Use a dedicated, disposable checkout. Stop other writers
and keep the stack running. The runner excludes overlapping focused checks.
A focused result cannot certify a release or replace `make live-canonical`.

Use the [smoke prerequisites](#live-smoke-with-bzr-live). In bzr run
`cargo build --locked` and export `BZR_LIVE_BZR="$PWD/target/debug/bzr"`,
or select a trusted build as for the canonical replay. In a new bzr-live
clone check out the full [PIN](../live/live_test.py) and export
`FIXTURE=$(pwd -P)`. Run `make init`, set only `BZ_PORT` in the private
`.env` to a free loopback port and follow that checkout’s `docs/demo-runbook.md`.

- For manual preparation start with **First run**. Set
  `port=$(sed -n 's/^BZ_PORT=//p' .env)` and pass
  `--base-url "http://127.0.0.1:$port/"` to provision,
  replay, resume and strict verification. Save only after acceptance passes.
  Stop immediately after `scripts/checkpoint save intake-closed` succeeds,
  before the demo's search and update commands. For duplicates, collision or undo,
  skip those demo edits and continue the original replay with the runbook's
  Active triage resume, verification and save steps. Stop after saving
  `active-triage-closed`. For receipts, continue without demo edits through
  the next resume, verification and save at `release-blocker-analysis-closed`.
- For automatic preparation run
  `uv run --python 3.11 python -m bzr_live.demo prepare --bzr "$BZR_LIVE_BZR"`
  instead. This prepares four verified boundaries in one replay.

Keep `state/` and the store `$FIXTURE-checkpoints` private (0700).
Back in bzr, choose one check or run this repeatability test.

```sh
(
  set -e
  for check in intake-search intake-update intake-search intake-update; do
    uv run --no-project --python 3.11 python -B tests/live/focused.py \
      --fixture "$FIXTURE" --checkpoint intake-closed --check "$check" --replace
  done
)
```

Expect the same ID, CONFIRMED status and original milestone each time.
Update sets the milestone to `store-m-4-0`, reads it back and restores
even on failure.

For #1526, use the same active-triage checkpoint.

```sh
uv run --no-project --python 3.11 python -B tests/live/focused.py \
  --fixture "$FIXTURE" --checkpoint active-triage-closed --check duplicates --replace
```

After restore, Rosa searches by duplicate summary and ID. Both results
must contain the resolved and fixed original photo report and exclude
the source, regardless of rank. Only the separate no-match query should
return an empty list. Expect `focused only: passed`. If you see
`duplicates unsupported`, check XML-RPC availability (exit 15 from bzr).

For #1523, run this twice after preparing active triage.

```sh
uv run --no-project --python 3.11 python -B tests/live/focused.py \
  --fixture "$FIXTURE" --checkpoint active-triage-closed --check collision --replace
```

Expect `focused only: passed` after each restore. The check compares the
developer's history and public comment to both collision reports (exit 14
and array exit 11), then checks the original state after rollback.

For #1525, run this twice after preparing active triage.

```sh
uv run --no-project --python 3.11 python -B tests/live/focused.py \
  --fixture "$FIXTURE" --checkpoint active-triage-closed --check undo --replace
```

Expect `focused only: passed` each time. Devon changes seven safe fields
on two bugs and undoes the batch using a private receipt. The check reads
back the original values and inverse history, plus the changed aliases
and comments that remain. For a second batch, Priya edits the last bug.
Its timestamp must advance past the receipt before undo refuses the batch
(exit 11). Both bugs must stay unchanged before checkpoint restoration.

For #1524, run this twice after preparing blocker analysis.

```sh
uv run --no-project --python 3.11 python -B tests/live/focused.py \
  --fixture "$FIXTURE" --checkpoint release-blocker-analysis-closed --check receipts --replace
```

Expect `focused only: passed` each time. A preview must leave no writes
or receipt file. Rosa moves two payments bugs to 4.1, then Bugzilla
rejects a third move to a nonexistent milestone (batch exit 11). The
check compares stdout and private file records with the three targets,
their history and the server request order before restoring all three.
It reads the pinned Apache access log inside the container. Keep the
project private and do not export that log.

If cleanup fails or a run is killed, stop writers and use
the runbook’s recovery instructions before continuing. For a stale bundle
prepare a fresh checkout. Never upload bundles, profiles or keys.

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

## Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `BZR_FUNC_PORT` | `(runtime-assigned)` | Host port mapped to container port 80 (overrides the runtime-assigned default when set) |
| `BZR_FUNC_CONTAINER` | `bzr-func-test-<version>-<checkout-id>` | Container name. The runner force-removes this container when it exits, unless `BZR_FUNC_KEEP` is set |
| `BZR_FUNC_IMAGE` | `localhost/bzr-func-<version>:latest` | Image name |
| `BZR_FUNC_TIMEOUT` | `90` (`240` for bz52/bz53) | Health check timeout in seconds |
| `BZR_FUNC_KEEP` | `(unset)` | Any non-empty value keeps the container after `run-tests.sh` or `run-compare.sh` exits; the full version matrices stop their containers regardless |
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

The files that the sidecar writes to `/work` belong to the user who runs the comparison.
Before it starts the sidecar, the runner lets a short container create one file there. If
container root is mapped to you, as with rootless Podman and rootless Docker, the sidecar
runs as root. If the file belongs to someone else, as with a Docker daemon that runs as
root, the sidecar runs with your user and group ID. Docker with `userns-remap` is not
supported.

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

`make functional-compare` removes its sidecar and its Bugzilla container when it ends,
whether it passed or failed. `BZR_FUNC_KEEP=1` keeps the Bugzilla container only. A
container that cannot be removed fails the comparison. Every checkout with the same
`pybz/Containerfile` shares one python-bugzilla image, `localhost/bzr-pybz:<sha256>`,
which is built once and then reused. Remove it to pick up a newer Python base image, and
remove tags of older Containerfiles when you no longer need them:
`podman images localhost/bzr-pybz` (or `docker`) lists them.

## RHBZ Core Comparison

`make functional-compare-rhbz` builds the pinned RHBZ image when the selected tag is
missing, runs the isolated extension catalogue and core journey, then stops the
RHBZ container even when a phase fails. It is intentionally outside the stock
bz50/bz52/bz53 arrays.
After updating a checkout with an older cached RHBZ image, rebuild it with
`BZR_BZ_VERSION=rhbz make functional-build` before retrying the comparison.
Keep the same `BZR_FUNC_IMAGE` setting if you override the image selection.
The runner prints the RHBZ server source revision plus the current binary source
revision and SHA-256 before its stable `compare/` test IDs; retain that output
when diagnosing a scheduled RHBZ job.

## Troubleshooting

**Container build fails with Perl dependency errors:**
The Containerfile installs Perl modules via dnf + cpanm. Network issues or missing repos can cause failures. Retry, or check container logs with `tests/functional/setup-bugzilla.sh logs`.

**Health check times out:**
Bugzilla's `checksetup.pl` can take 30-60s on first run. Increase timeout with `BZR_FUNC_TIMEOUT=120`.

**`redhat_shape_start: proxy not ready`**

A slow loopback lookup can delay startup past the 30-second deadline. Check
which `python3` the harness finds on `PATH` and run a five-second lookup probe.

```bash
env python3 - <<'PY'
import subprocess
import sys

print(sys.executable, sys.version.split()[0], flush=True)
probe = 'import socket; print(socket.getfqdn("127.0.0.1"))'
try:
    subprocess.run([sys.executable, "-c", probe], timeout=5, check=True)
except subprocess.TimeoutExpired:
    sys.exit("Loopback lookup timed out")
PY
```

On one macOS host, the lookup exceeded five seconds with Homebrew Python
3.15.3 while the proxy started promptly with Python 3.13.12. Results vary
by host and can change between runs. If the probe times out, try another
interpreter. Put its `python3` directory first on `PATH` for one run.

```bash
PATH="/path/to/venv/bin:$PATH" make functional-test
```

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
(or `docker`). The runners reclaim their own container on exit (ADR 0067,
ADR 0246), so this applies to containers left by runs predating that, by runs
with `BZR_FUNC_KEEP` set, or by a runner that was killed.

**Other leftovers from before ADR 0246 (one-time cleanup):**
Earlier comparisons left an image and a home volume per checkout, and image
rebuilds left the replaced image untagged. Current runs create none of these.
Stop any comparison still running from an older checkout, then, with `podman`
or `docker`:

```bash
# Per-checkout python-bugzilla images. The shared image is named localhost/bzr-pybz.
podman images --filter 'reference=localhost/bzr-pybz-*'
podman image rm <repository>:<tag>

# Per-checkout home volumes
podman volume ls --filter name=bzr-pybz-home-
podman volume rm <name>

# Untagged server images. Podman records the name each one used to have.
podman images --filter dangling=true --format '{{.ID}} {{.History}}' | grep localhost/bzr-func-
podman image rm <id>
```

Docker keeps no former name. Check an untagged image with `docker history <id>`
before removing it. Do not add `--force`: a refusal means something still uses
the image or volume. `image rm` also removes untagged parents, which can include
an old base image; the next build that needs it pulls it again.

**`sidecar is already running`, or a container `survived removal`:**
Another comparison is active in this checkout, or a runner was killed (or the
machine stopped) before it could clean up. In the second case find the sidecar with `podman ps -a --filter
name=bzr-pybz-` (or `docker`), remove the one for this checkout with
`podman rm -f <sidecar>`, and run the comparison again. Its name ends in the same
number as the Bugzilla container's.

**Tests fail after image rebuild:**
The container starts fresh each time. If tests fail, check `tests/functional/setup-bugzilla.sh logs` for Bugzilla errors — the run reclaims its container on exit, so re-run it as `BZR_FUNC_KEEP=1 make functional-test` first to keep the container available for that inspection.

**`setup-bugzilla.sh stop` (or `make functional-stop`) exits non-zero:**
`stop` reports whether the container is really gone. It fails when something is
holding the container, and also when the container runtime is not answering at
all — a stopped Docker Desktop, say — because removal cannot be confirmed then.
Start the runtime and retry.

## Hybrid redirect investigation (#1390)

On 2026-12-19, a controlled comparison did **not** reproduce the historical
missing redirected XML-RPC request. Both authenticated and anonymous Hybrid sort
cases passed on both retained Bugzilla 5.0.6 images, with the exact existing sort
assertions and `--retry 0`. This is one completed invocation per actor and image,
not evidence that an intermittent failure cannot recur.

The comparison used one server at a time, synthetic functional-test credentials,
and one unchanged Apple arm64 release binary built from
`b4d602f7ffbcb7572f71125c45deb5017d000c90` (product source from `e15c47cf`).
Its SHA-256 was:

```text
1a4faa8cc1174b55d5eb4de91a23dba61f15c91361d669e2bb453b9b9c1756a1
```

The unchanged `fixtures/rest-empty-search.cgi` SHA-256 was:

```text
f012efc777228296645d0aa738b9a04e791f2e34ef67b97d2d5851c8aaec4c70
```

The retained image inputs were:

```text
CGI: localhost/bzr-func-bz50:latest
afe4c5aac621774762b43f39416d8efe786b313ec4af8a37c22d5761e3ec3622
mod_perl image ID:
fddd014590305da794a021d6fbd5f5748d24922600691797c7e7b55263aea083
```

Both reported Apache 2.4.62. The CGI container used `mpm_event`/`cgid` without
`PerlConfigRequire`; the other loaded Bugzilla's `mod_perl.pl` under prefork.
Tags were preserved and each container was removed before switching images.
The focused comparison reused the setup and exact cases at
`phases/08b-bugs-paging.sh:88–159`, with a private configuration and a temporary
query-free Apache `CustomLog` using `%m %U %>s`. Observations were collected
inside each actor's window, before the next command overwrote client captures.
For each actor on each image, exit status was 0, fallback was reported, exact
ordered IDs matched, and the safe server sequence was:

```text
GET /rest-empty-search.cgi/rest/version 307
GET /rest/version 200
GET /rest-empty-search.cgi/rest/bug 200
POST /rest-empty-search.cgi/xmlrpc.cgi 307
POST /xmlrpc.cgi 200
```

A separate credentialless boundary control POSTed the harmless string
`fixture-boundary` to `/rest-empty-search.cgi/xmlrpc.cgi` without following the
redirect. Both images returned 307 with relative `Location: /xmlrpc.cgi`,
preserving the origin. Curl exited 18 (incomplete transfer) on CGI and 0 on
mod_perl. That response-completion difference does not establish the cause of
the historical missing hop: the actual Hybrid cases completed on both images.
The full default-version functional suite also passed on the mod_perl image
with that binary: 784 passed, 0 failed, 5 skipped. Other Bugzilla versions were
not run for this comparison.
No request bodies, credentials, auth headers or raw query logs were collected
as diagnostics. An initial private-harness attempt stopped before either Hybrid
actor because config isolation hid Podman's socket; it was corrected using the
existing runtime-environment helper and the named CGI container was recreated.
A subsequent diagnostic attempt stopped on curl's exit 18 before either actor;
that exit was then retained as an observation while the original actor assertions
ran unchanged. These setup/control failures are not failed Hybrid invocations.

The original failure used source `0436b854`, whereas this comparison used the
current binary above. It did not replay the original executable, full preceding
suite history or connection state. The historical cause remains unestablished;
there is no evidence here for a client transport or sort correction.

To check a stale local image, first inspect its immutable ID and Apache handler
configuration. Preserve it for comparison, stop only your own named container,
then build the current bz50 recipe under a separate local tag. For example,
choose an unused container name and tag before running:

```bash
(
    unset BZR_FUNC_KEEP
    export BZR_BZ_VERSION=bz50
    export BZR_FUNC_CONTAINER=bzr-hybrid-check-bz50
    export BZR_FUNC_IMAGE=localhost/bzr-hybrid-check-bz50:current
    make functional-build && make functional-test
)
```

The runner attempts to remove its container on exit, but startup can fail before
the runner starts and cleanup can warn without failing the suite. Verify exact
removal before switching images. After startup failure or a cleanup warning,
stop the same allocation explicitly, substituting the name chosen above:

```bash
BZR_FUNC_CONTAINER=bzr-hybrid-check-bz50 BZR_BZ_VERSION=bz50 make functional-stop
```

Require successful verified removal before proceeding. When comparing images,
retain one exact prebuilt `target/release/bzr` across both runs and
record its digest and each image ID. Rebuilding an image checks the current
recipe; a passing rebuilt image alone does not diagnose a historical failure.
Do not add retries or relax either actor's fallback and sort assertions.

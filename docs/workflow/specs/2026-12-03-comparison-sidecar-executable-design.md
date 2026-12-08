# Executable selection for the comparison sidecar

Issue #1142 covers the ordinary comparison runner on Bugzilla 5.0, 5.2 and 5.3.
The host runs the bzr observations. The existing Linux python-bugzilla sidecar also runs
bzr for the bugzillarc import and Bearer positive controls, which use namespace-local DNS.
The current runner copies the host executable for each invocation. A macOS release binary
fails when Linux executes it. ADRs 0044 and 0050 govern the existing network topology.

The sidecar is network-facing and mounts the run's configuration directory read-write at
`/work`. The host executable, the staged bytes, the source
snapshot and the readiness marker never live in that mount, and a fallback build must not
read sources that can change while it runs. The host bzr configuration directory remains
in that mount, as in the existing topology; separating it is outside this change.

## Selection and source identity

Preserve the distinction between the implicit checkout release and an explicit
`BZR_COMPARE_BIN`, including Make invocations. Keep the current pathname/PATH
resolution. At both Make entry points an environment-supplied `BZR_COMPARE_BIN` keeps its
literal value, so a `$` in the pathname reaches the runner unchanged, as it does on a
direct runner invocation. A command-line Make assignment keeps ordinary Make semantics.

Each invocation owns a private host staging directory (mode 0700, created fresh with
`mktemp -d`) outside every container mount. The standalone runner creates and removes its
own; the matrix creates one for all versions and removes it at exit. The selected bytes,
the host executable, the source snapshot and the readiness
marker live only there. Files are created exclusively, without following links. Host
commands run only the staged host executable, whose bzr version is verified there.

The sidecar receives bytes, never a writable host path. The runner streams the candidate
executable over `exec -i` into a sidecar-private directory outside `/work` and streams the
probe script to the sidecar's Python on standard input. The sidecar can still change its
own copy, as it could before; it cannot replace the host executable or the readiness
marker.
The positive controls run that sidecar-private copy. When the selected bytes run there and
report the host's version, use the pair directly. This includes externally selected Linux
releases and requires no Rust image or build cache.

An incompatible default builds its native counterpart from the snapshot below, with the
pinned Cargo and Make's Cargo selection. Make still runs in the real checkout and GNU Make
evaluates Cargo configuration in the real release target, so relative `CARGO` values,
`$(CURDIR)` and Cargo configuration discovery behave as for `make release`. The recipe
points Cargo at the snapshot with `--manifest-path`. The executable path comes from a fresh report promoted only after Cargo
exits successfully: Make must exit zero and report exactly one compiler-artifact message for
the bzr executable, inside the requested target directory. The persistent native target
is `target/bzr-compare-native` in the checkout; the checkout's own `target/release/bzr` is
not used as the host executable.

An explicit selection pins the caller's bytes, including when its path names the default.
If they cannot run in the sidecar, the preflight fails at once, before any build, naming the
selected path. The diagnostic explains how to use the checkout default (unset the override)
or run the selected release in a compatible Linux environment. A byte comparison with a
fresh native build cannot authorize a Linux rebuild here: a snapshot build embeds its own
source path, so no caller-built release could match it. No sidecar pathname override is
introduced.

## Immutable build inputs

A fallback acquisition first copies the build inputs into a snapshot directory in the
private staging directory. Both builds compile the manifests, lockfile, build script and
sources from that snapshot and never from the live checkout. The native build's host
tooling (the Make recipe and Cargo configuration discovered from the checkout) stays as
configured for `make release`; the builder uses only the snapshot. The allowlist is the existing fingerprint set: the tracked and
untracked, non-ignored files under `Makefile`, `tests/functional/pybz/native-release.mk`,
`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `build.rs`, `src`, `content`, `schemas`
and `xtask`, plus tracked files under `.cargo`. Untracked `.cargo` files, ignored files and
other checkout content are left out. Symbolic links are copied as links and must stay
inside the snapshot; any other special file stops the acquisition.

The snapshot carries the revision through a minimal Git directory: a detached `HEAD`
holding the checkout's full commit ID plus empty `objects` and `refs` directories, with no
configuration, hooks or packs, so `build.rs` embeds the same short
SHA without the repository's objects, configuration or hooks. Revision lookup fails with
an actionable diagnostic when the checkout has no verifiable Git HEAD.

The snapshot must be a coherent capture of the checkout. Read the full HEAD and the input
digest before copying, then the snapshot's digest, then HEAD and the live digest again.
Any disagreement stops the run before either build, asking the operator to retry with
stable sources. Edits to the snapshot inputs after the capture affect neither build. The
native build's host tooling (the Make recipe and Cargo configuration discovered from the
checkout, including untracked `.cargo` files) is read live, exactly as `make release` reads
it, and is not part of the binding. Remove the snapshot when the
acquisition ends.

Snapshot files are written with fresh modification times, but the binding does not rely
on them. Before each build, `cargo clean --release -p bzr` removes the bzr package's
artifacts from that build's target, natively through the Make recipe and inside the
builder for Linux. The bzr package and its build script are therefore always compiled from
the snapshot. Only registry dependencies, fixed by `Cargo.lock` checksums, are reused from
the persistent targets. The warm cost is one bzr package compile per side, about
15 seconds natively on the reference host.

## Building the Linux executable

Use the existing Docker or Podman selection. Resolve the running sidecar image's Linux
platform. Resolve the Rust Bookworm builder tag for the pinned toolchain to its local image
ID, pulling it with `--platform` first when it is missing or the classic image store
reports another platform. Under a containerd image store the ID is the multi-platform
index digest; it still changes when the tag is refreshed. Run the builder by that ID with
`--platform` set to the sidecar platform. The image ID, the platform, the toolchain and the
checkout path name both writable Cargo volumes, so a refreshed tag gets fresh volumes. The
final sidecar smoke test proves the result runs on the sidecar platform.

The builder mounts the snapshot read-only with a private SELinux label
(`:ro,Z`) at a fixed container path, plus its two cache volumes. The checkout, its Git directories, host Cargo configuration, credentials, the
container socket and the sidecar's `/work` are not mounted. The build script reaches the
builder on standard input. Inside the ephemeral builder, mark only the snapshot path as a
safe Git directory and require its HEAD to equal the expected full revision. Build the bzr
binary in release mode with `--locked --features vendored-keyring`, retaining default
features, using the toolchain shipped in the image. The builder streams the executable
reported by Cargo's artifact message to standard output and the runner writes it,
exclusively, into private staging.

Prepare the pair once per matrix invocation. The single-version runner owns the same
preparation for a standalone invocation. Each version streams the pinned Linux bytes into
its own sidecar and checks the reported version against the host there. Only a successful
preflight marks the pair ready for the remaining versions and the auth controls. Both
version strings must contain the expected revision.

## Failure model

Host execution failure, staging or container infrastructure failure, unprovable source,
an inputs change during capture, an unsafe snapshot entry, a builder image that cannot be
resolved for the sidecar platform, missing dependencies, Cargo errors and a failed final
sidecar smoke test are preflight failures. Identify the operation, the operator's selected
path (never the private staged copy) or builder platform, and remedy. A failed container
command names what it was doing and what to check before rerunning. Keep the original command's diagnostic. Confirm a known
format incompatibility before choosing a rebuild. A sidecar Python subprocess probe can
distinguish an OS exec-format error from a program that exits nonzero. Check that the file
exists before interpreting a missing dynamic loader. A daemon failure or program error must
remain visible. Cleanup removes the run's private staging, snapshot and builder container.
State which persistent caches remain (the native target directory and the two named
volumes per builder image) and how the operator can reclaim them.

## Cost and verification

A prior Linux arm64 build on this host took 82 seconds in Cargo. An integrated rebuild
took 50.88 seconds. These exclude image download and startup. Docker reports 4.24 GB for
the locally installed Rust 1.89 Bookworm image and the observed Cargo registry used
242 MB. Verify cold and warm timings for the implementation. No build time estimate is a
precondition for the tests.

Exercise directly usable external and checkout binaries, an incompatible external release,
an incompatible implicit default, an incompatible explicit selection (failing without a
build), a selection the host cannot run, staging/daemon/compilation errors, and an unusable Linux
result. Include spaces, a linked checkout, and an environment-supplied pathname containing
`$` through both Make entry points. Show that staging stays outside the sidecar mount and
that sidecar writes to `/work` cannot replace the host executable. Show that both builds read
one snapshot: an edit saved and reverted during capture fails, an edit after capture
reaches neither build, and a warm run after a same-revision source change rebuilds both
executables with that change. Show that a different builder image ID selects different
cache volumes and that each build first cleans the bzr package. Count builds and smoke probes across the three versions. Run the complete
macOS-host/Linux-sidecar comparison on all three versions and prove existing Linux reuse
without pulling a builder. Keep both auth controls enabled. Record the daemon, platform,
source commit, cache condition, results and any independent fixture workaround.

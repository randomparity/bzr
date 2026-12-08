# Executable selection for the comparison sidecar

Issue #1142 covers the ordinary comparison runner on Bugzilla 5.0, 5.2 and 5.3.
The host runs the bzr observations. The existing Linux python-bugzilla sidecar also runs
bzr for the bugzillarc import and Bearer positive controls, which use namespace-local DNS.
The current runner copies the host executable for each invocation. A macOS release binary
fails when Linux executes it. ADRs 0044 and 0050 govern the existing network topology.

The sidecar is network-facing and mounts the run's configuration directory read-write at
`/work`. Nothing the host later executes or trusts may live in that mount, and a fallback
build must not read files that can change while it runs.

## Selection and source identity

Preserve the distinction between the implicit checkout release and an explicit
`BZR_COMPARE_BIN`, including Make invocations. Keep the current pathname/PATH
resolution. At both Make entry points an environment-supplied `BZR_COMPARE_BIN` keeps its
literal value, so a `$` in the pathname reaches the runner unchanged, as it does on a
direct runner invocation. A command-line Make assignment keeps ordinary Make semantics.

Each invocation owns a private host staging directory (mode 0700, created fresh with
`mktemp -d`) outside every container mount. The standalone runner creates and removes its
own; the matrix creates one for all versions and removes it at exit. The selected bytes,
the host executable, any native reference build, the source snapshot and the readiness
marker live only there. Files are created exclusively, without following links. Host
commands run only the staged host executable, whose bzr version is verified there.

The sidecar receives bytes, never a writable host path. The runner streams the candidate
executable over `exec -i` into a sidecar-private directory outside `/work` and streams the
probe script to the sidecar's Python on standard input. The sidecar can still change its
own copy, as it could before; it cannot change anything the host executes or reads back.
The positive controls run that sidecar-private copy. When the selected bytes run there and
report the host's version, use the pair directly. This includes externally selected Linux
releases and requires no Rust image or build cache.

An incompatible default builds its native counterpart from the snapshot below, with the
pinned Cargo and Make's Cargo selection. GNU Make evaluates Cargo configuration in the real
release target. The executable path comes from a fresh report promoted only after Cargo
exits successfully: Make must exit zero and report exactly one compiler-artifact message for
the bzr executable, inside the requested target directory. The persistent native target
is `target/bzr-compare-native` in the checkout; the checkout's own `target/release/bzr` is
not used as the host executable.

An explicit selection pins the caller's bytes, including when its path names the default.
If they cannot run in the sidecar, compare them byte for byte with an independent native
release built from the snapshot into a new per-run target directory. Never take the
caller's selected file itself as the reference. Only exact agreement authorizes a Linux
rebuild. The failure diagnostic explains how to use the checkout default or run the
selected release in a compatible Linux environment. Same-source releases built with other
flags may differ. No sidecar pathname override is introduced.

## Immutable build inputs

A fallback acquisition first copies the build inputs into a snapshot directory in the
private staging directory. Both the native and Linux builds read that snapshot and never
the live checkout. The allowlist is the existing fingerprint set: the tracked and
untracked, non-ignored files under `Makefile`, `tests/functional/pybz/native-release.mk`,
`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `build.rs`, `src`, `content`, `schemas`
and `xtask`, plus tracked files under `.cargo`. Untracked `.cargo` files, ignored files and
other checkout content are left out. Symbolic links are copied as links and must stay
inside the snapshot; any other special file stops the acquisition.

The snapshot carries the revision through a synthetic Git directory holding only a
detached `HEAD` with the checkout's full commit ID, so `build.rs` embeds the same short
SHA without the repository's objects, configuration or hooks. Revision lookup fails with
an actionable diagnostic when the checkout has no verifiable Git HEAD.

The snapshot must be a coherent capture of the checkout. Read the full HEAD and the input
digest before copying, then the snapshot's digest, then HEAD and the live digest again.
Any disagreement stops the run before either build, asking the operator to retry with
stable sources. Edits after the capture affect neither build. Remove the snapshot when the
acquisition ends.

Every acquisition writes the snapshot afresh, so every file is newer than any earlier
build record. Cargo's freshness check therefore recompiles the bzr package and reruns its
build script from the snapshot in both persistent targets. Only registry dependencies,
fixed by `Cargo.lock` checksums, are reused. The warm cost is one bzr package compile per
side, about 15 seconds natively on the reference host.

## Building the Linux executable

Use the existing Docker or Podman selection. Resolve the running sidecar image's Linux
platform. Resolve the Rust Bookworm builder for the pinned toolchain to a local image ID
for that platform, pulling it with `--platform` only when it is missing or local for
another platform, and fail if the resolved image reports a different platform. Run the
builder by that image ID. The builder's image ID, the toolchain, the platform and the
checkout path name both writable Cargo volumes, so a refreshed tag gets fresh volumes.

The builder mounts the snapshot read-only at a fixed container path, plus its two cache
volumes. The checkout, its Git directories, host Cargo configuration, credentials, the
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
sidecar smoke test are preflight failures. Identify the operation, selected binary or
builder platform, and remedy. Keep the original command's diagnostic. Confirm a known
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
an incompatible implicit default, an explicit selection at the default path, a mismatched
file with an identical version, staging/daemon/compilation errors, and an unusable Linux
result. Include spaces, a linked checkout, and an environment-supplied pathname containing
`$` through both Make entry points. Show that staging stays outside the sidecar mount and
that sidecar writes to `/work` cannot reach host executables. Show that both builds read
one snapshot: an edit saved and reverted during capture fails, an edit after capture
reaches neither build, and a warm run after a same-revision source change rebuilds both
executables with that change. Show that a different builder image ID selects different
cache volumes. Count builds and smoke probes across the three versions. Run the complete
macOS-host/Linux-sidecar comparison on all three versions and prove existing Linux reuse
without pulling a builder. Keep both auth controls enabled. Record the daemon, platform,
source commit, cache condition, results and any independent fixture workaround.

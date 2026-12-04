# Executable selection for the comparison sidecar

Issue #1142 covers the ordinary comparison runner on Bugzilla 5.0, 5.2 and 5.3.
The host runs the bzr observations. The existing Linux python-bugzilla sidecar also runs
bzr for the bugzillarc import and Bearer positive controls, which use namespace-local DNS.
The current runner copies the host executable for each invocation. A macOS release binary
fails when Linux executes it. ADRs 0044 and 0050 govern the existing network topology.

## Selection and source identity

Preserve the distinction between the implicit checkout release and an explicit
`BZR_COMPARE_BIN`, including Make invocations. Keep the current pathname/PATH
resolution. Snapshot the resolved regular file in a run-owned host-executable directory
and use those exact bytes for host commands. Verify its bzr version there. Stage them
in the actual sidecar and try the same invocation before initializing test resources.
When both work and report the same bzr version, use the pair directly. This includes
externally selected Linux releases and requires no Rust image or build cache.

An incompatible default requests the current checkout. Build its native counterpart with
the pinned Cargo, respecting Make's Cargo selection, and read the executable path from
a fresh report promoted only after Cargo exits successfully. GNU Make evaluates Cargo
configuration in the real release target. The acquisition checks Make's exit status and
requires exactly one compiler-artifact message identifying the bzr executable. Pin the resulting host bytes for
this invocation. This refreshes a stale default even for a direct runner invocation.

An explicit selection pins the caller's bytes, including when its path names the default.
If they cannot run in the sidecar, compare them byte for byte with an independently
generated native checkout release, obtained through the same Cargo artifact message from
a new per-run target directory. Never take the caller's selected file itself as the
reference. Only exact agreement authorizes a Linux rebuild from the checkout. The failure
diagnostic explains how to use the checkout default or run the selected release in a
compatible Linux environment. Same-source releases built with other flags may differ.
No sidecar pathname override is introduced.

## Building the Linux executable

Use the existing Docker or Podman selection. Resolve the running sidecar image's Linux
platform and run the matching Rust Bookworm builder for the pinned project toolchain.
Build the bzr binary in release mode with `--locked --features vendored-keyring`, retaining
default features. Keep the source checkout read-only, including uncommitted working
files. Mount any necessary linked-worktree Git metadata read-only at its resolved path.
Use a single exact safe-directory entry for this checkout in the ephemeral builder.
Verify its HEAD against the host where Git metadata is available. Use the toolchain
already shipped in the image for compilation. Host Rust/Cargo configuration, credentials,
Docker socket and sidecar credentials are unnecessary inside the builder.

Keep Linux Cargo output and registry data separate from native targets and isolate writable
caches by checkout, builder/toolchain and platform. A warm invocation still calls Cargo to
evaluate freshness. Prepare the pair once per matrix invocation. The single-version runner owns
the same preparation for a standalone invocation. The matrix owns private staging
across child exits. Each version copies the pinned artifact into its private exchange
directory and checks its reported version against the host in the actual running sidecar.
The builder reads Cargo’s reported executable path for this invocation and leaves the
checkout and native binary untouched.
Only a successful preflight publishes the staged binary to both sidecar auth controls.

The host and builder consume the same working files. Before and after acquiring the
pair, check the full HEAD and a content fingerprint of the working build inputs.
Include tracked modifications, additions, deletions, and untracked build inputs,
including embedded skill and schema data. Frame filenames unambiguously. Fail if the
inputs change during acquisition. For Git worktrees both version strings must contain
the expected revision. Resolve both Git metadata directories and verify the builder
discovers the same full HEAD. An export lacking verifiable provenance receives an
actionable fallback diagnostic; directly compatible selected bytes still work.

## Failure model

Host execution failure, staging or container infrastructure failure, unprovable source,
missing builder image with no network, missing dependencies, Cargo errors and a failed
final sidecar smoke test are preflight failures. Identify the operation, selected binary
or builder platform, and remedy. Keep the original command's diagnostic. Confirm a known
format incompatibility before choosing a rebuild. A sidecar Python subprocess probe can
distinguish an OS exec-format error from a program that exits nonzero. Check that the
file exists before interpreting a missing dynamic loader. A daemon failure or program error
must remain visible. Cleanup removes the run's own temporary output and builder container.
State which persistent cache remains and how the operator can reclaim it.

## Cost and verification

A prior Linux arm64 build on this host took 82 seconds in Cargo. An integrated rebuild
took 50.88 seconds. These exclude image download and startup. Docker reports 4.24 GB for
the locally installed Rust 1.89 Bookworm image and the observed Cargo registry used
242 MB. Verify cold and unchanged warm timings and cache size for the implementation.
No build time estimate is a precondition for the tests.

Exercise directly usable external and checkout binaries, an incompatible external release,
a stale implicit default, an explicit selection at the default path, a mismatched file
with an identical version, staging/daemon/compilation errors, and
an unusable Linux result. Include spaces, a linked checkout, a dirty edit on a warm run,
and a change during artifact acquisition. Count builds and smoke probes across the three versions. Run the complete
macOS-host/Linux-sidecar comparison on all three versions and prove existing Linux
reuse without pulling a builder. Keep both auth controls enabled. Record the daemon,
platform, source commit, cache condition, results and any independent fixture workaround.

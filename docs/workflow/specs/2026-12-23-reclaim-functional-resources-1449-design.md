# Reclaim functional-tier images, volumes and containers

Issue #1449. Decision record: [ADR 0246](../../adr/0246-comparison-resource-lifetime.md).

## Problem

The comparison tier leaves a python-bugzilla image per checkout, a home volume per checkout and
version, and the `make functional-compare` Bugzilla container. Rebuilding a server image leaves the
replaced image untagged. Names carry a checksum of the checkout path, so deleting a worktree makes
its leftovers unnameable.

## Design

Owners do not change: `compare-lib.sh` owns the sidecar and its image;
`setup-bugzilla.sh` owns the server image and container; each runner's EXIT trap decides when.

- **`compare-lib.sh`** sources `compare-sha256.sh`. `pybz_image_name` prints
  `localhost/bzr-pybz:<sha256>`. New `pybz_image_ensure RUNTIME` builds only when that tag is
  absent, from standard input without a context. The container fixture calls both instead of
  keeping its own tag.
- **`pybz_sidecar_start`** uses a new `pybz_sidecar_running RUNTIME` for its refusal, and sets
  `PYBZ_RUNTIME` immediately before `run` instead of after it. The named volume, its `HOME`
  override and `pybz_home_volume_name` are deleted; the image's own `/root` is the home.
- **`run-compare.sh`** installs its trap directly after sourcing the libraries. After sidecar
  cleanup it calls `setup-bugzilla.sh stop` with the caller's runtime configuration, unless
  `BZR_FUNC_KEEP` is set or a sidecar this run does not own is running. A failed stop turns a
  passing status into 1 and never replaces a failing one. A failing TLS-proxy cleanup no longer
  aborts the trap, and the trap no longer clears a token cache that dies with the sidecar. It adds the `TERM` trap `run-tests.sh` has, so a signal to the runner alone
  waits for the active command.
- **`run-rhbz-compare.sh`** gains failed-start cleanup through the library. Its
  recipe already stops the container.
- **`run-compare-all.sh`** is unchanged. Without `BZR_FUNC_KEEP` each version is reclaimed as it
  finishes; with it, the matrix's own cleanup still stops them all.
- **`cmd_build`** records the image ID behind `IMAGE_NAME`, builds, and removes the old ID under
  the conditions in ADR 0246.
- **Docs:** README, `CONTRIBUTING.md` and Makefile comments stop saying that `functional-compare`
  leaves its container. The README gains a one-time procedure for existing leftovers.

## Success

1. Two checkouts with identical Containerfiles resolve to one image, and the second run builds
   nothing. Different Containerfiles resolve to different tags.
2. After a comparison that passes, fails, or fails to start its sidecar, its sidecar does not
   exist. No run creates a volume.
3. `run-compare.sh` stops its container after success and after failure, including failures before
   the port lookup completes, and does not when `BZR_FUNC_KEEP` is set.
4. A direct `run-compare.sh` refused by a running sidecar leaves that sidecar and the container in
   place. (`make functional-compare` resets the container before the runner can refuse.)
5. A rebuild that changes the image removes the old one, and keeps it when it has another tag, when
   a container uses it, when another image was built on it, or when `BZR_FUNC_IMAGE` is outside
   `localhost/bzr-func-`. Build layers that another image shares stay. The base image
   stays even when it is untagged.

## Failure model

- **Actors and deployments:** a developer on Linux or macOS with Podman or Docker, possibly with
  several worktrees; the scheduled GitHub Actions jobs.
- **Invariants and assets at stake:** images, volumes and containers the harness did not create; a
  comparison running in another worktree; the exit status of a comparison.
- **Accepted failure classes:**
  - A runner killed before its trap fires leaves its containers. Later runs of that checkout and
    version are refused until the operator removes the sidecar; the README gives the command. The
    exception is Docker after power loss: the containers are stopped and the next run replaces them.
  - Two runs at the same moment in one checkout can disturb each other. `CLAUDE.md` documents this
    as unsupported; only the sequential refusal in Success 4 is protected.
  - Two worktrees building the same missing image, or rebuilding one server version, at the same
    moment can leave one untagged image. The cost is one image per such race.
  - A container whose `setup-bugzilla.sh reset` failed stays for log inspection, as after a failed
    `make functional-start`.
- **Covered elsewhere:** `bzr-compare-*` build caches and builder images (README procedure);
  labels and garbage collection (ADR 0067); existing leftovers (operator, README procedure).

## Validation

- `tools/functional-reclaim-tests.sh`, run by `make check-shell`, drives the real `cmd_build` and
  sidecar functions against a fake runtime: Success 1, 2, 4 and 5 plus refusals.
- `tools/compare-config-isolation-tests.sh` drives the real `run-compare.sh`: Success 3 and 4 and
  the exit-status rules.
- `tests/functional/pybz/container-tests.sh` repeats Success 1, 2, 4 and 5 against the real
  runtime, on Podman and on Docker.
- One passing, one failing and one `BZR_FUNC_KEEP=1` `run-compare.sh` run on each runtime.
- `make functional-compare`, `functional-compare-all`, `functional-compare-rhbz` and
  `functional-test-all`, with image, volume and container listings before and after.

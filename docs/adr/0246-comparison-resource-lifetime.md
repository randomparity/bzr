# ADR 0246: Comparison resources outlive neither their run nor their inputs

## Status

Accepted. Amends [ADR 0044](0044-python-bugzilla-comparison-sidecar.md) (image tag, home volume)
and extends [ADR 0067](0067-functional-tier-reclaims-its-container.md) to the comparison runner.

## Context

ADR 0044 tags the python-bugzilla image with `bugzilla_checkout_id` and keeps a per-checkout,
per-version home volume "for reuse". `make functional-compare` never stops its Bugzilla container,
and `setup-bugzilla.sh build` moves a tag without handling the image it replaces. The checkout id
is a one-way checksum of a path, so once a worktree is deleted no target can name its leftovers.
Issue #1449 counted 23 images, 24 volumes and 58 untagged server images on one machine.

ADR 0044 scoped the image tag so that one worktree cannot retag an image another run is about to
start. That guarantee has to survive.

## Decision

- **The image tag is its input.** The python-bugzilla image is
  `localhost/bzr-pybz:<SHA-256 of the Containerfile>`, and the container fixture uses the same
  image. An existing tag is reused without a build. The build reads the Containerfile from
  standard input with no context, so a future `COPY` fails instead of becoming an unhashed input.
- **There is no home volume.** The client state lives in the sidecar's own filesystem and goes
  with it. A run owns the sidecar from just before it creates it, so a failed creation is cleaned
  up too. A run refused because a sidecar is already running owns nothing.
- **`run-compare.sh` reclaims its Bugzilla container** from its EXIT trap, after the sidecar,
  unless `BZR_FUNC_KEEP` is non-empty. The trap is installed before executable selection and the
  port lookup, because `make functional-compare` has already created the container by then. It
  leaves the container alone while this checkout and version has a running sidecar that the run
  does not own.
- **A failed reclaim fails a comparison that otherwise passed.** This is the comparison tier's
  existing convention for its sidecar and for the RHBZ container. `run-tests.sh` keeps ADR 0067's
  warning-only policy.
- **`setup-bugzilla.sh build` removes the image it replaced** when the ID changed, no tag remains
  and nothing uses it. Removal is by ID and never forced; a refusal is a warning. The untagged
  build layers under it go too, down to the first one that another image was built on, which is
  shared build cache, and never the base image, which the harness did not build. It applies only
  to names under `localhost/bzr-func-`, because `BZR_FUNC_IMAGE` can name an image the harness did
  not build.

## Consequences

- A changed Containerfile leaves the previous content tag behind, once per distinct input rather
  than once per checkout. `podman images localhost/bzr-pybz` lists them.
- A replaced image that a container still uses stays after that container is gone, because the next
  build no longer knows its ID. The warning prints the ID for manual removal.
- Reuse means a moved `python` base tag no longer reaches an existing image. Remove the image to
  pick it up. Scheduled CI starts without one and always builds.
- Two worktrees that both build a missing image at the same moment can leave one untagged copy.
- `BZR_FUNC_KEEP` keeps only the Bugzilla container. `run-compare-all.sh` still stops every
  version it started, as `run-all-versions.sh` does.
- `BZR_FUNC_CONTAINER` now decides what a comparison force-removes, as ADR 0067 records for
  `run-tests.sh`.

## Considered & rejected

- **Do nothing and document manual cleanup.** judgment: after a worktree is deleted its leftovers
  cannot be told from live ones, so the manual task never ends.
- **Keep the home volume and remove it with the sidecar.** judgment: with no reuse between runs, a
  volume adds a removal step and a leak that the sidecar's filesystem does not have.
- **Keep the per-checkout tag and remove the image after each run.** judgment: every comparison
  would pay for an image build, and a killed run would still leak an unnameable tag.
- **Rebuild on every run and rely on the layer cache.** judgment: when the cache is cold or the
  base tag moved, the rebuild moves a shared tag under another worktree and leaves an untagged
  image, which is the problem being fixed.
- **Warn only when the comparison container cannot be reclaimed.** judgment: it would give one
  EXIT trap two policies for the same class of failure.
- **`image prune`, or forced removal.** judgment: both can reach images that belong to other
  projects or that something still uses.
- **Let the runtime prune the replaced image's parents.** verified: with Podman 5.8.7,
  `podman image rm <id>` also deleted an untagged base image pulled from a registry, and
  `--no-prune` left the build layer behind untagged. It also deleted a layer that another image
  was built on, so the walk asks for `dangling=true` images first.
- **Labels and a garbage-collection target.** judgment: ADR 0067 rejected both for containers, and
  the reasons apply here.

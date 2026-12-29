# Releasing `bzr`

This project has two release outputs:

- A crates.io package published from `Cargo.toml`
- GitHub release binaries built from a `v*` git tag

## Before the first publish

Confirm that the crate name is usable on crates.io before you rely on `cargo install bzr`.

Checks to run:

```bash
# Fast local check against the registry index
cargo search '^bzr$'

# Optional: use a purpose-built checker that matches crates.io rules
cargo install cargo-avail
cargo avail bzr
```

Things to verify:

- The exact package name is not already taken on crates.io
- The canonical name does not collide with an existing crate
  Hyphens and underscores are treated as equivalent by crates.io
- The binary name is what users should type after install
  For this project that is `bzr`

If `bzr` is already taken, rename the package before publishing. The install command in the README must match the published crate name.

## Version-number convention

Between releases, `Cargo.toml` carries a `-dev` SemVer pre-release suffix
marking the next planned release. By default this is the next **patch**
version — directly after `v0.4.4` ships the project lives at
`version = "0.4.5-dev"` (the `post-release-bump` job applies this
automatically). The suffix is only a placeholder:
the actual release version is chosen at tag time per SemVer based on what
landed, so when breaking changes or new features have accumulated the
release-prep PR bumps to the next minor instead — this is how `0.4.5-dev`
shipped as `0.5.0`. The suffix makes development builds clearly
distinguishable from the most recent release in `bzr --version` output, and
SemVer correctly orders `0.4.5-dev < 0.5.0`. The `crates-io` job in
`release.yml` gates anything containing `-` out of crates.io publishes, so dev
builds cannot accidentally publish.

Each binary embeds the short SHA of the source checkout via
`build.rs`, so `bzr --version` prints `bzr 0.4.0-dev (97e0d35a)` —
two dev builds at different commits show different versions. Linked worktrees
use their own HEAD. An exported source tree or a checkout Git cannot verify
reports `unknown`. Inherited Git repository and object routing does not select
the build identity.
Release builds also carry the SHA (`bzr 0.4.0 (a1b2c3d4)`); this is
purely additional traceability and breaks no automation, since
`installer-smoke` does substring matching and `preflight` reads
`Cargo.toml` directly.

## Security assessment

Before pushing the tag, review the canonical
[GitHub Security Advisories](https://github.com/randomparity/bzr/security/advisories)
inventory. That inventory is authoritative for the project-vulnerability marker below,
but it is not the only advisory surface, and none of the three surfaces in
[Advisory surfaces to review](#advisory-surfaces-to-review) subsumes another — read
all three. The generated release section carries the whole-line marker below,
which is validated before publication. A dependency update
belongs under a separate dependency heading or explicitly says it is
dependency-only; it never replaces the project-vulnerability assessment.

### Advisory surfaces to review

Three surfaces answer three different questions, and each misses what the other two
see. The "does not cover" line on each is the reason no one of them is sufficient
alone. Run `cargo deny` from a checkout of the release commit; the two `gh` queries
are repository-level and do not depend on the checkout.

**1. GitHub Security Advisories — vulnerabilities in `bzr` itself.**

```bash
gh api repos/randomparity/bzr/security-advisories \
  --jq '.[] | "\(.ghsa_id)\t\(.state)\t\(.summary)"'
```

This is the canonical inventory for the `Security assessment:` marker: it lists the
advisories this project has recorded about `bzr`. Empty output is the normal case and
is what supports the no-vulnerability template.

*Does not cover:* dependencies, in any ecosystem; a `bzr` vulnerability nobody has
entered here; or anything your credentials cannot see. An empty list is therefore
evidence about what has been recorded and read, not about whether a fix in this range was
security relevant — a permission-limited read is indistinguishable from a genuinely empty
inventory, so confirm you are reading it as an account that can see this repository's
advisories, and read the second column rather than assuming every row is published. The
generator's commit-subject check (`fix(security)`, `feat(security)`, `RUSTSEC-`, `CVE-`)
is the backstop for a fix that never became an advisory.

**2. Dependabot alerts — GitHub Advisory Database, every ecosystem.**

```bash
gh api --paginate 'repos/randomparity/bzr/dependabot/alerts?state=open&per_page=100' \
  --jq '.[] | "\(.security_advisory.severity)\t\(.dependency.package.ecosystem)\t\(.dependency.package.name)\t\(.dependency.manifest_path)\t\(.security_advisory.ghsa_id)"'
```

This is the only surface that sees the `github-actions` ecosystem, the only one that
reads `fuzz/Cargo.lock` (the `fuzz/` package is excluded from the cargo workspace), and
the only one carrying GitHub Advisory Database entries that have no RustSec equivalent.

*Does not cover:* reachability. Alerts match lockfile entries rather than the resolved
build graph, so a crate that `Cargo.lock` pins but that nothing activates on any target
still alerts — an open alert is not by itself evidence that a released artifact contains
the crate. Nor does an alert say which manifest it came from unless you read it: that is
the `manifest_path` column projected above, and it is what tells a `fuzz/Cargo.lock`
alert apart from a `Cargo.lock` one. Fuzz targets are not released artifacts.

Use the [release advisory reachability triage](docs/release-advisory-triage.md)
to bound dependency kind, package/features, released targets, and lockfile membership
versus activation. It includes the `github-actions` CI/build exposure assessment.
Record the evidence and bounded decision in the release-preparation PR; an unresolved
probe is not an all-clear and alert dismissal remains a separate operator action.

If the alerts query returns `403` with `Dependabot alerts are disabled for this
repository` — GitHub's message for a repository with the setting off — confirm the
setting directly:

```bash
gh api repos/randomparity/bzr/vulnerability-alerts -i | head -1
```

The `-i` is required: without it this endpoint prints nothing at all on success, and the
status you need to read never appears. A **`204 No Content`** status means alerts are
enabled — the `HTTP/2.0` or `HTTP/1.1` prefix is the negotiated protocol version and means
nothing here. A `404` means **either** that they are disabled **or** that your token lacks
admin on the repository — this endpoint requires admin, so a 404 alone does not say
which. If you do not hold admin, ask someone who does rather than treating the review as
blocked.
Enabling alerts is a repository-settings change that needs admin and cannot be done from a
pull request. The advisory review is not complete while this surface is genuinely
unreadable.

**3. `cargo deny check advisories` — RustSec, Cargo tree only.**

```bash
cargo deny --locked check advisories
```

Checks the resolved Cargo dependency graph against the RustSec advisory database. Install
it with `cargo install cargo-deny --version 0.21.0 --locked` if it is not already on the host;
`deny.toml` uses `[advisories] version = 2`. `dependency-policy.yml` already runs `cargo deny check`
on every push and pull request to `main`; running it here confirms the release commit
specifically.

*Does not cover:* anything outside this workspace's Cargo graph. The `github-actions`
ecosystem is invisible to it, `fuzz/` is excluded from the workspace, and an Advisory
Database entry with no RustSec ID has nothing to match against.

It also resolves the graph instead of reading the lockfile, so it can exit 0 while
surface 2 has an open alert naming a crate that `Cargo.lock` pins — when nothing on any
target actually reaches that crate, for instance because the optional feature that would
pull it is never activated. The advisory can be in RustSec and cargo-deny still stay
silent, so read this as a graph-versus-lockfile difference rather than a
database-coverage gap. The disagreement is expected rather than a fault in either tool:
the two are answering different questions, and neither answer is the whole picture.

### Release-body assessment

Use this template when no publicly identified runtime vulnerability in `bzr`
was fixed:

```text
Security assessment: No publicly identified runtime vulnerabilities in bzr were fixed in this release.
```

Whenever the advisory review identifies a qualifying project vulnerability, or
the range contains a flagged commit subject, commit a reviewed
assessment to `docs/release-assessments/vX.Y.Z.md` in the release-preparation PR.
Hold the tag until that assessment lands. Start the file with `### Security`, one blank line, and the applicable marker.
List dependency fixes under a separate heading. For a qualifying project
vulnerability, include each public identifier and its disclosure fields:

```text
Security assessment: Publicly identified runtime vulnerabilities in bzr were fixed in this release.

#### Vulnerability: PUBLIC-IDENTIFIER
- Affected bzr versions: VERSION RANGE
- First fixed version: VERSION
- Runtime impact: IMPACT
- Advisory: https://public-advisory-url
- Upgrade guidance: GUIDANCE
```

Use the fields required by [SECURITY.md](SECURITY.md). The generator reads the
assessment from the tagged commit and validates both the file and the complete
release body. A flagged range without a reviewed file fails generation.
For other ranges the generator uses the default marker unless a reviewed file
exists. Refresh all three advisory surfaces immediately before pushing the tag.

A public identifier that appears after the final
review but before GitHub Release creation is a residual publication race: the
structural validator cannot make the external advisory inventory atomic with
publication. Update the published release notes promptly if this occurs.

The release validator intentionally accepts a bounded Markdown subset in the
candidate release body. Do not use literal angle brackets, square brackets,
ampersands, backslashes, or backticks there, and do not use fenced-code marker lines made
from three or more backticks or tildes. Historical release sections remain outside this
check. A vulnerability heading must contain exactly one visible ASCII public
identifier token; Markdown wrappers and optional ATX closing hashes are not
accepted.

`N/A` is for an external compliance questionnaire only, and is truthful only
when there are no release notes, no publicly known qualifying project
vulnerabilities, or users cannot practically update the software themselves.
`bzr` normally publishes release notes and users can update it, so a normal
release that fixes no qualifying vulnerability uses the exact no-vulnerability
marker above, never `N/A`.

After creating the annotated tag locally but immediately before pushing it, refresh
the advisory inventory and validate the exact candidate release body. Replace
`X.Y.Z` with the candidate version. The trap removes the temporary file when the
subshell completes, without replacing the caller's EXIT trap. Install the pinned
generator with `cargo install git-cliff --version 2.14.1 --locked`; the script
refuses any other version so local and tag-triggered generation cannot drift.

```bash
(
  set -euo pipefail
  TAG=vX.Y.Z
  PREV=$(git describe --tags --abbrev=0 "${TAG}^")
  section_file=$(mktemp)
  notes_file=$(mktemp)
  trap 'rm -f "$section_file" "$notes_file"' EXIT
  bash tools/generate-changelog-section.sh "$TAG" "$PREV" >"$section_file"
  tail -n +2 "$section_file" >"$notes_file"
  test -s "$notes_file"
  bash tools/check-release-security-notes.sh "$notes_file"
)
```

If the final refresh or validator finds a problem before tag push, correct the
release-preparation changes and repeat the final refresh and validation before
pushing a tag. If the tag-triggered validation fails or a required correction
is discovered after the tag is public, do not move or reuse that tag. First
determine whether crates.io or another channel partially published the original
version and clearly mark any partial GitHub Release. Correct the notes, then
cut a new patch version. Package publication waits for the GitHub Release and
installer smoke, so a tag whose release-note validation failed publishes no
package.

## Release checklist

1. Update the version in `Cargo.toml` to match the tag exactly,
   stripping the `-dev` suffix that lives on `main` between releases:
   - Stable: `version = "0.2.0"` for tag `v0.2.0` (was `0.2.0-dev`)
   - Release candidate: `version = "0.2.0-rc5"` for tag `v0.2.0-rc5`
   - Beta / alpha: same pattern (`0.3.0-beta.1`, etc.)

   Cargo's semver supports prerelease identifiers, and `bzr --version` reads from `Cargo.toml`, so keeping the two aligned means the binary always reports the same string as the tag the user installed. The `installer-smoke` job in `release.yml` validates this on every tag push by comparing the running binary's `--version` output against the Cargo.toml field (substring match — the git-SHA suffix from `build.rs` does not affect it). Prerelease tags are not published to crates.io — the `crates-io` job's `if: !contains(github.ref_name, '-')` gates them out.

   From the checkout root, run `bash tools/refresh-version-locks.sh` after editing the version.
   It changes only the local `bzr` version in `Cargo.lock` and the separate `fuzz/Cargo.lock`,
   preserving all dependency edges, then validates both workspaces with `cargo metadata --locked`.
   Inspect `git diff -- Cargo.lock fuzz/Cargo.lock`: only the `bzr` version lines should change.
   A validation failure stops the operation; inspect the error and version edits before retrying.
   Avoid `cargo update -p bzr` for a version-only bump: it can move compatible dependency edges.

   Set `agent-skills/VERSION` to the exact same version, including any prerelease suffix.
   Review and synchronize every authored-against version claim in `agent-skills/README.md`
   and under `content/skills/` to that version. From the checkout root, run
   `sh agent-skills/tests/version-check.sh` before staging. It must pass before committing.
   If it reports a stale or missing claim, correct the claim and rerun the check.

2. If `rust-version` changed, update the MSRV badge in `README.md` and the "Requires Rust X+" line in the "From source" install section.
3. Verify installation docs still match the published crate name. The release workflow
   generates the dated `CHANGELOG.md` section and GitHub release notes from conventional
   commits after the tag is pushed.
4. Run the release checks locally:

```bash
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo build --release
cargo publish --dry-run
```

5. Commit the release changes on a `release/vX.Y.Z-prep` branch:

```bash
git checkout -b release/vX.Y.Z-prep
git add Cargo.toml Cargo.lock fuzz/Cargo.lock agent-skills content
git commit -m "chore: bump version to X.Y.Z"
git push -u origin release/vX.Y.Z-prep
```

The project blocks direct pushes to `main` (a pre-commit-style guardrail mirrored by the `Never push directly to main` rule). Release prep follows the same PR-based flow as feature work — see the v0.2.0 lineage (`git log --first-parent v0.2.0` shows the tag landed on `Merge pull request #131 from randomparity/release/v0.2.0-prep`).

6. Open a `release: prep vX.Y.Z` PR against `main`. Wait for CI to go green,
   then merge it. The resulting merge commit on `main` is what you tag.

7. Run the `Functional Tests` GitHub Actions workflow on `main` and wait for
   success before tagging. It executes `tests/functional/run-all-versions.sh`
   against the real Bugzilla bz50, bz52, and bz53 containers.

8. Tag the merge commit locally:

```bash
git checkout main
git pull --ff-only origin main
git tag -a vX.Y.Z -m "bzr vX.Y.Z"
```

9. Refresh the advisory inventory — re-run all three surfaces in
    [Advisory surfaces to review](#advisory-surfaces-to-review) — then run the
    generated-note and security-assessment validation command above.
    Resolve any validator result before continuing; an open Dependabot alert is handled
    per the judgement note in that section, not by this step. If correcting the release-preparation
    changes moves the release commit, delete the unpublished local tag and create
    it again on the corrected merge commit.

10. Push the validated tag:

```bash
git push origin vX.Y.Z
```

Pushing the tag starts `release.yml`. It checks the tag against `Cargo.toml`,
builds the platform archives, runs the packaged replay, creates the GitHub
Release and runs installer smoke. Only stable tags that pass those checks
publish to crates.io and update Homebrew.

## What automation does

### GitHub release binaries

Pushing a `v*` tag triggers `.github/workflows/release.yml`, which:

- Generates manpages once via `cargo run -p xtask -- man` and shares them across all targets
- Builds release binaries for supported platforms
- Packages each binary with `LICENSE`, `README.md`, and `man/man1/*.1` into a tarball or zip
- Builds `.deb` packages for `x86_64`, `aarch64`, and `ppc64el` Linux targets
- Builds `.rpm` packages for `x86_64`, `aarch64`, `ppc64le`, and `s390x` Linux targets
- Runs `lintian` and `rpmlint` (warn-only) on the resulting packages
- Smoke-tests `dpkg`/`dnf` install of the x86_64 packages in containers
- Replays the full canonical suite on the packaged Linux x86_64 GNU executable
  in a read-only job for both stable and prerelease tags
- Generates a `SHA256SUMS` file covering every artifact (tarballs, zips, `.deb`, `.rpm`) for download verification
- Stages `install.sh` and `install.ps1` as release assets, with the release
  tag baked into the `BZR_VERSION` default
- Runs an `installer-smoke` job after the release that re-runs each script
  against the real GitHub Releases CDN (Ubuntu and Windows runners) and
  verifies `bzr --version` matches the released tag
- Creates a GitHub Release for the tag with all artifacts attached

If you change runtime dependencies (e.g., add a new linked native library), update the
`depends`/`requires` fields in `[package.metadata.deb]` and
`[package.metadata.generate-rpm]` in `Cargo.toml`. The defaults declare `libc6`,
`libdbus-1-3` (Debian) and `glibc`, `dbus-libs` (RPM) for the keyring backend.

To regenerate manpages locally:

```bash
make man    # writes to man/man1/
```

On the first run, `make man` may refuse to overwrite files in `man/man1` if it
cannot verify that it generated them. See the [manpage guide](docs/dev/manpages.md)
for how to move the old directory aside or generate into a fresh one.

### Homebrew tap

Apple Silicon release binaries and Homebrew bottles support **macOS 15
Sequoia or newer**. Issue #884's explicit maintainer decision raised the
previous Sonoma floor; see [ADR 0083](docs/adr/0083-macos-sequoia-release-floor.md).
The build and bottle jobs use the explicit native arm64 `macos-15` runner,
the oldest supported hosted arm64 runner. The release build sets
`MACOSX_DEPLOYMENT_TARGET=15.0`; Homebrew generates `arm64_sequoia` naturally.
Do not retag a newer bottle to claim support for an older OS.

When changing this runner or deployment target, inspect the actual binary
with `xcrun vtool -show-build` and `otool -L`, then validate bottle creation,
JSON merge and a clean normal bottle install on the supported floor and a
newer macOS version. Check the installed version, binary checksum and
Homebrew's `poured_from_bottle` receipt; a source fallback does not establish
bottle compatibility. A deployment target alone is not runtime proof.

The `homebrew` job in `release.yml` runs after the `release` job and every
`installer-smoke` leg succeed, on stable (non-prerelease) `v*` tags only
(`if: !contains(github.ref_name, '-')`). It first checks the version in
`Formula/bzr.rb`. A newer version triggers a logged skip. A missing or
malformed version fails the job so you can check the tag and repair the
tap. For a newer or equal release tag, the job proceeds as follows.

- Downloads the just-published release tarballs for macOS arm64 and Linux
  x86_64/aarch64
- Computes their SHA256 sums (and the GitHub source-tarball sum for the
  Intel-Mac source-build branch of the formula)
- Renders `homebrew/bzr.rb.template` into `Formula/bzr.rb` in
  [`randomparity/homebrew-tap`](https://github.com/randomparity/homebrew-tap)
- Commits and pushes the bumped formula

The `bottles` job then installs that formula with `--build-bottle`, creates
the platform bottles and uploads their archives. `bottles-merge` combines
their JSON into the tap's bottle block. Both jobs check their own tap
checkout and skip bottle work unless the formula matches the tag exactly.
If a competing update causes a push rejection, retry the failed job to
check the new tap version. Do not force the push.

This job needs a `HOMEBREW_TAP_TOKEN` repo secret — a fine-grained PAT with
`Contents: Write` on `randomparity/homebrew-tap`. See
[`homebrew/README.md`](homebrew/README.md) for one-time tap setup.

The bump used to live in a separate `update-homebrew.yml` workflow that
triggered on `release: published`, but events emitted by the default
`GITHUB_TOKEN` do not fire downstream workflows (a GitHub Actions
safeguard against workflow recursion). v0.2.0's tap bump never ran as a
result, and the workflow was folded into `release.yml` here so the bump
runs directly in the release pipeline rather than waiting on a release
event that never arrives.

**Future goal:** publish to `homebrew-core` so users don't need a custom tap. Defer
until `bzr` has a stable track record across multiple releases.

### Packaged replay and recovery

Check **Replay packaged Linux candidate** for the tag and archive SHA-256,
checkout commit, pinned bzr-live revision, executable version and SHA-256, and
four successful boundaries. The job downloads this run's
`bzr-x86_64-unknown-linux-gnu` artifact. It extracts the executable from
`bzr-<tag>-x86_64-unknown-linux-gnu.tar.gz` and passes its absolute path to
`make live-canonical`. Release rechecks the staged archive digest before upload.

Missing evidence, failure, cancellation, a skipped replay or a changed archive
blocks the release and its publishers. Inspect the first failed stage. For a
transient error, rerun verification and dependent jobs. If the artifact expired
or changed, rerun the build and replay together before release creation.
A weekly run or local rebuild cannot replace this proof.

To rehearse without publishing, use a fresh disposable checkout of the build
commit on Linux x86_64 GNU with local Docker, Compose and uv. Put the matching
tarball in `artifacts/` at the checkout root. To build that tarball locally,
follow step 5 of the [rehearsal plan](docs/workflow/plans/2026-12-29-release-live.md#steps)
through packaging. It sets `CARGO_TARGET_DIR="$PWD/target"` before building.

```bash
set -euo pipefail
GITHUB_SHA=$(git rev-parse HEAD)
GITHUB_REF_NAME="v$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
GITHUB_OUTPUT=$(mktemp)
export GITHUB_SHA GITHUB_REF_NAME GITHUB_OUTPUT
python3 -B tests/live/packaged.py replay
TESTED_SHA256=$(sed -n 's/^sha256=//p' "$GITHUB_OUTPUT") python3 -B tests/live/packaged.py check
```

Changing the staged archive must make `packaged.py check` fail.

### crates.io publish

The `crates-io` job in `release.yml` runs after the `release` job and every
`installer-smoke` leg succeed, on stable `v*` tags only. The `preflight` job
has already verified the tag version matches `Cargo.toml`. The job:

- Runs `cargo publish --dry-run --locked`
- Publishes with `cargo publish --locked`

If `release` or any `installer-smoke` leg fails, neither `crates-io` nor
`homebrew` runs, so crates.io and the Homebrew tap are not updated. A smoke
failure still leaves the GitHub Release public, because `release` creates it
first. Mark it as partial as described in the security assessment section
above. Before recovering a skipped `crates-io` job, confirm that the exact
version is still unpublished.

- **The tag includes Check tap version.** After fixing a transient failure,
  [re-run the failed jobs][reruns].
  GitHub re-runs dependent publishers. This is safe for the tap even
  after a newer release. Verify the crate published. For a superseded
  release, close any obsolete post-release bump PR without merging it
  and skip the manual replacement described below.
- **The tag predates the guard or the retry window has closed.** Re-runs
  use the original commit. Do not retry an unguarded run against a newer
  tap. From a clean checkout of that exact stable tag, first verify the
  tag matches `Cargo.toml`, the release succeeded and each installer smoke
  check passed. For tags with packaged replay, confirm its success and match
  its archive digest to the published checksum. Stop if verification is
  incomplete. With crates.io
  publish credentials, run `cargo publish --dry-run --locked` and,
  if it succeeds, `cargo publish --locked`.

`make check-release-workflow` tests the tap guard and publication ordering
locally ([ADR 0140](docs/adr/0140-gate-package-publication-on-release-verification.md),
[ADR 0162](docs/adr/0162-tap-version-guard.md)).

[reruns]: https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs

This job requires the repository secret `CARGO_REGISTRY_TOKEN`.

Create the token from crates.io and store it in GitHub Actions secrets as:

- `CARGO_REGISTRY_TOKEN`

## Recommended release order

1. Open and merge the `release/vX.Y.Z-prep` PR to `main`
2. Run the `Functional Tests` workflow on `main` and wait for success
3. Pull `main` locally and tag the merge commit (`git tag -a vX.Y.Z -m "bzr vX.Y.Z"`)
4. Refresh the advisory inventory (all three surfaces in
   [Advisory surfaces to review](#advisory-surfaces-to-review)) and run the
   generated-note and security-assessment validation command above.
5. Push the validated tag (`git push origin vX.Y.Z`)
6. Confirm `release.yml` succeeds through preflight, manpages, build, packaged-live,
   release, installer smoke and the stable-only publishers.
7. Confirm the `crates-io` job published the crate (stable tags only)
8. Verify installation from crates.io:

```bash
cargo install bzr --version X.Y.Z --locked
bzr --version
```

9. The `post-release-bump` job in `release.yml` will automatically
   open a `chore/bump-to-vX.Y.Z'-dev` PR after the `release` and
   `installer-smoke` jobs succeed (stable releases only — pre-release
   tags skip this step). The auto-PR:
   - Bumps `Cargo.toml` from the just-released `X.Y.Z` to the next
     **patch** version with a `-dev` suffix (e.g. `0.4.0` →
     `0.4.1-dev`). Patch is the safest default; if the next planned
     release is a minor or major bump (e.g. `0.4.0` → `0.5.0-dev`),
     edit the version on the PR before merging.
   - Updates only the local `bzr` version in both lockfiles via `tools/refresh-version-locks.sh`
     and verifies both workspaces with `cargo metadata --locked`.
   - Generates the dated release section from conventional commits and inserts it at
     the top of `CHANGELOG.md`.

   **CI on the auto-PR.** Pull requests opened by `GITHUB_TOKEN` do
   not trigger downstream `pull_request` workflows (the same
   safeguard that pushed the homebrew bump back into `release.yml`).
   The auto-PR's body contains a kick-off recipe — push an empty
   commit, or run the suite locally — so CI signal is available
   before merge. The bump itself is a 3-line diff, so the local-run
   path is usually fastest.

   If for any reason the job fails or the auto-PR is closed without
   merging, open a hand-crafted bump PR following the same shape
   (`chore: bump version to X.Y.Z'-dev after vX.Y.Z release`).
   `main` carrying the released version (no `-dev`) past a release
   is not catastrophic — the next release-prep PR will still land
   cleanly — but it does mean dev builds reuse the released version
   in `bzr --version`.

## If publish fails

- If crates.io rejects the name, rename the package and update the install docs
- If crates.io rejects the version, bump the version and retag
- If the tag does not match `Cargo.toml`, update one or the other so they match exactly

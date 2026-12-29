# Gate publication on the packaged executable

## Problem

A weekly replay cannot cover the archive waiting to ship. #1520 requires the
full #1518 replay before creating a GitHub Release on both stable and prerelease
tags. [ADR 0298](../../adr/0298-release-live.md) separates testing from upload.

## Global Constraints

Keep the seven release targets, stable release compiler, vendored Linux bottle
keyring, tag/version check, attestations, installer smoke, release-note checks,
functional matrix and ADR 0140 publisher policy. Use the existing Ubuntu, Docker,
Python, uv and pinned action setup. Keep the pinned fixture and private state
lifecycle of the canonical runner. No remote tag or publication in rehearsal.

## Design and success

1. After the build matrix, a read-only job downloads the named Linux x86_64 GNU
   artifact from the current workflow run. Derive the tarball and sole regular
   executable member from the pushed tag. Copy only that file to private storage.
2. Pass its absolute path to the existing canonical runner. Require its successful
   exit and completion marker. Record the tag, tarball SHA-256, checkout commit,
   fixture revision, executable version and SHA-256 alongside the replay report.
   Emit the archive digest as a job output only on success.
3. Make Release depend on the replay. Compare the staged file against that output
   before invoking the release command, including on partial reruns. The existing
   release and installer dependencies then gate package publishers. Keep the
   original download pattern. There is no CLI change or ownership transition.
4. Exercise the gate offline and with a disposable Linux replay. Extend the
   workflow guard to detect broken ordering and document recovery.

## Failure model

- Actors and deployments
  - Maintainers push version tags and retry GitHub Actions jobs.
  - Developers rehearse locally without publishing.
- Invariants and assets at stake
  - Missing, failed, cancelled, skipped or mismatched proof stops publication.
  - Preserve release bytes, publishing credentials and fixture privacy.
- Accepted failure classes
  - An unavailable fixture or expired artifact delays release to preserve proof.
- Covered elsewhere
  - ADR 0297 owns canonical coverage and candidate checks.
  - ADR 0140 owns installer ordering and stable-only package publishers.

## Threat model

- Added boundaries
  - Actions transfers a build artifact to the replay and a digest to Release.
  - A selected archive member runs against a fresh pinned fixture.
- Widened boundaries
  - None. The existing Release job compares bytes without running the candidate.
- Actors and controls
  - Trust the tagged source, build and GitHub job isolation. Treat the downloaded
    selection and rerun output as fallible. Use same-run lookup, check target,
    version, commit and digest, and reject missing or ambiguous input.
  - Keep fixture and executable processes in the read-only job. Expose only
    bounded runner diagnostics and identity, with no uploaded fixture state.
- Outside scope
  - A compromised release maintainer or runner could replace the workflow
    itself. Repository access and platform isolation remain their owners.

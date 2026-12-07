# Gate package publication on the verified release (#1079)

Decision record: [ADR 0140](../../adr/0140-gate-package-publication-on-release-verification.md).

## Problem

A `v*` tag push starts two workflows. `release.yml` builds, creates the GitHub
Release, then runs `installer-smoke` (Ubuntu `install.sh`, Windows
`install.ps1`) against that release. `publish-crates.yml` runs in parallel and
publishes to crates.io without waiting for any of it. Inside `release.yml`,
`homebrew` needs only `release`, so the tap bump (and its `bottles`,
`bottles-merge` consumers) can run while installer smoke is failing. A broken
release can therefore reach crates.io, where a version is immutable, and the
Homebrew tap.

## Scope

Change surface (frozen in the issue's WORK:SCOPE):

- `.github/workflows/release.yml`: add job `crates-io` carrying the former
  publish job's checkout (`persist-credentials: false`), dbus install,
  toolchain pin, dry-run, and `CARGO_REGISTRY_TOKEN` publish step unchanged,
  with `needs: [release, installer-smoke]`, the stable-only `if`, and
  `permissions: contents: read`. Change `homebrew` to
  `needs: [release, installer-smoke]`. No other job changes.
- `.github/workflows/publish-crates.yml`: removed. Its tag/`Cargo.toml` check
  duplicates `preflight`, which gates every job in `release.yml`.
- `tools/check-release-workflow-gates.sh` and its fixture tests, run by a new
  `make check-release-workflow` target inside `make lint`.
- Runbooks: `RELEASING.md` (ordering, crates.io section, checklist, recovery
  note), `docs/release-advisory-triage.md` (publish link and job name),
  `AGENTS.md` (native-dependency workflow list).

Ownership transition: publication ordering moves from two independent
workflows to one job graph in `release.yml` (criteria 1-2). Caller migration:
the runbooks above. Obsolete path removed: `publish-crates.yml`. No
compatibility path is kept. Historical specs and CHANGELOG entries that name
the old workflow stay untouched.

Not in scope: installer-smoke semantics (#1078), trusted publishing (OIDC),
`post-release-bump` ordering, and any live release, dispatch, or tag push.

## Gate semantics

GitHub skips a job whose `needs` contains a failed, cancelled, or skipped job
unless its `if` uses a status function. `needs: installer-smoke` waits for
every matrix leg. A job-level `continue-on-error` makes a failed job count as
successful for its dependants. So a publisher runs only when `release` and
both smoke legs succeeded, provided neither it nor any job upstream of it uses
`always()`, `failure()`, `cancelled()`, or `success()`, and no upstream job
sets a job-level `continue-on-error` other than `false`.

The check script enforces, reading YAML only:

1. `release.yml`'s `on:` block is exactly a push of `v*` tags.
2. A publisher is a job in `release.yml` referencing
   `CARGO_REGISTRY_TOKEN` or `HOMEBREW_TAP_TOKEN` through `secrets.` or
   `secrets['…']`, using `secrets: inherit` or `toJSON(secrets`, or running
   `cargo [+toolchain] publish` without `--dry-run` or on a line that chains
   commands. At least one exists, and no such line sits outside `jobs:`.
3. Each publisher's `if` is exactly `${{ !contains(github.ref_name, '-') }}`.
4. Each publisher's transitive `needs` include `preflight` (the only
   tag/version check), `release`, and `installer-smoke`, every name resolves
   to a job, no upstream job's `if` uses a status function, no upstream job
   sets a job-level
   `continue-on-error` other than `false`, and no step of `preflight`,
   `release`, or `installer-smoke` sets one (warn-only steps elsewhere, such
   as the build job's package lint, stay allowed).
5. No other `*.yml`/`*.yaml` workflow contains a publisher line.
6. Multi-line `needs`/`if` forms and job keys other than a bare `  name:`
   line (trailing comment or whitespace, quoted keys) are rejected as
   unsupported.

Errors name the file, job, and violated rule; the script exits 1.

## Failure model

1. Actors and deployments
   - Maintainer pushing a `v*` tag on `randomparity/bzr`; GitHub-hosted runners.
   - Contributor or agent editing workflows, checked by `make lint`.
2. Invariants and assets at stake
   - An immutable crates.io version and the public Homebrew tap formula.
   - `CARGO_REGISTRY_TOKEN` and `HOMEBREW_TAP_TOKEN` stay in the jobs that hold
     them today, with unchanged job permissions.
   - Prerelease tags publish to neither channel.
3. Accepted failure classes
   - A crates.io packaging error surfaces after the GitHub Release exists:
     unchanged from today, where the publish workflow ran independently.
   - The check reads only this repository's single-line YAML style; other
     forms fail closed with an "unsupported" error.
   - A workflow rerun after a publisher succeeded can retry a publish; crates.io
     rejects a duplicate version, as today.
   - No PR-time CI job runs `make check-release-workflow`: `ci.yml` is outside
     this change's surface, so the check runs through `make lint` only
     (follow-up candidate: add it beside the guardrails `ci.yml` already runs).
4. Covered elsewhere
   - Installer smoke correctness: #1078 / `installer-smoke`.
   - Tag/`Cargo.toml` agreement: `preflight`.
   - Workflow syntax and security lint: actionlint and zizmor, run by hand
     (no repository gate runs them; follow-up candidate).

## Threat model

- Boundaries: the publishing secrets enter only the `crates-io`, `homebrew`,
  and `bottles-merge` jobs; no boundary is added or widened. The moved job's
  checkout keeps `persist-credentials: false` and `contents: read`.
- Actors: a maintainer with tag-push rights is trusted; a pull-request author
  cannot reach these jobs because the workflow triggers only on tag pushes,
  which check 1 keeps true.
- Controls: GitHub's job-dependency skip semantics, enforced by checks 3-5.
  Moving the job inside `release.yml` removes no control: `preflight` already
  verifies the tag version before any job runs.
- Out of scope: compromise of a maintainer account or of a pinned action.

## Success

- Against origin/main's workflows the check exits 1, naming `homebrew`,
  `bottles-merge`, and `publish-crates.yml`; against the branch it exits 0.
- Each fixture mutation in the test script is rejected for its stated reason.
- actionlint is clean; zizmor reports only the informational
  `use-trusted-publishing` already present at baseline, now on the moved step.

## Validation

- `make check-release-workflow` (focused fixture tests plus the live workflows),
  also run once under mawk 1.3.4 and gawk in an `ubuntu:24.04` container.
- Red-before: the check run on the workflows from `git show origin/main`.
- `actionlint .github/workflows/release.yml` and
  `zizmor --offline .github/workflows/release.yml`.
- `make check-shell`, `make lint`, `make test`, and `make functional-test`.

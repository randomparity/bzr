# Release publication gate (#1079) implementation plan

Goal: crates.io and Homebrew publication run only after the GitHub Release and
every installer-smoke leg succeed, enforced by a lint-time check.

Architecture: the crates.io publish job moves into `release.yml` beside
`homebrew`; both need `[release, installer-smoke]`. A bash/awk script reads the
workflow YAML and fails when a publisher lacks those gates. Spec:
`docs/workflow/specs/2026-12-07-release-publication-gate-1079-design.md`;
decision: ADR 0140.

Tech stack: GitHub Actions YAML, bash 3.2-compatible shell (macOS `/bin/bash`
is first on PATH locally), POSIX awk (verified on BSD awk, mawk 1.3.4, gawk),
GNU make.

Expected implementation size: 400–440 changed lines (M) — two tool scripts
(~105 + ~180), ~35 workflow lines added and the 52-line publish workflow
deleted, ~8 Makefile lines, ~50 runbook lines.

## Global Constraints

- No live publish, release execution, workflow dispatch, tag push, or
  permission/secret change. Fixtures use fake publisher markers only.
- Keep every moved action pin, `persist-credentials: false`, `contents: read`,
  the `libdbus-1-dev pkg-config` install, the dry-run step, and the
  `CARGO_REGISTRY_TOKEN` reference byte-identical.
- Do not change installer-smoke steps (#1078) or `post-release-bump`.
- Shell: `shellcheck -s bash` and `shfmt -d -ln bash -i 2` clean (both run
  over `tools/*.sh` by `make check-shell`); no bash-4 features
  (`declare -A`, `mapfile`, `[[ -v ]]`).
- Lines at most 100 characters. Do not edit `docs/adr/README.md`.
- Conventional Commits; product-neutral scopes (`ci`, `docs`).

## File map

| File | Change | Owns |
| --- | --- | --- |
| `.github/workflows/release.yml` | modify | all publication jobs and their gates |
| `.github/workflows/publish-crates.yml` | delete | (obsolete independent publisher) |
| `tools/check-release-workflow-gates.sh` | create | the gate rules |
| `tools/check-release-workflow-gates-tests.sh` | create | fixture proof of each rule |
| `Makefile` | modify | `check-release-workflow` target in `lint` |
| `RELEASING.md`, `docs/release-advisory-triage.md`, `AGENTS.md` | modify | runbooks |

## Task 1: Gate check and publisher move

Interfaces: produces `make check-release-workflow` and
`bash tools/check-release-workflow-gates.sh [workflows-dir]` (exit 0 with
`release workflow gates: OK`, exit 1 with `ERROR:` lines on stderr). Task 2's
runbook text names the target and the `crates-io` job.

Verification:

- Contract: publishers wait for release and installer smoke, keep the
  stable-only guard, and exist only in tag-triggered `release.yml`.
  Mode: focused-test. Test: `tools/check-release-workflow-gates-tests.sh`
  (the "the repository workflows" case plus the mutation cases in step 3). Red: before
  the workflow edit, `bash tools/check-release-workflow-gates.sh` exits 1 naming
  `publish-crates.yml`, `homebrew`, and `bottles-merge`. Green:
  `make check-release-workflow` prints both OK lines.
- Contract: moved job is otherwise unchanged and the workflow is valid.
  Mode: focused-test. Red: none expected — a non-regression check against the
  clean baseline (actionlint 1.7.12, zizmor 1.29.0 at 7f267da2). Green:
  `actionlint .github/workflows/release.yml` prints nothing, exit 0;
  `zizmor --offline .github/workflows/release.yml` reports exactly one
  informational `use-trusted-publishing` on `cargo publish --locked`.

Steps:

1. Create `tools/check-release-workflow-gates.sh` (bash 3.2, awk only). It
   takes an optional workflows directory (default `.github/workflows`), scans
   every other `*.yml`/`*.yaml` for publisher lines, compares `release.yml`'s
   `on:` block with the exact `v*` tag trigger, and runs one awk pass over the
   `jobs:` map recording each job's single-line `needs`, `if`, and job-level
   `continue-on-error`, and whether it is a publisher. For each publisher it
   checks the exact stable guard, walks upstream `needs` breadth-first, and
   reports unknown jobs, status functions, `continue-on-error` other than
   `false`, and a missing `release` or `installer-smoke`. Each violation prints
   `ERROR: <file> <rule>` to stderr; any violation exits 1, otherwise it prints
   `release workflow gates: OK`.
2. Run `bash tools/check-release-workflow-gates.sh`. Expect exit 1 naming
   `publish-crates.yml`, `homebrew`, and `bottles-merge`.
3. Create `tools/check-release-workflow-gates-tests.sh`: build an inert
   fixture `release.yml` (jobs `release`, `installer-smoke`, `crates-io`,
   `homebrew`, `bottles`, `bottles-merge` with fake `echo` steps and the two
   secret references) plus a `ci.yml` holding only `cargo publish --dry-run`.
   Assert allowed: the fixture, the repository workflows, and
   `continue-on-error: false` upstream. Assert rejected, each with its message
   substring: crates-io or homebrew without `installer-smoke`; a publisher
   `if` with `always()` or without the guard; `if: always()` or a
   matrix-expression `continue-on-error` on `installer-smoke`; a real
   `cargo publish` or `HOMEBREW_TAP_TOKEN` in another workflow; an added
   `workflow_dispatch` or a branch trigger; no publisher; block-style `needs`;
   an unknown upstream job; a missing `release.yml`.
4. Add to `Makefile` after `check-release-security-notes`, and add
   `check-release-workflow` to `.PHONY` and to the `lint` prerequisites after
   `check-release-security-notes`:

````make
check-release-workflow: ## Verify package publishers wait for release and installer smoke
	bash tools/check-release-workflow-gates-tests.sh
	bash tools/check-release-workflow-gates.sh .github/workflows
````

5. In `.github/workflows/release.yml`, add job `crates-io` (name
   `Publish to crates.io`) before `homebrew`, copying the former
   `publish-crates.yml` job's checkout, dbus install, toolchain, dry-run, and
   publish steps byte-for-byte without its tag/version step, with
   `needs: [release, installer-smoke]`, the stable `if`, `runs-on:
   ubuntu-latest`, and `permissions: contents: read`. Change `homebrew` to
   `needs: [release, installer-smoke]` and extend its comment to cite ADR 0140.
   Then `git rm .github/workflows/publish-crates.yml`.
6. Run `make check-release-workflow`, actionlint, zizmor, and
   `make check-shell`; expect the green results above (host shellcheck 0.12.0
   may also report pre-existing SC2337 in `tests/functional/`, not in these
   files).
7. Commit: `ci(release): gate package publication on installer smoke`.

Rollback: revert the commit; no external state is touched.

## Task 2: Runbooks

Interfaces: consumes the `crates-io` job name and `make check-release-workflow`
from Task 1.

Verification:

- Contract: runbooks describe the new ordering. Mode:
  task-test-not-applicable — the changed surface is human-readable prose with no
  executable consumer; `rg -n 'publish-crates' RELEASING.md AGENTS.md
  docs/release-advisory-triage.md` must list only the triage note's
  historical mention.

Steps:

1. `RELEASING.md`: the `-dev` paragraph names the `crates-io` job; the
   tag-public recovery paragraph states that a failed release or smoke
   publishes no package; the checklist prerelease note names the `crates-io`
   job; the tag-push paragraph describes one workflow; the Homebrew paragraph
   says it waits for every `installer-smoke` leg; the crates.io section
   describes the job, its skip-on-failure behaviour, rerun recovery, and
   `make check-release-workflow` with a link to ADR 0140; release-order steps 6
   and 7 show `installer-smoke → crates-io and homebrew`.
2. `docs/release-advisory-triage.md`: replace the publish-workflow link with a
   note that the release workflow publishes the crate (older commits used
   `publish-crates.yml`); rename the token holder to the crates-io job.
3. `AGENTS.md`: drop the `publish-crates.yml` bullet and note the
   `crates-io` job under `release.yml`.
4. Run the `rg` above, then commit `docs(release): describe gated publication`.

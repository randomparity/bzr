# Dependency-policy toolchain pin (#958)

## Problem and authority

The dependency-policy action comment says `stable` although its action hardcodes Rust 1.89.0.
Issue #958 requests verifiable immutable provenance and an accurate version comment.
The operator approved replacing the pin with `d92bbbb03544f480ed5c7ba4b54020e4ed2c4f65`
on 2026-12-01 while preserving MSRV. The frozen scope is the issue's `WORK:SCOPE`
annotation `q958-43dc4c97`.

## Design and scope

Change only the action SHA/comment in `.github/workflows/dependency-policy.yml`.
The workflow continues to own this invocation; toolchain and package policy ownership stays put.
No caller migration, new interface, permission, credential, or lockfile change is needed.
Other actions (including #951), Rust/MSRV, package policy/locks, and upstream implementation
remain with their approved owners (maintainers/Dependabot, maintainers, dependency maintenance,
and dtolnay/rust-toolchain respectively).
The approved exact-pin replacement is settled; no architectural alternative warrants an ADR.

Inspect the upstream endpoint `action.yml` files directly: the histories diverge, so the
GitHub compare patch alone is insufficient. Verify commit signatures, fixed toolchain value,
download destinations, shell construction, and new runtime behavior before adoption.
The new action keeps 1.89.0, quotes toolchain values passed through env, constructs flags as
arrays with glob expansion disabled, retries recognized checksum-update failures at most five
times, and adds `--force-non-host`. Its rustup download hosts remain unchanged.

## Success and validation

The workflow uses the approved full SHA with `# 1.89.0`; root `rust-version` and local channel
remain unchanged. Upstream signature and endpoint review evidence accompanies the PR.
A temporary focused structural assertion fails against the original reference, passes against
the replacement, and fails again under controlled reversion; restore the candidate afterward.
Run actionlint and authenticated online zizmor on the changed workflow. Run root cargo-deny,
locked fuzz metadata, and fuzz cargo-deny with its existing unmatched-skip allowance.
Run repository lint, unit/integration tests, and a real-container functional run; distinguish
local checks from GitHub CI. No new CLI phase is needed because runtime behavior is unchanged.

## Failure model

1. Actors and deployments: maintainers and GitHub's Ubuntu dependency-policy job, with local
   macOS verification; upstream action code executes on the CI runner.
2. Invariants and assets: retain Rust 1.89.0, immutable action identity, read-only workflow
   permissions and disabled checkout credential persistence; root and fuzz policy checks
   must still succeed.
3. Accepted failures: transient upstream network/service outages stop verification and require
   retry with evidence; this change does not promise service availability.
4. Other owners: upstream rustup/action implementation remains dtolnay's responsibility;
   unrelated action pins and package policy remain the approved exclusion owners' work.
   These exclusions do not excuse a regression introduced by the selected action.

## Threat model

1. Boundary inventory: existing GitHub workflow-to-upstream-action execution is replaced,
   with no new boundary or wider permissions. The action's rustup downloads cross the
   existing runner-to-Rust-distribution boundary; hosts remain unchanged.
2. Actor model: maintainers authorize the SHA; GitHub supplies runner/action content;
   dtolnay and Rust distribution operators supply trusted executable artifacts. Pull request
   authors do not supply this action's toolchain value, targets or components.
3. Controls: the full SHA fixes action identity; signed commit metadata, endpoint review and
   online zizmor check provenance. Existing contents-read and disabled credential persistence
   remain. Rustup retains HTTPS and checksum checks; the new checksum-update retry is bounded
   to five attempts. Quoted environment values and argument arrays avoid shell interpretation.
   The fixed version contains no secret; this change introduces no credential or log payload.
4. Out of scope: compromised trusted GitHub/Rust distribution infrastructure and upstream
   implementation maintenance remain platform/upstream responsibilities. Pinning does not
   claim to eliminate these existing trust assumptions; a detected action regression blocks PR.

## Rollback

Revert the single workflow reference change if CI cannot execute the action as reviewed.
Keep the original evidence explicit; reverting restores the ancestry warning rather than fixing it.

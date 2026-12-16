# Preserve version-only lockfile graphs (#1043)

## Problem and authority

Scope: #1043, WORK:SCOPE q1043-ba679744. Both release preparation and the automated
post-release bump must retain the dependency graph of the root and fuzz workspaces.
The approved exclusions are empty, narrowed from issue: none.

## Design

After changing Cargo.toml, run one shared Bash helper, tools/refresh-version-locks.sh.
Read the manifest's package version and replace only the version field in the unique local
bzr package block of each lockfile. Reject a missing/duplicate local entry or malformed
version before writing either file. Keep all other bytes, including qualified Windows edges.
Stage both edits first; validate both workspaces with cargo metadata --locked --format-version 1.
A validation failure exits nonzero with the failed workspace and leaves the small edits for
inspection; it never retries with an unlocked update. File publication is sequential, not a
cross-file transaction. Repository inputs are trusted maintainer files.

The existing release workflow and release checklist call this helper instead of targeted
Cargo updates. The generated PR instructions cover both lockfiles when overriding a bump.
No compiler-selection changes, dependency updates, release, or actual version bump occur here.
No ADR: this is a local tooling choice rather than a new persistent or public contract.

## Success

The fixture includes coexisting compatible Windows versions and checks byte-for-byte equality
except for the bzr version. Invalid or ambiguous input fails visibly. Disposable copies of the
actual workspaces pass full locked metadata after both release-style and dev-style edits.
The tracked manifests and lockfiles remain unchanged by verification.

## Failure model

Actors: maintainers following RELEASING.md and the post-release GitHub Actions job.
Deployments: repository checkout on Bash 3.2+ with awk, Cargo and writable files; no concurrent
writers to these files. Asset: the complete locked package graph, including target-only edges.
Accepted: sequential write failure may leave one version edit; inspect git diff and rerun after
repairing permissions. A stale graph or unavailable registry makes locked validation fail;
maintainers resolve that independently instead of silently updating dependencies.
Compiler/toolchain selection is owned by #1194. Hostile repository modification and concurrent
edit transactions are outside this version-only maintenance operation.

## Validation

Run the focused fixture test through the canonical release-workflow gate and make lint.
Run actual-workspace checks in disposable copies, not in the maintained checkout.
Run make check-commit, make check-actionlint, make check-zizmor and make functional-test.

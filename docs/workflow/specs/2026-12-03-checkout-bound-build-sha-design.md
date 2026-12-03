# Bind build provenance to the source checkout

Issue #1104 changes the Git SHA embedded by the build script. A warm Cargo build
can currently keep a previous SHA when a caller selects a different repository
with GIT_DIR. A fresh build then embeds that other repository's SHA. The
maintainer selected checkout-bound source identity for both builds.

## Decision

Use the manifest directory's own .git entry as the starting point for SHA lookup
and the existing HEAD and loose-reference watches. Without that entry, embed
unknown and emit no Git watches. This includes archives unpacked inside another
repository. Retain the current handling of normal and linked worktrees,
detached HEAD, and the short SHA produced by Git.

Run Git from the manifest directory under ordinary repository discovery. Require
each invocation to confirm the worktree root alongside its SHA or metadata
directories. Remove inherited Git variables that route discovery, private or shared metadata,
namespaces, replacement refs, objects or alternate object stores from this child
process. Keep system, global and command-scope configuration and Git's ownership
checks. Supplying an explicit git-dir to Git would bypass the discovery trust
check. Keep Cargo's watches tied to source checkout metadata. Changing an
ignored routing variable alone should leave a previously built package fresh.
Retry discovery on the next build when Git cannot inspect an existing checkout.
If Git returns a private or shared metadata directory that cannot fit Cargo's
UTF-8 watch directives, refresh the SHA on each build.

## Failure model and verification

Unavailable Git, failed checkout discovery, an unborn branch, and failed
HEAD lookup yield unknown. Git supplies the private and common metadata
directories after checking ownership. Retain Git’s abbreviation of HEAD.
An existing binary continues to describe the checkout used to compile it.
A missing or invalid .git entry must never cause the build to embed an
enclosing repository's SHA. Real Git fixtures cover
ordinary and linked checkout roots, an enclosing repository and trust rejection.
Use two repositories with distinct commits and a minimal Cargo package running
the actual build script. Compare warm and fresh builds with inherited routing,
advance the source branch to exercise invalidation, and check freshness when
only ignored routing changes. Exercise the resulting bzr version in the
functional suite. The separately parked #1026 owns changes to the ordinary
packed-reference, symbolic-link and private-reference watch rules.

Also advance only the foreign branch while routing stays set and verify Cargo
reports a fresh artifact. The cache checks concern builds of a checkout or
export with stable repository layout. If a previously built export becomes a
checkout through git init alone, use a fresh target for that conversion. Cargo
treats missing watch paths as dirty on every build, so watching a nonexistent
.git would discard caching for ordinary exports. Issue #1129 tracks conversion
of an already-built export.

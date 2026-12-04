# Recover the embedded revision after Git directory access returns

## Problem

In #1133, a build embeds `unknown` and stays fresh after traversal of an
existing symlinked Git directory returns. A clean build reports the source revision.

## Scope

Inspect the source's `.git` entry without following symlinks. A confirmed absence
keeps the stable export behavior. Existing entries follow the existing checkout
discovery path. Git retains ownership of its trust and source-root decisions.
No caller migration is needed. Issue #1129 owns export-to-checkout conversion,
#1026 owns packed and private references, and #1112 owns regular HEAD conversion.

### Failure model

If entry inspection cannot confirm absence, use the existing Git discovery
path. A failed lookup requests the existing Cargo retry and emits `unknown`.
On recovery the existing watch paths replace the retry on the next build.

## Success

The first build with traversal denied embeds `unknown`. After access returns,
the next build in the same target matches a clean build and Git. Subsequent
unchanged builds and ordinary export builds stay fresh.

## Validation

- focused-test: An offline Cargo fixture keeps its source, symlink and target
  directory in place while denying and restoring traversal of the target's
  parent. Run each produced binary directly and check Cargo freshness. For Unix
  processes that bypass permission bits, temporarily move the target directory
  aside and restore it to exercise the existing-entry recovery path. On the
  baseline, the first recovered warm build stays fresh with `unknown`. Run
  `make check-build-script` for the regression and preservation controls.
- focused-test: Existing real Cargo controls exercise ordinary exports,
  checkout-bound routing and Git ownership policy.

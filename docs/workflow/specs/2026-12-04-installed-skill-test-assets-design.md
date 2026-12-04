# Installed skill test assets

## Problem

The native installer writes every file embedded by `build.rs`. Its recursive payload contains 36
tracked files in top-level `tests/` directories across four skills. One of those files,
`cycle.collection.json`, is a runtime example. The dependency-analysis instructions use it to
show a cycle offline because Bugzilla rejects circular dependency mutations.

## Design

Use the existing `reference/` directory for the cycle sample and preserve its bytes. Update the
installed instruction and its exact-command contract. The analyzer's test cases read the same
sample and continue comparing against the repository's `cycle.analysis.json` oracle.

Skip each skill's direct `tests/` directory in the native build walk. Keep the current type checks,
lexical sort, and Cargo rebuild tracking for all retained paths. The source-package boundary stays
at the source tree. `cargo package` includes the example and repository tests, and compiling that
archive applies the same embedded boundary as compiling a checkout. Run the checkout Python
suite with bytecode caching disabled so it does not write test artifacts beside runtime scripts.

In functional tests, use the installed runtime programs and sample with repository-owned test
oracles and the executable recording runner in the checkout. The presentation contract keeps
validating the test page and
its snapshot in the checkout, and invokes the renderer from the fresh install.

The standalone shell and PowerShell entry points copy six named skills, none with a current test
subtree. This was verified against the checkout, a current-source tarball and ZIP, and the
published v0.11.0 tarball and ZIP. Their supported ref selection and six-skill inventory stay with
their existing owners. The weekly reporting runtime changes in #1045 do not supply an input this
change needs. Its parked fixture checks use the original repository test paths.

## Alternatives

- Move the four entire test suites outside the skill roots. This would make source layout the
  package rule, but would retarget existing tests and break #1045's parked check that copies a
  weekly skill tree and executes its repository fixture script from that copy. The four moves
  would serve a standalone packaging problem that the exercised six-skill inventory does not have.
- Filter each installer independently. The standalone producers currently copy a disjoint skill
  set. Filtering historical archive trees could remove runtime inputs referenced by old selected
  instructions. No installer or ref-policy change is needed to classify the current embedded files.
- Exempt the cycle sample by its old file name. This would require a production exception under a
  test directory and keep the installed instructions dependent on the internal fixture layout.

## Success

- The native manifest and both fresh native project layouts contain the relocated, usable
  example and no files from any top-level repository test directory.
- Installed analyzer and renderer reproduce the existing cycle analysis and rendered evidence
  using the installed sample. Functional replay and presentation still use installed programs.
- The repository tests and fixtures remain runnable. The actual Cargo source archive builds
  into a binary with the same installed dependency-analysis payload as the checkout build.

## Global Constraints

- Keep the Rust 1.89.0 toolchain and current CI and release targets.
- Preserve the existing reporting language/tool prerequisites.
- Keep test oracles and drivers in the checkout and preserve the cycle example bytes.
- Keep standalone archive/ref behavior and installation transaction behavior outside this change.

## Failure model

- Actors and deployments — Cargo builds from a checkout or crate archive, local users installing
  into fresh project layouts, and repository CI running its skill and functional checks.
- Invariants and assets at stake — the installed instructions retain their usable sample, test
  paths stay out of the native manifest, and fixture-based regression coverage remains intact.
- Accepted failure classes — an older release remains tied to its earlier payload and instructions.
- Covered elsewhere — executable ownership (#1045), standalone bootstrap/ref selection (#1044),
  documented inventory (#1080), and cleanup mount boundaries (#1128).

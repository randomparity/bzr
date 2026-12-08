# ADR 0151: Keep skill test assets in the checkout

## Status

Accepted (2026-12-08), for #1065 under q1065-c2e1128d. Supersedes the installed-payload
requirement in the decision of [ADR 0031](0031-compose-dependency-presentation-artifacts.md):
its presentation fixture pair and structural test are checkout-only.

## Context

`build.rs` embeds every regular file below `content/skills/`, and `bzr skills install` writes
that payload into project and user skill directories. Four skills keep repository tests in a
top-level `tests/` directory, so 36 test files reached every installed copy. One of them,
`bzr-dependency-analysis/tests/fixtures/cycle.collection.json`, is also a runtime example: the
installed `SKILL.md` runs the analyzer on it because stock Bugzilla rejects circular dependency
mutations.

ADR 0031 required one presentation analysis-and-HTML fixture pair and the structural test that
checks it to "exist and work from the installed payload". The test checks only that checked-in
page; no installed instruction reads the pair or runs the test. At the #1065 checkpoint the
operator chose to make the pair and its test checkout-only rather than move them into installed
reference and script paths.

## Decision

1. **Build collection owns the boundary.** The native build walk skips each skill's direct
   `tests/` directory. Nested directories named `tests` below other skill paths, and every
   other file type and ordering rule, are unchanged.
2. **Runtime examples live outside `tests/`.** The cycle sample moves byte-for-byte to
   `bzr-dependency-analysis/reference/cycle.collection.json`. The installed instruction and its
   exact-command contract name that path. Repository oracles, including `cycle.analysis.json`,
   stay under `tests/`.
3. **ADR 0031's presentation pair and test are checkout-only.** The installed payload keeps the
   dependency presentation template, and the sibling project-manager safety reference stays
   installed beside it. The functional dependency phase proves those installed references
   exist and runs the checkout structural test against the installed renderer.
4. **Source packages keep tests.** The crate archive still carries the test directories, and
   compiling it applies the same boundary as compiling a checkout.

Everything else in ADR 0031 stands: presentation ownership, capability gating, the Markdown
fallback, visual inspection, and the narrow scope of the fixture check.

## Consequences

- Installed skills contain no repository test drivers, fixtures, or oracles. An agent cannot
  mistake a test oracle for runtime guidance, and installs no longer carry 35 inert files.
- A runtime example must live outside `tests/`. An embedded-payload unit test fails when any
  embedded file names `$SKILL_ROOT/tests/`; a relative or differently rooted reference to a
  test path still surfaces only when a functional phase executes that instruction.
- Installed functional proof of the presentation contract now pairs installed programs with
  checkout fixtures, so it needs a checkout. The functional runner already requires one.
- Releases built before this change keep their earlier payload and instruction paths.
- The standalone `install.sh` and `install.ps1` entry points copy six skills that have no
  `tests/` directory; this decision changes neither of them.

## Considered & rejected

- **Install the presentation pair and test under `reference/` and `scripts/`.** judgment: it
  ships a regression oracle and its driver as runtime content that no installed instruction
  uses. The operator chose checkout-only at the #1065 checkpoint.
- **Move each test suite outside its skill root.** judgment: it would retarget four suites and
  their drivers to fix a boundary one build-walk rule already expresses. The standalone
  producers do not need it: `find content/skills/<name> -type d -name tests` printed nothing for
  each of the six names in `agent-skills/install.sh` `SKILL_NAMES` (main at c2e96fcf).
- **Filter in each installer instead of at build time.** judgment: the native installer writes
  only the embedded payload, so filtering there duplicates the build boundary. The standalone
  producers copy a disjoint skill set and are owned by #1044.
- **Exempt `cycle.collection.json` from the `tests/` exclusion by name.** judgment: a
  production exception inside a test directory keeps installed instructions coupled to the
  internal fixture layout.
- **Drop `tests/` from the crate archive too.** verified: `cargo package --list --allow-dirty`
  on this branch lists 35 `content/skills/*/tests/` paths; the repository suites run from those
  paths, and excluding them from the archive is a source-distribution change this issue does
  not ask for.

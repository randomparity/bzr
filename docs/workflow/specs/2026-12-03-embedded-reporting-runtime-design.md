# Embedded reporting runtime ownership

## Problem and scope

#1045 requires executable ownership and fresh-install proof before moving reporting payloads.
The frozen charter is [WORK:SCOPE](https://github.com/randomparity/bzr/issues/1045#issuecomment-7389332802),
token `q1045-9bf29704`, campaign `d858813feb6b-85641256-71f7-4a09-8115-fab9c973a1bb`.
The operator approved the exact exclusions: #1044 installer; #1065 fixture classification;
#1047 demos. Classification: non-trivial, full-spec, M/250 changed lines, iterating branch review.

## Design

Retain current embedded delivery. `build.rs` packages reporting programs with their skill;
the installed instructions own their orchestration, and the programs own deterministic
collection/analysis/rendering or snapshot handling. No program moves or becomes Rust CLI code.
[ADR 0119](../../adr/0119-embedded-reporting-runtime.md) records the alternatives and callers.
Runtime prerequisites remain external: Python 3.9+ standard library for dependency analysis;
POSIX shell, jq, standard filesystem tools and SHA-256 utility for weekly status.
No package manager or third-party Python module is needed.

The dependency instructions already use an absolute `SKILL_ROOT`. Explain that this is the
installed skill directory. Weekly instructions must similarly qualify helper paths, because
the report project's working directory need not be the skill directory. Invoke the three weekly
shell helpers through `sh`, because extracted files need not have executable permissions.
Document the snapshot builder's six jq bindings and use `-L` for the escaping module.
Extract `.data` from `query show --json` before fingerprinting; a renamed query definition
with otherwise equal scope retains its baseline when both runs fingerprint the extracted definition.
Histories made from whole envelopes remain incompatible and establish a new baseline; do not migrate
or accept a second fingerprint form. The smoke fixture starts with two CLI
envelopes differing only in display name and exercises that exact extraction pipeline. The binary's offline
installer delivers helpers; executing collection against Bugzilla still requires connectivity.

Add one installed-runtime smoke test to the existing agent-skills runner. Copy the compiled
binary to a private directory outside the checkout, install into a new project, change working
directory to that project, then run the installed programs. A strict local command fixture
replaces only dependency collection's Bugzilla boundary. Construct inputs in the test; do not
rely on shipped test fixtures, source-tree imports, a clone, downloads, or a Bugzilla service.
Verify collection, analysis, Markdown and Mermaid; construct/publish two weekly snapshots,
select their baseline, compare an observed resolution, and escape spreadsheet/HTML text.
The smoke test supplements the existing real-server functional tier rather than replacing it.

## Success

- C1: ADR inventories the three dependency programs and six weekly helpers and direct callers.
- C2/C3: ADR compares retaining delivery, external packaging and deletion, preserving current paths.
- C4: fresh-install smoke test runs those nine installed programs with deterministic local input.
- Instruction changes explain root resolution and prerequisites without changing runtime policy.

## Global Constraints

Rust remains pinned to 1.89.0; no dependencies, target floors, CLI, schemas or installer policy change.
Preserve the seven release target triples in release.yml. Use existing shell/jq/Python runtimes.
Do not change fixture classification, bootstrap implementation, demos, or the ADR index.

## Failure model

- Actors and deployments: local operators using installed skills; Bash-based agent-skills CI on Linux
  and developer macOS. Weekly helpers require a POSIX environment; no native Windows-shell promise.
- Invariants and assets: installed instructions resolve shipped programs outside a source checkout;
  existing report schemas, escaping and local publication semantics remain unchanged.
- Accepted failure classes: missing external interpreters/tools remain an operator prerequisite;
  live Bugzilla behavior is not established by deterministic fixture replay.
- Covered elsewhere: installer activation/rollback #1044; test payload classification #1065;
  demos #1047; existing collector tests and functional tier own live response and safety behavior.

## Validation

Run the new smoke test and deliberately omit an installed runtime file to prove it fails, then restore.
Run `make skills-test`, `make lint`, `make test`, and default `make functional-test` before publication.
Review prose against source callers; no executable assertion of prose wording is appropriate.

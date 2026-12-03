# 0119: Retain reporting runtimes with their installed skills

## Status

Accepted — operator adopted the shared-validation contract at f1b175ab.

## Context

#1045 asks who owns the executable applications recursively embedded by `build.rs`.
At `f403f20c`, the runtime inventory and direct callers are:

| Skill-owned programs | Responsibility | Direct callers |
| --- | --- | --- |
| dependency-analysis `scripts/collect.py` | bounded reads through structured bzr commands | installed `SKILL.md`; collector tests; functional dependency phase; installed replay; dependency demo |
| dependency-analysis `scripts/analyze.py` | deterministic snapshot analysis | installed `SKILL.md`; analyzer tests; functional dependency phase; installed replay; dependency demo |
| dependency-analysis `scripts/render.py` | escaped Markdown and Mermaid | installed `SKILL.md`; renderer tests; functional dependency phase; installed replay; dependency demo |
| weekly-status `scripts/build-snapshot.jq` | version-1 snapshot construction | `tools/run-weekly-status-demo.sh` (instructions describe the snapshot, without a builder recipe) |
| weekly-status `scripts/compare-snapshots.jq` | compatible-snapshot comparison | installed `SKILL.md`; weekly tests; weekly demo driver |
| weekly-status `scripts/safe-output.jq` | spreadsheet/HTML text escaping | installed `SKILL.md`; weekly tests |
| weekly-status `scripts/scope-fingerprint.sh` | canonical query identity | installed `SKILL.md`; weekly tests; weekly demo driver |
| weekly-status `scripts/select-baseline.sh` | newest compatible baseline | installed `SKILL.md`; weekly tests; weekly demo driver |
| weekly-status `scripts/publish-run.sh` | local atomic run publication | installed `SKILL.md`; weekly tests; weekly demo driver |

`bzr skills install` extracts these files from the binary. The standalone bootstrap paths
also deliver the canonical skill folders; #1044 owns consolidation of that installation policy.
The scripts are therefore runtime dependencies of installed instructions, not build tooling.

## Decision

Keep these programs at their current skill-relative paths in the embedded payload.
Each skill owns its programs and documented invocation; `build.rs` owns delivery, not execution.
Rust continues to provide structured Bugzilla reads and offline extraction. Python 3.9+ with its
standard library supplies the dependency pipeline. Weekly status uses a POSIX environment,
jq, standard filesystem utilities, and `sha256sum` or `shasum` for query fingerprints.
The existing Python minimum follows `collect.py`'s `str.removeprefix` error path.
Invoke weekly shell files through `sh`; extraction does not promise execute bits. The instructions
supply the snapshot builder bindings and jq module lookup, and unwrap query JSON before fingerprinting.
Snapshots previously fingerprinted as whole CLI envelopes remain incompatible with definition-based
snapshots and establish a fresh baseline under the existing compatibility rule; no migration is added.
Installing skills does not install these external runtimes. Live retrieval needs Bugzilla
connectivity; analysis, rendering and snapshot handling can run on local evidence offline.

Prove the nine runtime paths from a fresh binary install outside the checkout, using local
constructed input and a strict fixture at the Bugzilla command boundary. This proof must not
depend on test files being installed. #1065 separately owns classification of test payloads;
#1047 owns demo lifecycle. A future payload move needs a separately approved delivery contract.

Use one weekly-owned `report-contract.jq` for field, snapshot and compatibility predicates,
shared by the existing builder, comparator, selector and publisher. Its complete-JSON decoder also serves fingerprint input and the owned file-capture recipes;
the structured builder still receives verified values. Raw NUL suffixes cannot become partial evidence.
The selector owns checked
filesystem discovery and distinguishes selected (0), genuine no-match (1), invalid data (2),
I/O/access (3) and validation unavailable (4), including unresolved current/history links
and history-root arguments with trailing separators. jq filters retain jq error conventions; publisher
keeps explicit rejection 2 and propagated native nonzero operational statuses. The comparator uses scalar
`null` for deliberate first-run, distinct from every real-file slurp, including a file containing null.
Existing `query run --exclude-fields ""` makes requested reporting fields override saved exclusions
for that invocation without mutating the saved query. No Rust field parser is duplicated.

This contract intentionally rejects empty/damaged records, impossible calendar dates, duplicate stored
rules and untruthful field metadata which weak prior validation accepted. Valid unique rule reordering
stays compatible. Field transitions and unchanged-state attention use jointly observed fields; a dropped
projection is not an observed null. Skipped incompatibilities require a bounded dimension diagnostic. It retains v1 persistence with no rewrite/fallback. Callers must use statuses,
not stderr emptiness; benign incompatible-history summaries may appear on stderr. Program paths, result shapes and same-projection factual outputs stay; false projected transitions
are corrected as stated above. The full proposed boundary, external caller inventory and proof plan are in the
[design](../workflow/specs/2026-12-03-embedded-reporting-runtime-design.md).

## Consequences

The binary retains the reporting payload size and release coupling. Installed skills remain
self-contained apart from their documented interpreters/tools and the bzr executable.
No Rust command, persisted key, bootstrap option, existing runtime path or package dependency changes.
One shared module is added; helper error/sentinel semantics follow the adopted contract above.
The smoke proof covers installed delivery; live API compatibility still needs functional tests.

## Considered & rejected

- **Ship markdown only and remove programs.** verified: `git show f403f20c:content/skills/bzr-dependency-analysis/SKILL.md`
  invokes the three Python paths; the weekly skill invokes shell/jq helpers. Removal breaks those callers.
- **Deliver a separate reporting package or fetch on demand.** judgment: adds another version and
  distribution boundary, while a fresh offline install already needs the programs available locally.
- **Move reporting into Rust CLI commands.** judgment: expands the public CLI and reimplements
  working skill-owned behavior without helping the requested ownership and delivery proof.

- **Keep validation in each recipe.** verified: two branch reviews and a security pass reproduced
  indistinguishable empty/invalid/inaccessible history under the existing selector; documented stderr
  guards could not recover the lost state. Shared helper ownership removes the repeated interpretation.
- **Add a Python or Rust reporting entry point.** judgment: existing jq predicates and selector-owned
  filesystem checks are the narrower boundary and do not add a runtime requirement or CLI surface.

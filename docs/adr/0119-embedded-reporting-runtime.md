# 0119: Retain reporting runtimes with their installed skills

## Status

Accepted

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

## Consequences

The binary retains the reporting payload size and release coupling. Installed skills remain
self-contained apart from their documented interpreters/tools and the bzr executable.
No public command, schema, bootstrap option, runtime path or package dependency changes.
The smoke proof covers installed delivery; live API compatibility still needs functional tests.

## Considered & rejected

- **Ship markdown only and remove programs.** verified: `git show f403f20c:content/skills/bzr-dependency-analysis/SKILL.md`
  invokes the three Python paths; the weekly skill invokes shell/jq helpers. Removal breaks those callers.
- **Deliver a separate reporting package or fetch on demand.** judgment: adds another version and
  distribution boundary, while a fresh offline install already needs the programs available locally.
- **Move reporting into Rust CLI commands.** judgment: expands the public CLI and reimplements
  working skill-owned behavior without helping the requested ownership and delivery proof.

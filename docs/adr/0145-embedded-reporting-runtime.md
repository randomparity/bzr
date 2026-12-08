# 0145: Retain reporting runtimes with their installed skills

## Status

> **Partially superseded by [0154](0154-standalone-skill-inventory-from-payload.md)**
> (2026-12-08): the standalone six-core-skill selection

Accepted — runtime delivery and Python 3.9 input boundary adopted for implementation.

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

`bzr skills install` extracts these files from the binary. The standalone installers retain their
six-core-skill selection and do not install these reporting applications; #1044 owns that selection
and lifecycle. The reporting programs are runtime dependencies of the compiled installer's
instructions, not build tooling.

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

Keep the weekly-owned `report-contract.jq` for field, snapshot and compatibility predicates in
builder/comparator/selector/publisher. Retain the adopted status/sentinel, observed-field, schema and
publication contracts described in the [design](../workflow/specs/2026-12-03-embedded-reporting-runtime-design.md).

Add one installed `scripts/validate-json.sh FILE` step. Its POSIX front door supplies exact
availability/status handling and invokes isolated Python 3.9+ standard-library code. It reads the
complete file as bytes and validates strict UTF-8/JSON without rewriting or converting field values.
The syntax step returns 0 valid / 2 invalid / 3 I/O / 4 unavailable, with empty stdout and fixed
safe diagnostics. Python owns text validity; jq keeps the domain predicates; Rust keeps aliases.

All owned JSON file boundaries run this step before structured jq readers. Fingerprinting first
spools stdin into an owned private file. Remove raw-slurp parsing and jq `parse_document`; do not
keep a fallback or alternate decoder. Builder/comparator structured bindings stay, and file callers
validate first. Preserve valid v1, initial UTF-8 BOM acceptance and equivalent Unicode fingerprints;
reject malformed bytes, non-JSON numbers and incomplete input. The step adds no arbitrary size or
depth cap; resource failure is unavailable and existing jq limits remain. See the design for exact
consumer bindings, prerequisite absence, parser policy, compatibility and installed proof.

Isolated low-surrogate escapes newly fail rather than being replaced; valid U+FFFD remains valid.
Raw-reader fingerprints can become incompatible and use the existing baseline-selection rule; no
rewrite or second hash format is introduced. The selector preserves filesystem errno before classifying missing entries. Fingerprint spools
check owner/mode before stdin; macOS removes ACLs only from the new owned directory and verifies
volume ownership using the built-in OS API. Failure refuses before query data is read. Publication
checks the shared prohibited-key policy on every original object-member occurrence with structured
jq streaming, preserving benign duplicate interpretation. Rendering reads structured snapshot fields;
collection uses a positive page size through the final empty page. Callers preserve failures explicitly, including inside
conditional functions, and use replayable literal file paths (`./-` for a file named `-`).

Python 3.9+ is an explicit weekly prerequisite. That is a new requirement for
weekly-only users, despite dependency-analysis already using it. The binary extracts its embedded
payload offline. Standalone offline installation requires a local
payload/checkout or local archive for the retained six core skills; it does not install reporting.
The default remote bootstrap fetch needs network access. Neither installer provisions interpreters.
#1047 owns its external demo recipes.
The operator adopted the reviewed Python design and its implementation explicitly.

## Consequences

The binary retains the reporting applications and release coupling; the validator adds one
runtime file. Installed skills remain
self-contained apart from their documented interpreters/tools and the bzr executable.
No Rust command, persisted key, bootstrap option, existing runtime path or Rust/Python library
dependency changes. Weekly-only execution gains the Python prerequisite.
One shared jq module remains; the additional validator and weekly Python prerequisite
follow the adopted implementation choice. No data format or Rust interface is added.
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
- **Replace reporting with a Python or Rust application.** judgment: retains less of the existing
  jq domain owner than the adopted syntax-only Python step, without helping runtime delivery.

- **Use jq as the strict input decoder.** verified: on jq 1.7.1-apple, raw reads changed valid
  UTF-8 split at byte 4093; jq 1.6 raw reads could discard terminal NUL. `jq -cs .` accepted malformed
  UTF-8, `01` and `NaN` on both tested versions. The `968b8993` independent reviews recorded the paths.
- **Add a Rust validation command.** judgment: introduces a Rust/CLI surface for an internal byte
  boundary, while a standard-library validator can retain jq's existing domain owner.
- **Build a JSON lexer and encoding round-trip layer around jq.** judgment: duplicates a parser and
  expands the proof burden; the standard library provides the requested strict boundary.

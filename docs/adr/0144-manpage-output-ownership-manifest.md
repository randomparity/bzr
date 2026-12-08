# 0144 — Manpage output ownership manifest

## Status

Accepted (2026-12-07), operator approval of the #1066 design contract (campaign scope approval).

## Context

`cargo run -p xtask -- man --out DIR` writes one roff page per visible command into an
existing directory and never removes anything. After a command is removed or renamed, its old
page stays in `man/man1/`, and the release and packaging globs (`bzr.1`, `bzr-*.1`) ship it.
The directory can also hold pages the generator did not write, so "delete every `bzr-*.1` not
generated this time" would destroy files nobody proved were ours.

## Decision

- Each output directory carries a reserved regular file `.bzr-manpages-v1`: ASCII, header line
  `BZR-MANPAGES 1`, then one `<64 lowercase hex SHA-256>\t<basename>` line per page written,
  each line LF-terminated, entries in lexical order. Basenames match `bzr.1` or
  `bzr-[a-z0-9]+(-[a-z0-9]+)*.1`. Unknown headers, malformed lines and duplicate names are
  rejected; a present but unreadable, symlinked or nonregular manifest halts the run. Absence
  means the directory owns nothing.
- Ownership is exact: a page is the generator's only when its literal basename appears in a
  direct listing of the directory and its installed bytes hash to the recorded value.
- The run renders into a private staging directory inside the output directory, then checks
  every active destination and recorded stale page without following links. An active
  destination may be created when absent, or replaced/reused only when it is a regular file
  matching its record. Any other active state is a collision, reported before any page or
  manifest changes. A stale page is unlinked only when it is a regular file matching its
  record; otherwise it is left alone and its record retired.
- Mutation order: rename active pages into place, unlink proven stale pages, then rename the
  new manifest into place last. The previous manifest stays authoritative until that rename.
- The operator owns the directory and serializes writers. Ownership proves matching content
  at a recorded name, not who wrote it.

## Consequences

An existing `man/man1/` written before this change has no manifest, so its pages are
collisions on the first run: move that directory aside or generate into a fresh `--out`.
Unrecorded stale pages are never removed automatically. There is no multi-file transaction: an
interrupted run can leave pages the old manifest does not describe, which the next run reports
as collisions for the operator to move aside. A killed run can leave a uniquely named
`.bzr-manpages-stage-*` directory that no later run sweeps. A future record version needs its
own compatibility decision.

## Considered & rejected

- **Do nothing; document "use a fresh directory".** judgment: leaves the stale-page defect in
  every incremental `make man` run, which is the issue being fixed.
- **Delete every `bzr*.1` not generated this run.** judgment: removes user or third-party
  pages with no proof of ownership.
- **Wipe and recreate the output directory.** judgment: destroys unrelated files the operator
  keeps there and requires a recursive delete of a caller-chosen path.
- **Record basenames without hashes.** judgment: an edited or replaced page at a recorded name
  would be deleted or overwritten without proof it is still generator output.
- **Adopt byte-identical unrecorded pages on bootstrap.** judgment: identical bytes do not
  show who placed the file; the approved contract treats them as collisions.

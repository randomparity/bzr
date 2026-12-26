# Triage recipes that keep the collision guard tied to the decision (#1497)

## Problem

`--expect-unchanged-since` protects a write only if its timestamp comes from the read the
decision was based on. `bzr-triage-bug` and `bzr-bulk-triage` read the bug a second time just
before the write, and `bzr-triage-bug` and the CLI guide answer exit 14 with the timestamp from
the error. Both ways a stale decision passes the guard. `bzr-release-tracking` writes unguarded.

## Design

**One saved response per bug, in a file.** `bzr bug view <id> --json > bug-<id>.json` comes
first, before history and comments. The agent decides from that file, and the write reads the
timestamp from it:

    --expect-unchanged-since "$(jq -r '.data.last_change_time' bug-<id>.json)"

A file, not a shell variable: agents often run each command in a new shell, and they may decide
between the read and the write. A missing or empty file gives an empty timestamp, which `bzr`
rejects with exit 7 before it writes.

**Exit 14 deletes the saved response.** The recipe says to read and decide again. Running the
same write block again without a new read then fails with exit 7 instead of applying the old
decision. No recipe reads the timestamp from the error, and none retries by itself.

**Bulk work has two loops.** The read loop starts with `mkdir sweep &&`, so an old sweep's files
can never join a new one. It saves one file per bug and reports a bug it cannot read. The write loop takes the bugs selected from the saved files, guards each write with that
bug's file, and prints `recheck <id>` for exit 14 or `failed <id>` for another failure. It then
goes on with the next bug, also under `set -e`. The saved-query section feeds the read loop.

**Release tracking.** The rebalance example uses the single-bug recipe. The close-out section
keeps its `bug list` query and names the two bulk loops instead of its own write loop.

**CLI guide.** The exit-code row, the `last_change_time` key and the example say: read again and
decide again. The guide's example guards the retry with the new response.

**What the guard sees.** Measured on Bugzilla 5.0, 5.2 and 5.3: a new comment (public or
private), a new attachment and an attachment edit change `last_change_time`; comment tags,
personal bug tags and a change to a linked bug's own fields do not. The skill states this, and
functional phase 09b checks comment, attachment and comment tag.

## Failure model

- **Actors and deployments:** an AI agent or a person who runs the recipes in a POSIX-style
  shell (Bash 3.2 or later, or zsh) with `jq`, against Bugzilla 5.0, 5.2 or 5.3.
- **Invariant at stake:** a recipe never writes a decision made before another person's edit
  that changed `last_change_time` in a later second.
- **Accepted:** a second edit in the same second as the read, and the short window between
  `bzr`'s check and its write (documented limits, operator exclusion 1 and existing contract);
  activity that does not change `last_change_time` (stated in the skill); two agents that share
  one working directory (each new read replaces the file; use separate directories).
- **Covered elsewhere:** an unusable timestamp is refused by `bzr` (exit 7, unit tested).

## Success and evaluation

`agent-skills/tests/collision-recipe-test.sh` extracts the fenced blocks and runs them against
a stub `bzr`. The stub can change a bug right after its first view, compares timestamps like
`bzr`, returns 7 or 14, and records writes. Each case below must pass:

| Case | Required result |
|---|---|
| single bug, no other edit, one shell per block | one guarded write |
| single bug, edit after the first read | no write, also when the write block runs again |
| single bug, new read after the collision | one guarded write |
| bulk, one changed and one unreadable bug, `sh -e` | the other bugs written once; both reported |
| bulk write loop run again | no further write |
| bulk read loop run again in the same directory | stops at `mkdir`, reads nothing |
| release rebalance and CLI guide example | guarded write; no write after another edit |
| release close-out | no write of its own |

The same test must fail on the skill files and guide from the base commit.

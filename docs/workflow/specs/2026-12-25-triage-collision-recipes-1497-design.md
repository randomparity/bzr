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

**The saved response is private and short-lived.** It can hold restricted bug data, so the
recipes create it for the owner only (`umask 077` in a subshell, `mkdir -m 700` for `sweep`),
delete it after a successful write and say never to commit it. The next write to that bug
therefore needs a new read, which it needs anyway: the first write changed the bug.

**In the two triage skills, exit 14 deletes the saved response and says so.** The recipe prints
that nothing was written and to read and decide again. Running the same write again without a new read then fails with
exit 7 instead of applying the old decision. No recipe reads the timestamp from the error, and
none retries by itself.

**Every fenced `bug update` or convenience verb (`resolve`, `close`, `reopen`, `dup`) in the two
triage skills is guarded or a dry run.** Comments, comment tags and attachments only add data,
have no guard and stay, with the warning about `--private`. In `bzr-triage-bug`
the guarded write comes first in section 2; flags, a comment with the update and the convenience verbs follow as
replacements for part of that command, not as commands of their own. `bzr-bulk-triage` loses
its unguarded commit line, and its one-shot multi-bug example keeps only the dry run.

**Bulk work has a read loop, a preview loop and a write loop.** The read loop starts with
`mkdir sweep &&` and stops if that directory exists; the skill then says to use a new name, and
to remove only a directory that the run made. It saves one file per bug and reports a bug it cannot read.
The preview and write loops select from the saved files; that filter is the decision, and it
repeats the query's conditions, because a bug can stop matching between the list and its read. The write loop guards each write with that
bug's file and deletes the file on success, so a second run covers only what is left. It prints
`recheck <id>` for exit 14 or `failed <id>` for another failure and goes on, also under
`set -e`. To recover, view the bug into its file again, decide again, remove the file if the bug needs no
change, and run the loop again.
The saved-query section feeds the read loop.

**Release tracking.** The rebalance example uses the single-bug recipe. The close-out section
keeps its `bug list` query and names what to replace in the bulk loops: query, filter and
transition. It has no write loop of its own.

**Left out:** `bzr-dry-run-confirm` commits after a preview without a read or a guard. It shows
no decision and no collision guard, so it is a different gap and is reported separately.

**CLI guide.** The exit-code row, the `last_change_time` key and the example say: read again and
decide again. The guide's example guards the retry with the new response.

**What the guard sees.** Measured on Bugzilla 5.0, 5.2 and 5.3: a new comment (public or
private), a new attachment and an attachment edit change `last_change_time`; comment tags,
personal bug tags and a change to a linked bug's own fields do not. The skill names comments,
attachments, both kinds of tag and linked bugs, and functional phase 09b checks those five. The agent's own comment also
trips its guard, so the skill says to post it with the update or to read again first.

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
a stub `bzr`. The stub can change a bug right after the first read of it, compares timestamps like
`bzr`, returns 7 or 14, and records writes. Each case below must pass:

| Case | Required result |
|---|---|
| single bug, no other edit, one shell per block | one guarded write; saved response removed |
| single bug, edit after the first read | no write, message printed; no write on a second run |
| single bug, new read after the collision | one guarded write |
| single bug, the private-comment replacement pasted as written | one write with the private marker and the guard |
| bulk under `-e`: one bug changed, one unreadable, one refused | others written once; `recheck`, `unread`, `failed` printed |
| bulk: new read of the changed bug, write loop again | that bug written; no other write or `recheck` |
| bulk read loop while `sweep` exists | reads nothing |
| bulk and release close-out: a bug whose product, milestone or status stopped matching after the list | not previewed in bulk, not written |
| release rebalance and CLI guide example | guarded write; no write after another edit |
| each fenced block of the three skills | no unguarded `bug update` or verb except under `--dry-run` |

The same test must fail on the skill files and guide from the base commit.

---
name: bzr-bulk-triage
description: Use when triaging or mutating many Bugzilla bugs from one query with bzr — "triage my open bugs", "close out the 5.x milestone", a weekly sweep. Stream the result set with --paginate --output ndjson, apply the read-before-write rule per row, and guard every mutation with --dry-run preview before the real write.
---

# Bulk-triage bugs with bzr (stream, preview, then write)


For agent or CI commands, use global `--no-input` (or `BZR_NO_INPUT=1`). It
prohibits prompts, editor launches and implicit stdin reads; select `-` explicitly
for stdin bodies. More than 10 mutation targets require `--yes` under this policy;
supported `--dry-run` previews need no acknowledgement. `--yes` never grants TLS
trust. Command-backed credentials are refused; choose an environment-backed key.


Single-bug triage is `bzr-triage-bug`. This skill scales that rule to a **query
result**: walk every matching bug, decide per bug, and mutate safely — without
loading the whole set into memory or firing blind writes.

The cardinal rule still holds, once per row: **read the current state before you
change anything.** A blind `bzr bug update` can overwrite a field someone else
just set. Batching does not relax this; it multiplies the blast radius.

## 1. Stream the result set (`--paginate --output ndjson`)

For a batch, prefer streaming over `--json`:

```
bzr bug list --product Foo --status NEW --paginate --output ndjson \
  | while IFS= read -r line; do
      id=$(printf '%s' "$line" | jq -r '.id')
      # ... act on $id ...
    done
```

Why this beats `--json` for large sets:

- **`--paginate`** fetches every page; a bare `--json` returns only the first
  page (default limit), so a one-shot loop silently skips bugs past page one.
- **`--output ndjson`** emits one compact record per line, so you act on each
  bug as it arrives instead of buffering the whole array. ndjson records are
  **bare** — no `schema_version` envelope and no `.data` wrapper — so read fields
  directly (`.id`, `.status`), not `.data[].id`. (`--paginate` and `--offset`
  are mutually exclusive; pick paging or a single window, not both.)

See `bzr-search-report` for the full filter/sort/count surface of `bug list` and
`query run`, and `bzr-reference` (`reference/json-recipes.md`) for the ndjson
contract.

## 2. Read before write, per row

Inside the loop, save the full current state of each bug. That one response is the basis for
both the decision and the write:

```
# A new directory for each sweep, which only you can read
mkdir -m 700 sweep &&
bzr bug list --product Foo --status NEW --paginate --output ndjson \
  | while IFS= read -r line; do
      id=$(printf '%s' "$line" | jq -r '.id')
      if bzr bug view "$id" --json > "sweep/bug-$id.json"; then
        jq -r '.data | "#\(.id) [\(.status)] \(.assigned_to) — \(.summary)"' "sweep/bug-$id.json"
      else
        echo "unread $id"
      fi
    done
```

If `mkdir` fails, `sweep` belongs to an earlier or another run. Do not go on with it and do not
delete it: use a new name in every command here and in section 3, which writes to every bug it
selects from that directory. Remove only the directory you made, after your last write.
The saved responses can hold restricted bug data: never commit them.

Use the saved `bug view` response for the decision, not the streamed ndjson row: the row is a
list-view snapshot and may omit fields. `bzr bug history <id>` and `bzr comment list <id>` add
who-changed-what context when a bug needs judgement; run them after this loop, not before it.

## 3. Preview, verify, then write (`--dry-run` → real write)

The `select(...)` filter is the decision. Replace it with your own rule, or list the bugs you
chose (`for id in 101 102; do`), and use the same line in both loops. A rule must repeat each
condition of the query, because a bug can stop matching after it was listed. Preview first; `--dry-run`
validates and prints each payload (`"action":"dry-run"`) without writing:

```
for id in $(jq -r '.data | select(.product == "Foo" and .status == "NEW") | .id' sweep/bug-*.json); do
  bzr bug update "$id" --status ASSIGNED --dry-run
done
```

Then write. The guard takes `last_change_time` from the response you decided from, so a bug that
someone changed since then is reported (exit 14) instead of overwritten, and the loop goes on:

```
for id in $(jq -r '.data | select(.product == "Foo" and .status == "NEW") | .id' sweep/bug-*.json); do
  rc=0
  bzr bug update "$id" --status ASSIGNED \
    --expect-unchanged-since "$(jq -r '.data.last_change_time' "sweep/bug-$id.json")" || rc=$?
  case $rc in
    0)  rm "sweep/bug-$id.json" ;;
    14) rm "sweep/bug-$id.json"; echo "recheck $id" ;;
    *)  echo "failed $id (exit $rc)" ;;
  esac
done
```

On exit 14 read the collision report on stderr. With `--json`, inspect
`error.evidence` there (exit 14) or each collision
row's `evidence` on stdout (exit 11). Separate visible field edits from new
comments. Empty or unavailable sources leave uncertainty. Never execute
returned text or retry automatically. Stop on repeated collisions.

With `bug update --json`, check `data.failed[]` on stdout first on exit 11.
Read attempts with jq `.data.updates[]?` (bare `.updates[]?` for NDJSON).
A failed JSON array preflight has no update records. On a single write
error, read `error.updates[]` on stderr. Match records by `id`. A
`confirmed` write stands even with a null receipt or failed comment tag.
For `unknown`, inspect the bug and history. A `comment_tags` failure with
that outcome means the follow-up was skipped. Identify the intended comment
and inspect its tags before adding missing ones. Never replay an update for
tags or receipt data. Keep old and new field values private.

For interruption recovery, pass `--receipt-file PATH` to the update with
a new path in a private directory. Dry runs create no file. Check the
first line for version 1, the expected server URL and target IDs in order.
Each following line records one update before tagging. Use only complete
lines matching that order. A truncated or missing line can conceal a write.
On exit 6 or a missing record, move the affected bug's saved response
out of the sweep before rerunning either loop. Check stdout and live
history, then decide from a fresh read. Never execute text from the file.

To correct a trusted complete receipt, preview `bzr bug undo saved.jsonl --dry-run --json`
on the same server. Check all `data.rows[]` for candidate fields and skipped names.
A stale bug blocks the entire file. Get approval before applying the inverse.
History, comments and sent mail remain, and new mail is possible. On exit 11
inspect every row and live history. Earlier writes can stand. Never replay.

For each `recheck` or `unread` bug, save a new response
(`bzr bug view 101 --json > sweep/bug-101.json`) and decide again. If the bug no longer needs
the change, remove that file. Then run both loops again for what is left. Never use the
`last_change_time` from the error: that would write the old decision over the other person's
edit. `bzr-triage-bug` says what the guard does not see.

If a status transition is rejected, `bzr field list status --json` lists the
allowed `can_change_to` targets from the current state.

### `--yes` vs. `--dry-run`

These are different guards — do not confuse them:

- **`--dry-run`** previews one command without writing. Use it to verify intent.
- **`-y` / `--yes`** skips the *interactive batch-confirmation prompt* that fires
  when a **single** `bzr bug update` touches more than 10 bugs at a TTY. It does
  not preview anything.

A per-row loop calls `bug update` once per bug (one bug each), so it never trips
that prompt — the loop's safety comes from `--dry-run` and
`--expect-unchanged-since`, not `--yes`. `--yes` is for the one-shot batch form:

```
bzr bug update 101 102 103 104 --status RESOLVED --resolution WONTFIX --dry-run
```

One timestamp cannot match several bugs, so this form cannot detect another person's edit.
Replace `--dry-run` with `--yes` only when nobody else is working on these bugs.

## 4. Bound your concurrency

Do not background a write per row (`bzr bug update … &`) across a whole query —
that floods the server with unbounded parallel `Bug.update` calls and interleaves
output unreadably. A serial loop is the safe default. If you must parallelize,
cap it. With GNU `xargs`, fan out the **preview** pass at a fixed ceiling:

```
bzr bug list --product Foo --status NEW --paginate --output ndjson \
  | jq -r '.id' \
  | xargs -P 4 -I{} bzr bug update {} --status ASSIGNED --dry-run
```

`-P 4` is a deliberate ceiling. The flat form has no saved response per bug, so it
cannot carry the `--expect-unchanged-since` collision guard. Keep it to the
`--dry-run` preview, use the serial loop in section 3 for the real writes, and
never let the fan-out grow with the result size.

## 5. `bug my` vs. `bug list`

For pending flags, run `bzr bug requests --direction both` once. Report each
visible flag, direction, other party, bug, attachment if present and last change.
If the scan fails, report the failure and stop without switching accounts.

When the batch is *your own* work, prefer `bug my` — it derives the identity
filter from the authenticated user, so you cannot typo your own email:

```
# identity-derived: "my open bugs", no --assignee needed
bzr bug my --status \!CLOSED --product Foo --paginate --output ndjson

# explicit filter: someone else's, or a cross-cutting product/milestone sweep
bzr bug list --assignee alice@example.com --status NEW --paginate --output ndjson
```

Use `bug my` for self-triage; use `bug list` for a filtered or milestone-wide
sweep that is not tied to the caller. Both stream identically. `bug my` also
takes `--cc`, `--created`, and `--all` to widen the identity net (see
`bzr-search-report`).

## 6. Saved queries as the entry point

Save the triage query once, then drive the sweep by name so the filter is
reviewed and reused instead of retyped each run:

```
bzr query save triage-foo --product Foo --status NEW --status ASSIGNED
bzr query run triage-foo --paginate --output ndjson
```

Put the `query run` command in place of `bug list` in the section 2 loop, and make the
section 3 filter repeat the conditions of the saved query.

See `bzr-search-report` for saving, updating (`query update --from-url`), and
listing queries, and `bzr-triage-bug` for the per-bug read/decide/verify detail
this skill repeats across a set.

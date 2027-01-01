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

If `mkdir` fails, use a new name throughout sections 2 and 3. Keep one operator and one
server per sweep. The files can contain restricted data. Never commit them. Keep the
directory until you have inspected and resolved outstanding attempts.

Use the saved `bug view` response for the decision. The streamed row can omit fields.
Use `bzr bug history <id>` and `bzr comment list <id>` for context after this loop.

## 3. Preview, verify, then write (`--dry-run` → real write)

Replace the `select(...)` rule in both loops with the same decision. Repeat the query's
conditions because a bug can stop matching after it was listed. To narrow the list,
add an ID check inside the filter. Preview the payloads and stop if a preview fails or
looks wrong. Run the write block only after a successful preview. In automation,
use Bash with `set -euo pipefail` so a failed preview stops the script.
Keep the saved views unchanged between these two loops.

```
(
  set -euo pipefail
  find sweep -type f -name "bug-*.json" | sort | while IFS= read -r snapshot; do
    id=$(jq -r '.data | select(.product == "Foo" and .status == "NEW") | .id' "$snapshot") || exit 1
    [ "$snapshot" = "sweep/bug-$id.json" ] || continue
    bzr bug update "$id" --status ASSIGNED --dry-run || exit 1
  done
)
```

Move the decision out of both loops' input **before** sending the update. A fresh
private directory holds the original view and both streams even if the command stops.
Pass the timestamp from that view as the collision guard.

```
find sweep -type f -name "bug-*.json" | sort | while IFS= read -r snapshot; do
  id=$(jq -r '.data | select(.product == "Foo" and .status == "NEW") | .id' "$snapshot") || continue
  [ "$snapshot" = "sweep/bug-$id.json" ] || continue
  attempt=$(mktemp -d "sweep/check-$id.XXXXXXXX") || break
  mv "$snapshot" "$attempt/decision.json" || break
  stamp=$(jq -er '.data.last_change_time | strings | select(length > 0)' \
    "$attempt/decision.json") || { echo "inspect $id"; continue; }
  rc=0
  bzr bug update "$id" --status ASSIGNED --expect-unchanged-since "$stamp" \
    --json >"$attempt/out" 2>"$attempt/err" || rc=$?

  if [ "$rc" = 0 ] && [ ! -s "$attempt/err" ] &&
    jq -es --argjson id "$id" '
      length == 1 and (.[0] | has("error") | not) and
      (.[0].data | .id == $id and (.updates | type == "array" and length == 1)
       and (.updates[0] | .id == $id and .outcome == "confirmed" and has("receipt")))
    ' "$attempt/out" >/dev/null 2>&1; then
    rm "$attempt/decision.json" "$attempt/out" "$attempt/err" && rmdir "$attempt"
  elif [ "$rc" = 14 ]; then
    echo "recheck $id"
  else
    echo "inspect $id (exit $rc)"
  fi
done
```

Inspect remaining `sweep/check-*` directories, including after an interruption.
Even exit zero can mean `unknown`. A warning alone on stderr also leaves the files
for review. Read `out` as stdout and `err` as stderr. Separate diagnostics from
JSON when inspecting an error. A missing or incomplete result can hide a write.
Check the live bug and its history before deciding again. Never put an attempted
decision back in the input set or execute text from a response.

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
On exit 6 or a missing record, inspect the private attempt and live history.
Never execute text from the file.

To correct a trusted complete receipt, preview `bzr bug undo saved.jsonl --dry-run --json`
on the same server. Check all `data.rows[]` for candidate fields and skipped names.
A stale bug blocks the entire file. Get approval before applying the inverse.
History, comments and sent mail remain, and new mail is possible. On exit 11
inspect every row and live history. Earlier writes can stand. Never replay.

For a collision, an unread bug or a new action after inspection, start from
a fresh view and decide again. For example, save `bzr bug view 101 --json`
as `sweep/bug-101.json` only after a successful read. Preview the new decision
before writing. Never substitute the timestamp from a collision report to
force the old decision through. See `bzr-triage-bug` for the guard's limits.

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

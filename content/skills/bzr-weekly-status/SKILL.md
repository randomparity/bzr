---
name: bzr-weekly-status
description: Use when preparing a recurring project status briefing from a saved bzr query or Bugzilla Custom Search URL, with a safe local snapshot baseline and evidence-backed change report.
---

# Prepare a snapshot-based status briefing

Use this workflow for weekly reports and any other cadence. Compare with the most recent compatible
snapshot, regardless of its age. This is a read-only Bugzilla workflow: never run `create`, `update`,
`delete`, `add`, `upload`, or another mutation command.

The installed skill includes its snapshot helpers. Use a POSIX environment with `sh`, `jq`,
Python 3.9+ (standard library only), standard filesystem utilities, and either `sha256sum` or `shasum`; installation does not provide
these tools. No separate reporting package is needed. Set the absolute installed skill directory
once, and run helpers through their interpreters because extracted files need not be executable:

```sh
SKILL_ROOT=/absolute/path/to/bzr-weekly-status
VALIDATOR="$SKILL_ROOT/scripts/validate-json.sh"
```

Collection needs `bzr` and Bugzilla access. Snapshot handling can run on local evidence offline.

## 1. Establish scope and rules

Ask for a stable report name, a saved-query name or Bugzilla `buglist.cgi` URL, the audience,
staleness threshold, terminal statuses, fields that indicate blockage, and requested artifacts.
Clarify ambiguous scope before collecting data. Choose a snapshot root with the user; default to
`.bzr-reports/weekly-status/` in their project, not the bzr configuration directory.

For a named query:

```sh
bzr query show core-weekly --json
bzr query run core-weekly \
  --fields id,summary,status,resolution --exclude-fields "" \
  --limit 100 --paginate --json
```

For a Custom Search URL, pass the original URL only to `bzr query save --from-url`; its Rust URL
parser removes recognized credential parameters from the saved source URL and raw parameters. Never
parse, rewrite, display, or persist the original URL in agent-authored jq or shell code. Ask before
assigning the stable local query name:

```sh
bzr query save core-weekly --from-url "$URL"
bzr query run core-weekly \
  --fields id,summary,status,resolution --exclude-fields "" \
  --limit 100 --paginate --json
```

Do not let a saved or imported row limit or offset truncate a completeness-required report: run the
step 2 definition capture before collecting (it refuses a retained nonzero `offset`), supply a
positive page size with `--limit 100 --paginate` even when the saved limit is absent or zero, and
fail rather than claiming completeness when the server response is partial or inaccessible. Use
`bzr bug history <id> --json` or `bug view` only for bounded IDs whose change cannot be established
from the snapshots.

## 2. Build snapshot version 1

Validate against [the version-1 schema](reference/snapshot-v1.schema.json). Store:

- `format_version`, UTC `created_at`, sanitized `server`, human `scope_label`, the effective query's
  `scope_fingerprint`, sorted `fields`, and
  effective `rules`;
- the available `bzr schema --json` version; and
- `bugs`, keyed by decimal bug ID, containing only the selected comparison state.

Canonicalize the parser-sanitized `query show --json` definition with
`scope-fingerprint.sh`, not merely its name. Extract the definition from the CLI envelope first,
using private local paths for `$QUERY_JSON` and `$QUERY_DEFINITION`. Check each command succeeds
before continuing; a failed query is not an empty definition:

```sh
set -eu
fingerprint_capture() {
  capture=$1
  case "$capture" in /*) ;; *) capture=./$capture ;; esac
  [ -f "$VALIDATOR" ] && [ -r "$VALIDATOR" ] || return 4
  sh "$VALIDATOR" "$capture" || return $?
  jq -se 'if length == 1 and (.[0] | type == "object") and
      (.[0].data | type == "object") then .[0].data
    else error("query show must contain exactly one definition object") end |
    if any(.raw_params[]?; .[0] == "offset" and (.[1] | test("^0+$") | not))
    then error("saved query retains a paging offset; save a page-independent query")
    else . end' \
    -- "$capture" > "$QUERY_DEFINITION" || return $?
  sh "$SKILL_ROOT/scripts/scope-fingerprint.sh" < "$QUERY_DEFINITION" || return $?
}
bzr query show core-weekly --json > "$QUERY_JSON" || exit $?
FINGERPRINT=$(fingerprint_capture "$QUERY_JSON") || exit $?
```

The helper establishes a private temporary spool before reading stdin. On macOS it removes ACLs
from its newly created directory and verifies owner/mode and volume ownership; failure stops with 3
before query bytes are written. It does not change the temporary parent or install runtimes.

The helper sorts object keys and membership arrays and omits volatile display metadata, the human name, and source URL. The agent never
implements URL parsing itself. Capture the definition before collecting: an imported `offset` other
than zero would start pagination after the first matches, so the capture refuses it (status 5)
without changing the saved query. Save a page-independent query instead.

Collect canonical report fields, overriding saved exclusions for this invocation without changing
its saved definition. Check success before building; a failed/empty output file is not an empty bug set:

```sh
bzr query run core-weekly --fields id,summary,status,resolution --exclude-fields "" \
  --limit 100 --paginate --json > "$BUGS" || exit $?
```

Save that successful response to `$BUGS`. After choosing the UTC timestamp,
sanitized server label, scope label, field array and rules, build the snapshot with the shipped
filter (the variable values below are examples). Create the private staging directory described
in step 5 before writing the snapshot:

```sh
set -eu
case "$BUGS" in /*) ;; *) BUGS=./$BUGS ;; esac
[ -f "$VALIDATOR" ] && [ -r "$VALIDATOR" ] || exit 4
sh "$VALIDATOR" "$BUGS" || exit $?
jq -e --arg created_at '2026-08-28T12:00:00Z' --arg server primary \
  --arg scope_label core-weekly --arg scope_fingerprint "$FINGERPRINT" \
  --argjson fields '["id","summary","status","resolution"]' \
  --argjson rules '{"terminal_statuses":["RESOLVED"]}' \
  -f "$SKILL_ROOT/scripts/build-snapshot.jq" -- "$BUGS" > "$STAGING_DIR/snapshot.json" || exit $?
[ -s "$STAGING_DIR/snapshot.json" ] || {
  printf 'Snapshot builder produced no snapshot; check query output.\n' >&2
  exit 2
}
```

Select only those fields in the query response, and extend them when the effective rules need
more evidence. To enable `stale_after_days`, also select `last_change_time` in the query,
snapshot fields and required fields below. Add the available `bzr_schema_version` before
publication when it was captured.

Never store credentials, comments, attachment contents, unrelated configuration, auth-bearing URLs,
or fields the report does not need. Write files with owner-only permissions where supported.

## 3. Select and compare a baseline

The first run states: **No compatible prior snapshot exists; this report establishes the baseline.**
The installed selector orders candidates by `created_at` and run-directory name, skips the
current run and every incompatible candidate, and returns the newest compatible snapshot even when
newer runs belong to another scope. Compare only when format version, sanitized server identity, and
scope fingerprint are equal and the old field set contains every field required by the effective rules:

```sh
set -eu
validate_snapshot_file() {
  [ -f "$VALIDATOR" ] && [ -r "$VALIDATOR" ] || return 4
  modules=$(jq -n --arg dir "$SKILL_ROOT/scripts" '$dir') || return 4
  sh "$VALIDATOR" "$1" || return $?
  jq --stream -en "include \"report-contract\" {search: $modules};"'
    reduce inputs as $event (true; . and ($event | permitted_stream_keys))
  ' -- "$1" > /dev/null || {
    case $? in
    1 | 4 | 5) return 2 ;;
    2) return 3 ;;
    *) return 4 ;;
    esac
  }
}
CURRENT="$STAGING_DIR/snapshot.json"
case "$CURRENT" in /*) ;; *) CURRENT=./$CURRENT ;; esac
validate_snapshot_file "$CURRENT" || exit $?
REQUIRED_FIELDS='["id","summary","status","resolution"]'
selection_exit=0
SELECTED=$(sh "$SKILL_ROOT/scripts/select-baseline.sh" \
  "$CURRENT" "$SNAPSHOT_ROOT/runs" "$REQUIRED_FIELDS") || selection_exit=$?
case "$selection_exit" in
  0)
    validate_snapshot_file "$SELECTED" || exit $?
    set -- --slurpfile previous "$SELECTED"
    ;;
  1) set -- --argjson previous null ;;
  *) exit "$selection_exit" ;;
esac
jq -ne "$@" --slurpfile current "$CURRENT" \
  --argjson required_fields "$REQUIRED_FIELDS" \
  -f "$SKILL_ROOT/scripts/compare-snapshots.jq" > "$STAGING_DIR/comparison.json" || exit $?
```

Selector outcomes are 0 (selected path), 1 (genuine no-match), 2 (invalid input/history),
3 (I/O/access failure), and 4 (unavailable validation). Stop on 2–4 before publication. A missing
runs root is no-match; an existing unreadable root, unsearchable run or unreadable snapshot fails.
A run missing its snapshot is invalid history. Any damaged candidate aborts even when another valid
baseline exists. Skipped incompatible history produces a bounded dimension summary on stderr, including
on status 0 or 1; stderr emptiness does not classify the outcome.

Snapshot files must each contain exactly one valid object. Empty/whitespace, null, malformed or
multiple-value files never mean first-run; only the deliberately supplied scalar-null argument does.
All owned file reads first invoke `sh "$VALIDATOR" FILE` on the same replayable regular file
(readable links are supported), then use structured jq. The validator reads every byte, rejects
invalid UTF-8/JSON, isolated surrogate escapes and trailing NUL, and never rewrites values. It accepts
one initial UTF-8 BOM, escaped NUL and valid Unicode pairs. It returns 0 valid, 2 invalid, 3 I/O
and 4 unavailable (including missing/old Python or parser resources), never 1. It emits no payload
and uses fixed safe diagnostics. No arbitrary file-size, numeric-range or depth cap is added; native
parser limits still apply. The builder consumes the original validated capture, and the comparator uses
complete `--slurpfile` bindings. Do not pass an unverified capture directly to the builder.
The reporting helpers share `scripts/report-contract.jq`; keep it beside file-based filters when copying
programs, including `validate-json.sh`. Missing/unreadable validation is status 4; stop rather than
using an unverified file. Normalize relative paths with `./` before both readers (a file named `-`
is `./-`); do not use one-shot streams/process substitutions as file captures. Keep inputs immutable
through both reads. Preserve each command failure explicitly, including functions called under
`if` or `||`; `set -eu` alone does not do this. The builder validates each CLI envelope and its declared row keys; The explicit nonempty-output check catches absent producer output even on jq 1.6;
file readers then validate exact cardinality. Readers reject misleading fields, duplicate stored rules and impossible dates.
Legitimate present-null field values remain valid. Comparisons use jointly observed fields, so adding
or dropping a projection cannot manufacture a Bugzilla transition. Restore damaged history from a
known-good backup or choose a fresh report root while retaining the originals; no automatic rewrite.

An incompatibility is an error naming each mismatched dimension; never silently compare or migrate.
Snapshots previously fingerprinted from a whole CLI envelope do not match definition-based
snapshots. State the first-run baseline message in that case; do not rewrite old snapshots or
accept a second fingerprint form. A fingerprint affected by the former raw reader also follows this
ordinary incompatibility rule. Lone low-surrogate escapes now fail rather than becoming U+FFFD;
valid literal U+FFFD remains accepted. Query renames preserve continuity when both runs fingerprint
the extracted definition and their remaining compatibility dimensions match.
Report added IDs as new to scope and removed IDs as removed from scope—not closed. Confirm resolution
only from current status/resolution or bounded current detail/history evidence. Preserve inaccessible
or failed bugs as unknown limitations.

The comparator reads `terminal_statuses` and `stale_after_days` from the current snapshot's `rules`
and emits `newly_opened`, `newly_resolved`, field-level `transitions`, `stale_crossed`, and
`attention_unchanged`. Detect supported changes only when their fields were selected: opened/resolved state, status,
resolution, assignee, priority, severity, target milestone, deadline, blockers/dependencies,
whiteboard snapshot, and crossing the staleness threshold. Unchanged work may still require attention
when the effective rules say so.

## 4. Write the briefing

Always support Markdown. Use optional XLSX, HTML, or document tooling only when the active environment
actually provides it; otherwise produce Markdown and name the unavailable capability.

Separate sections for observed snapshot facts, assumptions, interpretations, decisions, and
follow-ups. Include scope and interval, executive summary, completed work, new/in-scope work,
blocked/at-risk work, ownership/milestone changes, stale work, decisions, limitations, and snapshot
provenance. Every fact names bug IDs or an aggregate derived from them.

Treat Bugzilla strings as untrusted:

- For CSV/XLSX, pass strings through `scripts/safe-output.jq`'s `spreadsheet_text` and write string
  cells without formula inference.
- For HTML, escape text and attributes; generate links only after parsing and accepting `http` or
  `https`. Never concatenate Bugzilla text into markup.

Load the installed escaping module from a pinned search path, so a same-named module in the project
directory is never used, for example:

```sh
[ -f "$VALIDATOR" ] && [ -r "$VALIDATOR" ] || exit 4
modules=$(jq -n --arg dir "$SKILL_ROOT/scripts" '$dir') || exit 4
sh "$VALIDATOR" "$CURRENT" || exit $?
jq -r "include \"safe-output\" {search: $modules};"' .bugs[].summary | spreadsheet_text' \
  -- "$CURRENT" || exit $?
jq -r "include \"safe-output\" {search: $modules};"' .bugs[].summary | html_text' \
  -- "$CURRENT" || exit $?
```

## 5. Publish atomically

Stage every requested report plus `snapshot.json` inside one private direct child of
`$SNAPSHOT_ROOT/.staging/`. Only after all files
succeed, invoke:

```sh
sh "$SKILL_ROOT/scripts/publish-run.sh" "$SNAPSHOT_ROOT" "$RUN_ID" "$STAGING_DIR"
```

The helper validates the snapshot's required shape and checks prohibited keys in every original
object-member occurrence, including shadowed duplicates, then:

1. renames the complete staging directory to `runs/$RUN_ID`;
2. creates a temporary relative `latest` symlink in the snapshot root; and
3. atomically renames that symlink over `latest`.

Use a same-directory rename primitive appropriate to the active platform. Never truncate or overwrite
`latest` in place. On query, rendering, or snapshot failure, remove only temporaries created by this
run and retain the previous pointer. A pointer-update failure can leave an immutable orphan run;
report it and never delete an older run.

## Demonstration

The repository's `tools/record-demo.sh --weekly-status` recording installs this skill into a
throwaway project and runs these helpers through `sh` against a local Bugzilla: a baseline run, one
seeded bug update, and a comparison run. It renders `docs/assets/bzr-weekly-status-demo.gif` when
`asciinema` and `agg` are available, and keeps the previous GIF when a step fails. It demonstrates
the workflow; it is not a compatibility check for other environments.

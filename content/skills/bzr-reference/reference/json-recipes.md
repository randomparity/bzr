# bzr --json + jq recipes

All read paths support `--json`. Output is wrapped in a versioned envelope —
`{"schema_version": "4.0.24", "data": <payload>}` — so read fields under `.data`.
Pipe to `jq`. (`--output ndjson` records stay bare; see below.)

**Pipeline trap:** every recipe below is `bzr ... | jq ...`. `$?` after a
pipeline is the *last* command's exit status — jq's, not bzr's — so a bzr
failure (auth, network, a missing bug) can be swallowed while jq happily
parses an empty or error stream. Capture bzr's stdout, check bzr's own exit
code, then parse — the same pattern `bzr-triage-bug` uses for stderr
(`2>err.json`):

```
out=$(bzr bug view 12345 --json) status=$?
[ "$status" -eq 0 ] || { echo "bzr failed: $status" >&2; exit "$status"; }
echo "$out" | jq -r '.data.summary'
```

```
# The contract version itself
bzr --server-url https://bugzilla.example.com schema --json | jq -r '.schema_version'

# Public read-only Bugzilla, no config or API key
bzr --server-url https://bugzilla.example.com server info --json | jq -r '.data.version'

# Bug ids from a search
bzr bug search "memory leak" --json | jq -r '.data[].id'

# A single bug's assignee and status
bzr bug view 12345 --json | jq -r '.data.assigned_to, .data.status'

# Attachment file names on a bug
bzr attachment list 12345 --json | jq -r '.data[].file_name'

# The same across several bugs in one call
bzr attachment list 12345 12346 --json | jq -r '.data[] | "\(.bug_id) \(.file_name)"'

# Component update input schema (RHBZ updates require an API key)
bzr schema component-update-input
# Targets may come from JSON or flags; repeated targets must agree.
# CLI false overrides JSON true; omitted/null fields preserve existing values.
bzr --dry-run component update --from-json update.json --is-active false

# Component names of a product
bzr product view Fedora --json | jq -r '.data.components[].name'

# Which status values a bug can move to
bzr field list status --json | jq '.data[] | select(.name=="NEW") | .can_change_to'

# Pending flags by last change, including attachment requests
bzr bug requests --direction both --json \
  | jq '.data[] | {flag, direction, other_party, bug_id, attachment_id, modification_date}'

# Count of your open bugs (client side)
bzr bug my --status \!CLOSED --json | jq '.data | length'

# Match count without fetching the rows (server side, cheaper)
bzr bug list --product Foo --status NEW --count --json | jq '.data.count'

# Which server a key actually resolved against, before a write
bzr whoami --json | jq -r '.data.server_name, .data.auth_mode'

# Show candidates before filing. Check bzr's exit status before interpreting the array.
bzr bug possible-duplicates --summary "Printer stops" --json \
  | jq '.data[] | {id,summary,status,resolution}'

# Everything blocking a bug, two hops out
bzr bug links 12345 --recursive --depth 2 --json \
  | jq -r '.data[] | select(.relation=="depends_on") | "\(.id)\t\(.status)\t\(.summary)"'

# Preserve every requested ID/alias outcome while reading complete adjacency
bzr bug adjacency 00123 release/2026 missing-alias --json \
  | jq '{requests: .data.requests, bugs: [.data.bugs[] | {id, blocks, depends_on}]}'

# Who last touched the status field (history records are flattened, one per field)
bzr bug history 12345 --field status --json \
  | jq -r '.data[] | "\(.when) \(.who) \(.old_value)->\(.new_value)"'

# The same across several bugs; only multi-ID records carry bug_id
bzr bug history 12345 12346 --field status --json \
  | jq -r '.data[] | "\(.bug_id) \(.when) \(.old_value)->\(.new_value)"'

# What the server will let you do, before planning a mutation
bzr server capabilities --json | jq '.data.status_transitions'
```

## Observe pagination metadata

Search/list/my/query-run and links JSON include `.meta.truncated` as true or false.
For a single bounded search, `.meta.next_offset` appears only when an extra match
was observed; `.meta.offset` is the initial effective window. Combined `bug my`
uses `.meta.categories.assigned|created|cc` with independent cursors and no union
cursor. `--paginate` with a positive limit exhausts matches from the effective
initial offset. For all matches, use a saved query or URL without a retained
nonzero offset and check `.meta.offset`. False cannot detect a server cap hiding
the probe row. Links has a cap and flag only.

```bash
bzr bug list --product Foo --limit 50 --json | jq '{meta, ids: [.data[].id]}'
```

Truncated NDJSON results automatically emit one `event: truncated` object on stderr,
without requiring `--progress`. Keep stderr separate from bare stdout records.
After a binary upgrade, reinstall existing dependency-analysis skills with the same
`bzr skills install` agent and scope options to refresh the embedded collector.

## Streaming with `--output ndjson`

`--output ndjson` emits one compact JSON record per line for list results — ideal
for large result sets and line-oriented tooling (`jq -c`, `grep`, `while read`).
ndjson records are **bare** (no `schema_version` envelope and no `.data`
wrapper), so read fields directly; it is the stable shape for pinned automation.
Read the contract version out of band via `bzr schema --json` (`.schema_version`)
or `bzr --version`.

```
# One bug per line; pull two fields from each (bare records — no .data)
bzr bug list --product Foo --status NEW --output ndjson | jq -c '{id, summary}'

# Stream a saved query and act per row as it arrives
bzr query run my-open --output ndjson | while IFS= read -r line; do
  echo "$line" | jq -r '"#\(.id) \(.status)"'
done
```

Note: under `--json`, multi-id `bug view` puts results at `.data.bugs[]`;
single-id output is the object at `.data`. Check with `jq '.data | has("bugs")'`
if unsure.

## Project to cut tokens with `--fields`

Most list/view read verbs, `whoami`, `server info`/`capabilities`,
`field aliases`, `config show` and `template`/`query` `list`/`show` accept `--fields <a,b,c>` / `--exclude-fields <a,b,c>`
to trim the JSON object to the keys you actually need. Field names are the verb's
`--json` keys (top-level only). This cuts tokens and latency on large results —
a 200-comment thread fetched for a tag index, an attachment list fetched for file
names and sizes — without post-filtering in `jq`. `template list` and `query list`
print an object keyed by name; there the flags select keys inside each entry, and
every name stays.

```
# Comment thread as a lightweight index (no bodies)
bzr comment list 12345 --json --fields id,creator,creation_time | jq '.data'

# Attachment metadata only, streamed
bzr attachment list 12345 --output ndjson --fields file_name,size

# When a bug changed status, without the other keys
bzr bug history 12345 --field status --json --fields when,new_value | jq '.data'

# What the server supports, without the long custom-field list
bzr server capabilities --json --exclude-fields custom_fields | jq '.data'

# Which product each saved template files against
bzr template list --json --fields product | jq '.data'

# Drop noisy nested keys instead of listing every key you want
bzr product view Fedora --json --exclude-fields components,versions,milestones | jq '.data'
```

Rules: an unknown field name (or a selection that removes every key) exits 7;
selecting a key a record does not carry yields a sparse object (e.g.
`--fields data` on `attachment list`); table output ignores the flags with a
warning, so always pair them with `--json` or `--output ndjson`. `bug
list`/`view`/`search`/`my` and `query run` support the same flags with alias-aware
field names; `bug history` and `bug links` take only their own `--json` keys.

**Exception: `bug view` is lenient where every other verb exits 7.** An
unknown or mistyped `--fields`/`--exclude-fields` selection on `bug view`
yields an empty `{}` object and exits **0**, with a one-line warning on
stderr — `bug list`, `bug my`, `bug search`, and `query run` still exit 7 for
the same case. Check stderr, not just the exit code, before assuming a `{}`
result means the bug has no matching fields.

### Inspect bundled skills without installing

```bash
bzr --json skills list | jq '.data[] | {name, source_version, source_commit, sha256}'
bzr --json skills list --agent all --project . | jq '.data[] | {name, installations}'
bzr --output ndjson skills list
bzr schema skills-list
```

Without selectors, listing reads the compiled payload without resolving a home
or installation root. The scoped project example reads the selected layouts beneath
that project and reports their installation observations.
`skills-list` describes one record; the JSON envelope contains an array of those records.

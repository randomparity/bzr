# ADR 0259: One NDJSON record per item, and past-tense actions, in the next major

## Status

Accepted (2026-12-24) for #1382; scheduled for the next major release, not implemented by this
record. Builds on ADR 0007 (versioned contract) and ADR 0010 (field selection).

## Context

`--output ndjson` prints one line per element when a result is an array. These reads wrap
their items in an object, so the whole result is one line: `template list`, `query list`,
`comment search-tags` and `bug view` with several IDs (without `--web`, which already prints one
record per line). `skills install` reports the action `install`; every other completed mutation uses
a past-tense value. `bug tag` and `comment tag` report different things about tags. Fixing any of
these in place would break consumers.

The current examples below were captured from a build of `509f951f` (schema 4.0.14), with a mock
server for the Bugzilla reads.

## Decision

All of the following ship together, in the release that raises `SCHEMA_VERSION` to its next
major. Until then the current shapes stay.

### NDJSON records

**Template and query list** print one line per entry, sorted by name. A line has the shape that
`template show` and `query show` already print: `name` first, then the stored fields.

```text
now:   {"alpha":{"component":"kernel"},"zeta":{"product":"Fedora","priority":"high"}}
next:  {"name":"alpha","component":"kernel"}
       {"name":"zeta","product":"Fedora","priority":"high"}

now:   {"mine":{"kind":"search","quicksearch":"crash"},"open":{"kind":"list","product":["Fedora"],"status":["NEW"]}}
next:  {"name":"mine","kind":"search","quicksearch":"crash"}
       {"name":"open","kind":"list","product":["Fedora"],"status":["NEW"]}
```

**Comment search tags** prints one JSON string per line, as the `bzr schema` list does.

```text
now:   {"items":["needs-info","needs-review"]}
next:  "needs-info"
       "needs-review"
```

An empty result of these three commands prints no line. Today it prints `{}` or `{"items":[]}`.

**Bug view with several IDs** (without `--web`) prints one line per requested ID, in argument order, repeats
included. A line is either the bug, as `bug view` prints it for one ID, or a failure, with the
keys an entry of `failed` has today.

```text
bzr --output ndjson bug view 1 secret 3 --permissive --fields id,summary
now:   {"bugs":[{"id":1,"summary":"Bug 1"},{"id":3,"summary":"Bug 3"}],"failed":[{"id":"secret","error":"Bugzilla API error: You are not authorized to access bug secret. (code 102)","error_type":"api","exit_code":4}]}
next:  {"id":1,"summary":"Bug 1"}
       {"id":"secret","error":"Bugzilla API error: You are not authorized to access bug secret. (code 102)","error_type":"api","exit_code":4}
       {"id":3,"summary":"Bug 3"}
```

- **Telling them apart.** A line is a failure if and only if it has the key `error`. A bug has
  fixed keys plus `cf_*`, `target_release` and `sub_components`, so it never has that key. Do not
  use `id`: it is a string in a failure (the argument as typed), and `--fields` can remove it
  from a bug. Field selection never applies to a failure.
- **Exit code.** Unchanged. Without `--permissive` the first failure ends the command with that
  error's exit code, the error on stderr and nothing on stdout, so failure lines never appear.
  With `--permissive`, an ID that the server reports as not found, invalid or not accessible becomes
  a failure line and the command exits 0, even if every line is a failure. Any other error still ends the command
  with nothing on stdout. `exit_code` in a line describes that bug, not the command.

### Action names

`action` holds the past tense of a completed mutation, or `dry-run` for a preview. `skills install`
changes from `install` to `installed` in `--json` and NDJSON. There is no alias: no release prints
or accepts both. The other values already follow the rule and stay.

```text
now:   {"resource":"skills","action":"install","agent":"codex",...}
next:  {"resource":"skills","action":"installed","agent":"codex",...}
```

### Requested and resulting tags

`added` and `removed` are the requested delta: what the caller asked for. They do not say that a
tag was new, or that a removed tag had been there. `tags` is the resulting set. The shapes stay:

| Command | Reports | Example |
|---|---|---|
| `bug tag` | requested delta | `{"bug_id":1,"added":["spam"],"removed":["old"],"resource":"bug","action":"updated"}` |
| `comment tag` | resulting set, as the server returned it | `{"comment_id":5,"tags":["needs-info","spam"],"resource":"comment","action":"updated"}` |
| either, with `--dry-run` | requested delta, in `changes` | `{"resource":"comment","action":"dry-run","ids":[5],"changes":{"add":["spam"],"remove":["old"]}}` |

`bug tag` does not read the bug again. To get the resulting personal tags, run
`bzr --api xmlrpc bug view <ID> --fields tags`.

### What stays the same in `--json`

The envelope, the name-keyed maps of template and query list, `{"items":[...]}` and
`{"bugs":[...],"failed":[...]}`. Only the `skills install` action value changes there.

## Consequences

| Change | What breaks | New reading |
|---|---|---|
| Template and query list | lookup by key, `to_entries` | `select(.name == "alpha")` |
| Comment search tags | `.items[]` | `.` |
| Bug view, several IDs | `.bugs[]`, `.failed[]` | `select(has("error") \| not)`, `select(has("error"))` |
| Skills install | a comparison with `"install"`; validation against the old schema | compare with `"installed"` |

NDJSON lines carry no version, so a consumer that supports both contracts reads `.schema_version`
from `bzr --json schema` first. No new schema is published: `multi-bug-view` and `search-result`
keep describing `--json`, a bug line follows `bug`, and a failure line follows the items of `failed`
in `multi-bug-view`.

For the four reads (not `skills install`) an NDJSON line is then no longer the `--json` `data`
payload. The implementing change therefore also updates the advice on pinned automation in
`docs/bzr-cli.md` and the `bzr-reference` skill.

Related work:

- **#1445 (ADR 0255) and #1446 (ADR 0256).** `bug history` and `attachment list` with several IDs
  already print flat records with `bug_id`, and stay as they are. Their skipped bugs appear only
  on stderr. One bug gives any number of records there, so a line cannot stand for a bug.
- **#1376 (#1466 to #1468).** None of this exists yet. #1468 will let template and query lists
  select fields inside each entry. `name` will not be one of them: an NDJSON line will keep it
  whatever is selected, and an entry that lacks the selected fields will still print its line.
  Invalid selections will exit 7 (ADR 0010). `comment search-tags` will get no `--fields` or
  `--exclude-fields`, because a tag is a string and has no fields; #1376 should drop it from its
  list.
- **ADR 0243** changes the exit code for all-unknown `bug view --fields` in the same major.

### Future acceptance tests

The implementing change updates `SCHEMA_VERSION` and its copies (ADR 0007), and proves:

1. Template and query list, NDJSON: two entries give two lines sorted by name, each equal to the
   `show` line; none give no output. `--json` is still a map.
2. Comment search tags, NDJSON: two tags give two JSON strings; no match gives no output. `--json`
   still has `items`.
3. Bug view, NDJSON, `--permissive`: good, failing, good and repeated IDs give one line each in
   order; only the failing one has `error`; exit 0. The same holds with `--fields summary`, and
   when every ID fails. A bug line equals the single-ID line.
4. Bug view, NDJSON: without `--permissive` a failing ID gives empty stdout and the error's exit
   code, and so does a connection error with it. `--json` still has `bugs` and `failed`.
5. Skills install: both formats print `installed`, and `skills-install-result` accepts only that.
6. `bug tag` for a tag that is already set still lists it in `added`; `comment tag` returns the
   full set.

Tests 1 to 6 need functional coverage in phases 08, 08e, 13, 14, 15 and 18c; 18c now asserts `install`.

### Left out of #1342

- **Adding `resource` and `action`, and typed mutation results.** Shipped in #1381 (PR #1451).
- **`server` instead of `name` in `auth` results.** Stays: it holds the configured server alias,
  and a rename would break readers without telling them more.
- **Batch mutation results** (`bug create` and `bug update` batches, `attachment upload` and
  `download`). They stay one object: each summarizes one operation, with context that has no place
  in a per-bug line, and exits 11 on partial failure.
- **`bug adjacency`.** Stays one object under ADR 0024.
- **The runtime change.** Owned by the next-major maintainers.

## Considered & rejected

- **Leave the shapes as they are.** judgment: consumers keep four special cases for one format.
- **Change them in a minor release with an alias.** judgment: a line cannot be both the wrapper and
  a record, and the operator decided against an alias for the action.
- **Add a type key to every bug view line.** judgment: a bug line would no longer match `bug view`
  for one ID or `bug list`, and `error` already separates the two.
- **Keep failures on stderr, as `bug history` does.** judgment: the operator decided on a record
  per failure, and stdout would lose what `failed` reports today.
- **Exit 11 when a `--permissive` view has failures.** judgment: the option exists to accept them,
  and the lines name them.
- **Print tags as `{"tag":"..."}`.** judgment: the server returns only strings, so the object adds
  a key and no information.
- **Turn the `--json` maps and wrappers into arrays too.** judgment: the defect is in the line
  format only.
- **Add the requested delta to `comment tag`, or a second read to `bug tag`.** judgment: the caller
  already knows the request, and the read costs a round trip and can race with another change.

# Schemas for bug links, server info and progress events (#1470)

[ADR 0007](../../adr/0007-json-output-schema-version-envelope.md) governs new schemas: an additive
change, so `SCHEMA_VERSION` goes from 4.0.16 to 4.0.17.
[ADR 0011](../../adr/0011-progress-ndjson-stream.md) and
[ADR 0244](../../adr/0244-machine-readable-truncation.md) define the events. No new decision needs a
record.

## Published schemas

| Output | Schema | Describes |
|---|---|---|
| `bug links` | `bug-link` | one record of the array |
| `server info` | `server-info` | the whole object |
| stderr events | `progress-event` | one event line |

All objects are closed. `extensions` is a map that accepts any extension name.

- **`bug-link`** — the six keys of `BUG_LINK_FIELDS`, all required. `summary` and `status` are
  nullable. `depth` is 1 to 10, the range of `--depth`. bzr computes `direction` from `relation`, so
  the schema ties them: `depends_on`, `dupe_of` and `regressed_by` are `out`, the others `in`.
- **`server-info`** — `version` and `extensions`, both required. An entry always has `version`, which
  is null when the server reports none. bzr builds the entry from its own type, so other keys that a
  server sends are not printed and the entry can be closed.
- **`progress-event`** — `oneOf` with one branch for each `event` value, and one for each metadata
  shape of `truncated`: a search window, the categories of `bug my`, and the cap of `bug links`. The
  shapes and bounds are those of `meta` in `envelope`. An event is only printed when rows were left
  out, so `truncated` is always true. The page rule in `$defs` is a copy, so that the document stands
  alone; a test keeps the copies equal. `exit_code` has the bounds of the `error` schema, and
  `error_type` is an open string as it is there.

The description of `progress-event` says that stderr also carries other lines, that `truncated` does
not need `--progress`, and that the other events do.

## `resource` values

`action-result`, `tag-result` and `config-result` share one copied list of eight values. The commands
print fewer:

| Schema | Printed | Removed from the schema |
|---|---|---|
| `action-result` | `bug`, `attachment`, `comment`, `user`, `group`, `product`, `component` | `server` |
| `tag-result` | `comment` | the other seven |
| `config-result` | `server` | the other seven |

No command prints a removed value under these schemas, so no output stops validating. The
description of `config-result` also names the keyring commands, which print it. The copied
`action` lists, and the `resource` lists of other result schemas, have the same defect. The issue
does not name them; they are reported, not changed.

The shorter lists narrow the published schemas without a change to what commands print, so the version
change stays a patch.

## Descriptions

- `raw_params` in `query` and `query-list`: the URL parser stores each parameter that it does not map
  to a filter, so `quicksearch`, `order` and the time filters land there.
- `auth_method` in `config`: a method stored for another URL is not shown.

## Failure model

1. **Actors and deployments** — an agent, script or operator that validates `bzr` output, and the
   maintainers who change these types.
2. **Invariants at stake** — the published contract accepts what these commands print; output does
   not change.
3. **Accepted failure classes**
   - At least one category of a categories event is truncated. The schema does not state it, because
     `envelope` does not.
   - The tests run the commands that emit the three result schemas today. A new command that prints
     one of them needs its own row in the test table. The keyring commands run against the in-memory
     test store, so a build without the `keyring` feature does not test them.
   - A live server cannot reach the 1,000-bug cap cheaply, so unit tests cover the links event.
   - The schemas describe unselected output, as the CLI guide says.
4. **Covered elsewhere** — output shape changes: #1382; command-to-schema mapping: #1384.

## Testing

- Drift tests validate the bytes of the real writers and emitters, and reject a missing key, an
  unknown key, a wrong type, a wrong `relation` and `direction` pair, and an unknown event.
- The declared keys equal `BUG_LINK_FIELDS` and `SERVER_INFO_FIELDS`. The page rule equals the one in
  `envelope`.
- A test matches on `ProgressEvent` and `ResultMetadata` without a wildcard, so a new variant does
  not compile until the test names it. The maintainer must also add it to the list of events that
  the test compares with the schema.
- For each of the three result schemas, a table of commands runs against a mock server or a config
  file. The printed `resource` values equal the schema's list.
- Functional phase 18 checks live output against the printed schemas: links, server info over REST and
  XML-RPC, and `page`, `done`, `error` and the search `truncated` event without credentials; `batch`
  and the categories event with them. A proxy fixture supplies named extensions.

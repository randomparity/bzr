# Multi-bug history and field filter (#1445)

Decision record: [ADR 0255](../../adr/0255-bug-history-multi-id.md). Governing
precedent: ADR 0049 (sequential multi-ID reads) and ADR 0008 (history records).

## Interface

```text
bzr bug history <ID>... [--since <DATE>] [--field <NAME>]... [--permissive]
```

- `<ID>...`: one or more numeric IDs, read in argument order. Duplicates are read and
  printed again. As with `comment list`, the count is not capped.
- `--field <NAME>`: repeatable. A change is kept when its field matches one of the given
  names. An entry whose changes are all dropped disappears. Blank names exit 7.
- `--permissive`: with one ID, exits 7. This and the blank-name check run before any
  connection.

### Name matching

`history_field_key` reduces a name to its comparison key: trim, lowercase, resolve
`FIELD_ALIASES`, translate that table's six database names to the REST names Bugzilla
history emits, then resolve `BugField` aliases. It applies to the requested name and
the server's name. The alias set is exactly those two registries; other names,
including `cf_*`, compare case-insensitively as they are.

| Requested | Matches server field |
|---|---|
| `status`, `BUG_STATUS` | `status`, `bug_status` |
| `severity`, `bug_severity` | `severity`, `bug_severity` |
| `assignee`, `assigned_to` | `assigned_to` |
| `group`, `bug_group` | `groups`, `bug_group` |
| `CF_Release` | `cf_release` |

### Output

- One ID: unchanged table, JSON and NDJSON shapes. A filter that leaves nothing gives
  the existing empty result (`No history for bug #N.` or `[]`), as `--since` does.
- Several IDs, table: a `Bug #N` header per readable bug, with a blank line between
  bugs. A bug without changes prints its `No history` line under its header.
- Several IDs, JSON/NDJSON: one flat array or stream in ID order. Each record is the
  single-ID record plus `bug_id`.
- Several IDs, all skipped: an empty array under `--json`, nothing on stdout otherwise.

### Failures

| Condition on a history read | Default | `--permissive`, several IDs |
|---|---|---|
| `NotFound`, API 100/101/102 | abort with that error | `bug N: <error>` on stderr, continue |
| Row with another bug's `id` | abort, exit 10 | abort, exit 10 |
| Authentication, transport, TLS, any other error | abort | abort |

After the loop, `S of N bugs could not be read` goes to stderr when S is above zero, and
the command exits 0. JSON output is written only after all reads finish, so an abort
leaves stdout empty. A table abort leaves the earlier bugs printed, as `comment list`
does. A failed comment correlation read still only warns (ADR 0008); for several IDs the
warning names the bug.

## Components

- `src/commands/runtime/shared/multi_bug.rs` (new): `validate_permissive` and
  `PermissiveReads`. They move out of `src/commands/comment/list.rs`, whose behavior
  does not change; its private copies are removed. `bug view` keeps its own loop because
  it reports failures in its payload.
- `src/client/resources/bug.rs`: identity check in `get_bug_history_since`.
- `src/types/field.rs`: `history_field_key`.
- `src/output/resources/bug.rs`: crate-private `BugHistoryRecord` and its writer. The
  table header reuses the public `write_comment_bug_header` unchanged.
- `src/cli/bug/history.rs`, `src/commands/bug/history.rs`: arguments, filter, loop.
- Contract companions: `schemas/history.json`, `SCHEMA_VERSION` 4.0.13 and its pinned
  copies, CLI reference, README, three skills.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr` against a
   stock Bugzilla 5.0–5.3 or Red Hat Bugzilla, with or without credentials.
2. **Invariants at stake** — changes are never attributed to another bug; single-ID
   output shapes; the published `history` schema; exit codes; no credential in new
   diagnostics.
3. **Accepted failure classes**
   - A name history does not use gives an empty result: checking names would add a
     request and a failure path to a read. Help and the CLI reference say that names match
     the `field` values history emits, and that flag changes appear as `flagtypes.name`.
   - Stdout alone does not show skipped bugs: stderr does, per ADR 0049.
   - Run time grows with the ID count: parallel and batched reads are excluded.
   - A row without `id` is trusted: supported servers always send it, and the request
     names exactly one bug.
4. **Covered elsewhere** — error redaction: ADR 0227 and the diagnostics policy check;
   attachment lists: #1446; `--fields` on history: #1376.

### Threat model

The new input is CLI field names, compared in memory and never sent. The widened
boundary is server responses: identity is checked before attribution, and names and
errors keep the existing terminal escaping. The identity error carries only two
integers. The untrusted party is the server or users who write bug data. Resource use
from very long ID lists is out of scope; the local operator supplies the list.

## Testing

Unit and wiremock tests cover each table above, order and duplicates, request counts
with and without matching changes, all-skipped runs, both abort classes, and unchanged
single-ID output. Functional phase 08 covers multi-ID JSON and table output, aliases,
permissive skips, exit 7, credentialless reads and a bug without changes. Stock Bugzilla
faults on a missing bug, so the response-shape proxy supplies the empty `bugs` list for the
exit 2 test. Phase 08e covers API 102 with and
without `--permissive`.

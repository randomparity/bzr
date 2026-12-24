# Multi-bug attachment list (#1446)

Decision record: [ADR 0256](../../adr/0256-attachment-list-multi-id.md). Governing
precedent: ADR 0049 (sequential multi-ID reads).

## Interface

```text
bzr attachment list <BUG_ID>... [--permissive] [--fields <F>] [--exclude-fields <F>]
```

- `<BUG_ID>...`: one or more numeric IDs, read in argument order. Duplicates are read and
  printed again. As with `comment list`, the count is not capped.
- `--permissive`: with one ID, exits 7 before any connection.

### Output

- One ID: successful output is unchanged in table, JSON and NDJSON.
- Several IDs, table: a `Bug #N` header per readable bug and a blank line between bugs. A bug
  without attachments prints `No attachments.` under its header.
- Several IDs, JSON and NDJSON: one flat array or stream in ID order. Each record carries
  `bug_id`. When a projection would drop it, it is kept and one stderr line says so.
- Several IDs, all skipped: `[]` under `--json`, nothing under NDJSON, `No attachments.` in a
  table, as `comment list` does.

### Failures

The first four rows apply to one ID and to several.

| Condition | Default | `--permissive`, several IDs |
|---|---|---|
| API 100/101/102 | abort with that error | `bug N: <error>` on stderr, continue |
| No entry for the requested bug | abort, exit 2 | `bug N: <error>` on stderr, continue |
| Record whose `bug_id` is another bug | abort, exit 10 | abort, exit 10 |
| Authentication, transport, TLS, any other error | abort | abort |

After the loop, `S of N bugs could not be read` goes to stderr when S is above zero, and the
command exits 0. JSON output is written only after all reads finish, so an abort leaves
stdout empty. A table abort leaves the earlier bugs printed.

"No entry" means: XML-RPC without the requested key; a REST `bugs` map that holds other keys
only; or an empty REST `bugs` map without an `attachments` array. An empty map with an
`attachments` array, or no `bugs` map, still reads the flat list. Envelope errors keep their
existing diagnostics.

## Components

- `src/client/resources/attachment.rs`: `list_attachments` narrows the REST answer to the
  requested key, then checks each record's `bug_id`. `get_attachments` keeps its behavior for
  `attachment download`.
- `src/xmlrpc/resources/attachment.rs`: `find_attachments` returns `None` for a missing
  entry. `get_attachments` maps that to an empty list, as before.
- `src/commands/runtime/shared/multi_bug.rs`: `retain_bug_id` and `list_per_bug`, moved out
  of `src/commands/comment/list.rs`, whose behavior does not change and whose private copy is
  removed. `bug history` keeps its own loop: its records are derived per bug with extra
  requests, and its table wording differs.
- `src/cli/attachment.rs`, `src/commands/attachment/{mod,list}.rs`: arguments and handler.
- Documentation: CLI reference, README, help text, the `bzr-reference` skill. No schema change:
  `schemas/attachment.json` already lists `bug_id`.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr` against stock
   Bugzilla 5.0–5.3, Red Hat Bugzilla, or a 5.0-based server with the flat envelope, with or
   without credentials.
2. **Invariants at stake** — an attachment is never listed as another bug's; successful
   single-ID output; `attachment download` behavior; exit codes; no response text in new
   diagnostics.
3. **Accepted failure classes**
   - A record without `bug_id` is trusted: it came under the requested key, or in the flat
     answer to a request that names one bug.
   - An XML-RPC `bug_id` that is not a non-negative integer counts as absent, as the existing
     mapper treats it. It still came under the requested key.
   - Stdout alone does not show skipped bugs: stderr does, per ADR 0049.
   - Run time grows with the ID count: parallel and batched reads are excluded.
4. **Covered elsewhere** — download identity: excluded, operator; error redaction: ADR 0227 and
   the diagnostics policy check; projection on `attachment view`: #1376.

### Threat model

No boundary is added. The widened one is server responses: identity is checked before
attribution, and the new errors carry only integers. The untrusted party is the server or
users who write bug data; existing terminal escaping still covers their text. Very long ID
lists are out of scope, because the local operator supplies them.

## Testing

Unit and wiremock tests cover both tables above on REST and XML-RPC, order, duplicates,
projection, filled and unfilled `bug_id`, and unchanged download reads. Functional phase 16
covers live multi-ID reads in REST and XML-RPC mode, table grouping, projection, permissive
skips, exit 7, credentialless reads, and a bug without attachments. Stock Bugzilla never
sends a missing entry or a wrong `bug_id`, so the response-shape proxy supplies both. Phase
08e covers API 102 with and without `--permissive`.

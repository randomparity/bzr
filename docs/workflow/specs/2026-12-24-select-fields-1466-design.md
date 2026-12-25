# Field selection on attachment view, bug history and bug links (#1466)

Governing decisions: [ADR 0010](../../adr/0010-uniform-fields-projection.md)
(selection by JSON key, strict validation, no effect on tables),
[ADR 0255](../../adr/0255-bug-history-multi-id.md) (`bug_id` on history records) and
[ADR 0049](../../adr/0049-comment-list-client-side-multi-id-loop.md) (`bug_id` survives a multi-ID selection). They
settle every contract below, so there is no new ADR.

## Interface

```text
bzr attachment view <ID>    [--fields <F>] [--exclude-fields <F>]
bzr bug history <ID>...     [--fields <F>] [--exclude-fields <F>] [--field <NAME>]... [...]
bzr bug links <ID>          [--fields <F>] [--exclude-fields <F>] [...]
```

| Command | Field names |
|---|---|
| `attachment view` | as `attachment list` (`ATTACHMENT_FIELDS`) |
| `bug history` | `bug_id`, `when`, `who`, `field`, `old_value`, `new_value`, `comment_id` |
| `bug links` | `id`, `relation`, `direction`, `depth`, `summary`, `status` |

- The strict selection of ADR 0010 applies, not the alias-aware one of `bug list` and
  `bug view`: history and link records are not bugs.
- An unknown name or an empty selection exits 7 before any request. Table output prints the
  existing warning once and is otherwise unchanged.
- Without the flags, output is unchanged byte for byte.

### `bug_id` in `bug history`

`bug_id` is an accepted name for any number of IDs, so a script may pass the same flags with one
ID or many.

| Call | `--fields` leaves it out, or `--exclude-fields` names it | `--fields` names it |
|---|---|---|
| Several IDs | kept, with one note on stderr, as `attachment list` does | kept |
| One ID | nothing to drop | record has no such key, so it is not printed |

The single-ID row follows the documented rule for a key that a record does not carry. So
`--fields bug_id` with one ID prints `{}` per record, as `attachment list --fields data` does.

### `--fields` beside `--field`

`--field status` keeps the changes to `status`; `--fields when,new_value` chooses the JSON keys of
each record. They combine: filter first, then select. The long help of `bug history` says so. In JSON,
`--fields status` exits 7 and lists the valid names. The Rust member for `--field` is renamed to
`field`, because its clap ID would collide with the one of `--fields`.

### `bug links`

Selection trims the records only. `meta` in the JSON envelope, the truncation notice and the NDJSON
truncation event are built from the walk, not from the records.

### `attachment view`

The command prints metadata only, as a table, JSON or NDJSON; it has no path that prints the
bytes. The client clears `data` before output, so `--fields data` prints `{}`.

## Components

- `src/cli/`: the shared `ProjectionArgs` on the three verbs, and help text.
- `src/types/`: `HISTORY_FIELDS` and `BUG_LINK_FIELDS`, each with a test against the serialized keys.
- `src/commands/`: the three handlers resolve the selection, then connect. `bug history` and
  `bug links` therefore open their own connection, as `bug search` already does, instead of
  receiving one from the shared read path.
- `src/output/`: the writers take the projection and apply it to the serialized records.
- Documentation: CLI reference, README, help, the `bzr-reference` skill. No schema change.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr` against the supported
   Bugzilla servers, with or without credentials.
2. **Invariants at stake** — default output; attribution of multi-bug history; `meta.truncated`;
   no value printed that the default output leaves out.
3. **Accepted failure classes**
   - `{}` records when each selected key is absent from the record. ADR 0010 validates against a
     fixed list, and the reference documents it.
   - Unknown names are not rejected in table output: the flags have no effect there (ADR 0010).
   - `bug history` still fetches comments when `comment_id` is not selected. Output is right; the
     cost is the request it makes today.
   - `--exclude-fields` can reorder the remaining keys, as on the sibling verbs.
4. **Covered elsewhere** — nested selection and table columns: ADR 0010; `bug adjacency`:
   ADR 0024; `comment search-tags`: #1382.

### Threat model

No boundary is added or widened. The flag values come from the local caller and are compared with
fixed lists. Selection only removes keys from the value that the command would print, after
redaction, so it cannot add one.

## Testing

Unit and wiremock tests cover, for the three commands: JSON, NDJSON, the table warning, an unknown
field and an empty selection without any request, and exact default bytes. They also cover both
`bug_id` rows, `--field` with `--fields`, `--permissive` history, empty results, and `meta` with a
truncated walk. Functional phases 08, 09c and 16 repeat the main cases live, with a credentialless
run of each command.

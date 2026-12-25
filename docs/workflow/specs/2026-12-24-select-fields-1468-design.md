# Field selection on config, template and query reads (#1468)

Governing decisions: [ADR 0010](../../adr/0010-uniform-fields-projection.md) (selection by top-level
JSON key, strict validation, no effect on tables) and
[ADR 0266](../../adr/0266-field-selection-in-name-keyed-lists.md) (selection inside the entries of a
name-keyed list). The pattern is the one of [#1467](2026-12-24-select-fields-1467-design.md).

## Interface

```text
bzr config show           [--fields <F>] [--exclude-fields <F>]
bzr template list         [--fields <F>] [--exclude-fields <F>]
bzr template show <NAME>  [--fields <F>] [--exclude-fields <F>]
bzr query list            [--fields <F>] [--exclude-fields <F>]
bzr query show <NAME>     [--fields <F>] [--exclude-fields <F>]
```

| Command | Field names |
|---|---|
| `config show` | `config_file`, `default_server`, `servers` |
| `template list` | the 17 keys of a template entry |
| `template show` | `name` and the keys of `template list` |
| `query list` | the 27 keys of a query entry: `kind` and the 26 stored ones |
| `query show` | `name` and the keys of `query list` |

- An unknown name or an empty selection exits 7 before the config file is read. So with a bad
  selection, a missing entry or an unreadable config is not reported. A valid selection changes no
  check, warning or error of these commands.
- Table output prints the existing warning once and is otherwise unchanged.
- `servers` is kept or dropped whole. The help of `config show` says that names inside it cannot be
  selected.
- The help of both lists, the CLI guide and the skill recipe say that there the flags select keys
  inside each entry, that the names always stay, and that `name` is not selectable.
- A saved query has stored keys named `fields` and `exclude_fields`: what `query run` selects from
  bugs. The new flags select keys of the saved query itself. The help of both query commands says so.

### Default output and key order

Without the flags, output is unchanged. Keys inside an entry keep their declared order
(`preserve_order`). The two lists serialize a `HashMap`, so their entry order differs from run to
run. That stays: a consumer cannot rely on it, and ADR 0259 owns the sorted form.

## Components

- `src/cli/`: the shared `ProjectionArgs` on the five actions, and help text.
- Key lists, each beside its type, with a test against the serialized keys: `TEMPLATE_FIELDS` in
  `src/types/template.rs`, `QUERY_FIELDS` in `src/types/query.rs` (taken from the serialized form,
  which adds `kind`), `CONFIG_FIELDS` in `src/output/resources/config.rs`. The `show` handlers put
  `name` in front.
- `src/commands/`: the handlers resolve the selection, then load the config.
- `src/output/formatting.rs`: one new helper trims each entry of a map and keeps its names. The other
  writers use `write_formatted_projected`.
- Documentation: CLI reference, help, the `bzr-reference` skill. No published schema covers these
  five commands, so none changes.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr` on its own config file.
   The five commands use no network and need no credentials.
2. **Invariants at stake** — default output; redaction of credentials in `config show`; the names of
   saved entries.
3. **Accepted failure classes**
   - Empty objects when a record has none of the selected keys (ADR 0010, ADR 0266).
   - Unknown names are not rejected in table output: the flags have no effect there (ADR 0010).
   - `--exclude-fields` can reorder the remaining keys, as on the sibling verbs.
   - The entry order of the two lists varies, as today.
4. **Covered elsewhere** — nested selection and table columns: ADR 0010; `bug adjacency`: ADR 0024;
   `comment search-tags`: #1382; one NDJSON line per entry: ADR 0259.

### Threat model

No boundary is added or widened. The flag values come from the local caller and are compared with
fixed lists. `config show` builds its redacted view first, and selection only removes keys from that
view, so it cannot print a masked value.

## Testing

Unit tests cover, for the five commands: JSON, NDJSON, the table warning, an unknown field, an empty
selection and exact default bytes. They also cover empty lists, entries without the selected fields,
entries named `product` and `name`, the stored `fields` key of a query, and masked credentials under
a selection. The rejected selections run against a malformed config file, and expect exit 7. Functional
phases 01, 13 and 14 repeat the main cases with a config that has no credentials, and check masking
with one that has.

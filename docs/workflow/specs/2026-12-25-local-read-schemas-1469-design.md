# Schemas for config, field alias, template and query reads (#1469)

[ADR 0007](../../adr/0007-json-output-schema-version-envelope.md) governs: a payload schema describes the
content of `data`, and a new schema is an additive change, so `SCHEMA_VERSION` goes from 4.0.15 to
4.0.16. No new decision needs a record.

## Published schemas

| Command | Schema | Describes |
|---|---|---|
| `config show` | `config` | the whole object |
| `field aliases` | `field-alias` | one record of the array, as `field-name` does for `field list` |
| `template list` | `template-list` | the object keyed by template name |
| `template show` | `template` | the record, `name` included |
| `query list` | `query-list` | the object keyed by query name |
| `query show` | `query` | the record, `name` included |

The two list schemas describe the whole object, because its names are part of the shape. Under
ADR 0259 the lists will print lines shaped like `show`. `template` and `query` already describe
such a line.

### Rules

- Records are closed. The two maps, and `servers` in `config`, accept any name and constrain the value.
- A key is required when the default output always has it. Keys that are left out when unset are
  optional and not nullable. `default_server` and a server's `email` are always present and can be null.
- A list in a template or query is left out when empty, so its schema has `minItems: 1`.
- Values that come from the config file without validation stay plain strings: `deadline`,
  `creation_time`, `last_change_time`, `order`, `url`, `flags`. A hand-edited file can hold anything
  there.
- Enums are closed where bzr computes the value: query `kind`, `api_key_source`, `auth_method`,
  `auth_method_source`. An unknown stored `auth_method_source` prints as `unstamped`.
- `api_key_source` leaves out `invalid`. The writer has that value for a profile with conflicting
  credential sources, but `config show` refuses such a file with exit 3.
- `tls_insecure` is `true` when present.

### Redaction

`api_key` is the display value. The schema ties it to `api_key_source`: `inline` and `token` allow
only `***`, and `none` allows only `none`. For `env`, `command` and `keyring` it holds the reference:
the variable name, the command's argument list as JSON text, or `service/account`.
When the profile names no keyring account, the text ends in the literal `<server-name>`, which stands
for the server's key in `servers`. The description says so, and repeats the guide's advice to keep
secrets out of the command.

### Selection

The schemas describe unselected output. The CLI guide already says that a selection can omit
required keys.

## Failure model

1. **Actors and deployments** — an agent, script or operator that validates local `bzr` output, and
   the maintainers who change these types.
2. **Invariants at stake** — the published contract accepts what the six commands print; it does not
   accept a stored key in `config`; command output is unchanged.
3. **Accepted failure classes**
   - A variable name and a command argument print as configured, as the guide says. A schema cannot
     judge their content.
   - The keys of an entry appear in both `template` and `template-list` (and in both query schemas),
     so that each document stands alone. A test keeps each pair equal.
   - The test validator implements only the keywords that the published schemas use. It rejects others.
4. **Covered elsewhere** — output shape changes: #1382 and ADR 0259; command-to-schema mapping: #1384; `bug links`,
   `server info` and progress events: #1470.

### Threat model

No boundary is added or widened: static documents, no new input. The controls on `config` are the
`***` constraint above and a test that a stored key in `api_key` is rejected.

## Testing

- Drift tests validate the bytes of the real writers, for entries parsed from TOML: minimal, fully
  populated, empty lists, entries named like a field, each credential source, each
  `auth_method_source`, and each TLS setting.
- Each schema rejects a missing required key, an unknown key and a wrong type. The two maps have no
  required key of their own; `query-list` requires `kind` in each entry.
- The declared properties equal `CONFIG_FIELDS`, `FIELD_ALIAS_FIELDS`, `TEMPLATE_FIELDS` and
  `QUERY_FIELDS`. The keys of a server equal the union of keys that the fixture's servers print, so
  a new optional key needs a fixture entry.
- The test validator learns `additionalProperties` with a schema value, with its own test.
- Functional phase 18 checks live output against the document that `bzr schema` prints, for the six
  commands with a populated config, and for the two lists, `config show` and `field aliases` without a
  config file. It needs no credentials. A small jq check in that
  phase does it; the harness has no JSON Schema validator.

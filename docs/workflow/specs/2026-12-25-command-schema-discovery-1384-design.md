# Command-to-schema discovery (#1384)

[ADR 0258](../../adr/0258-command-schema-registry.md) records the registry decision.
[ADR 0007](../../adr/0007-json-output-schema-version-envelope.md) governs the new schema: an additive
change, so `SCHEMA_VERSION` goes from 4.0.17 to 4.0.18.

## Interface

```
bzr schema [NAME | --commands | --for <COMMAND>]
```

`NAME`, `--commands` and `--for` exclude each other; clap rejects a combination with exit 2. All modes
are local: no config, network or credentials. `bzr schema` and `bzr schema <name>` do not change.

One record describes one command:

```json
{"command": "bug update", "input": ["bug-update-input"],
 "output": ["action-result", "batch-result", "compound-update-result"],
 "dry_run": ["dry-run-result", "batch-bug-dry-run-result"],
 "progress": ["progress-event"], "note": null}
```

- `command` is the path after `bzr`, for example `bug external-bug add`. Only commands that run have a
  record; a group such as `bug` does not.
- All six keys are always present. The new closed schema `command-schemas` describes a record.
- For a command that prints an array, the schema describes one element. `query-list` and
  `template-list` describe the whole object. The `command-schemas` description, `--help` and the
  guide state this rule; the existing resource schemas do not.
- `note` is text for an output without a schema. Exactly two commands have it: `completion` prints a script,
  and `schema` prints a list of names or a schema document.

`--commands` prints an array of records sorted by `command`; NDJSON prints one record per line. `--for` prints one record. Table output is a block for each command: its
name, then an indented line for each role that has schemas and one for the note.

An unknown command exits 7 as an input error that points to `--commands`. For a group, the message
lists the commands in the group. Names match exactly, with single spaces.

## Ownership

`src/commands/schema.rs` keeps the schema documents. A new module `src/commands/schema/mapping.rs`
owns the table and the lookup, and prints through the existing `write_result`. No caller moves.

## Failure model

1. **Actors and deployments** — an agent, script or operator that reads the mapping from the
   installed binary, and the maintainers who add commands.
2. **Invariants at stake** — a published name exists and describes what the command emits; the two
   modes agree; the two existing modes keep their format, and the list gains one name.
3. **Accepted failure classes**
   - The record does not say which flags select a schema (operator exclusion).
   - Shapes that any command can print are documented, not repeated (ADR 0258).
   - `attachment download --out -` writes the file itself. That is not a JSON result and has no note.
   - A new shape on an existing command is not detected unless a test runs it.
   - A build without the `keyring` feature does not run the three keyring commands in the test.
4. **Covered elsewhere** — missing payload schemas: #1383. The plain list of schema names still has
   none; it is shown in `note` and reported as a follow-up candidate.

## Testing

- Structure: the table's commands equal the leaf commands of the live clap tree, sorted and unique.
  Each referenced name is in `SCHEMAS`. Each schema in `SCHEMAS` is referenced, or is `envelope` or
  `error`. A record without an output schema has a note, and only `completion` and `schema` have one.
- Roles: `input` is non-empty exactly for commands with a `--from-json` option, and `dry_run` exactly
  for the commands in `DRY_RUN_COMMANDS`, where a listed group covers its commands.
- Output truth: a table of command lines runs through `dispatch` against a mock server. Each output
  validates against its named schema, and the set of (command, role, schema) that ran equals the
  registry's `output`, `dry_run` and `progress` lists. The only exceptions are the keyring commands
  named above. An array must not be empty. `bug` is an open schema, so an output with that name must
  only have keys that the schema declares.
- Input truth: each command with `--from-json` previews a payload that its registered schema accepts.
  For the object-only schemas the payload has every declared key, and the parsers reject unknown
  keys, so another command's schema fails. Each name is also `<command>-input`.
- Interface: table, JSON and NDJSON output, `--for` against `--commands` for each command, unknown
  command and group, and conflicting options.
- Functional phase 18 runs both modes on the real binary without a config file, compares them, checks
  the names against `bzr schema`, and checks the unknown-command and conflict exits.

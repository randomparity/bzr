# ADR 0258: A checked registry maps commands to schemas

## Status

Accepted (2026-12-25), under the approved #1384 scope.

## Context

`bzr schema` lists schema names without saying which command uses them (#1384). The mapping becomes
part of the published JSON contract, so its shape and its meaning need one rule.

## Decision

1. One hand-written table, `COMMAND_SCHEMAS`, has an entry for each command that runs. It is the
   only source for `bzr schema --commands` and `bzr schema --for "<command>"`, and both print the
   same record: `command`, `input`, `output`, `dry_run`, `progress` and `note`.
2. The four lists hold every schema that the command can use in that role. The record does not say
   which flags select a schema.
3. The record states what has no schema. An empty list means that the role has none, apart from the
   shapes in rule 4; `note` explains a command whose usual output no schema describes, and is null
   otherwise.
4. Shapes that any command can print are not in the records: the `envelope` around `--json` output,
   the `error` object, and the `error` event of `--progress ndjson`. `progress` names the schema only
   for commands that print other events.
5. Tests tie the table to the command tree, to the list of schemas, to accepted input and to real
   output.

## Consequences

- A new command, a new `--from-json` option or a new preview does not pass the tests until the table
  has it. A new output shape on an existing command is only found when a test runs it.
- A consumer that needs the exact schema of one invocation still has to look at the payload. Only
  some schema descriptions say when a shape is printed.
- The record does not say whether a command prints one object or an array of them. The
  `command-schemas` description, `--help` and the guide give the rule.
- Adding a role or a condition later is an additive change to the record.

## Considered & rejected

- **Generate the table from types.** verified: `write_result` in `src/output/result_types.rs` takes
  any `impl Serialize`, and `bug view` passes it a `serde_json::Value`, so the source has no type
  that names the schema (04a84eb2).
- **Attach the schemas to the clap definitions.** judgment: it puts output contracts in the parser
  layer, and one table is easier to review.
- **Record which flags select each schema.** judgment: partial failures and array inputs also select
  a shape, so flags alone would mislead. The operator excluded it.
- **List `error` and `envelope` for each command.** judgment: the same names on each record hide the
  ones that differ.

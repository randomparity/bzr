# Config parse errors without file content

Issue: [#1486](https://github.com/randomparity/bzr/issues/1486).
Decision: [ADR 0271](../../adr/0271-config-parse-errors-omit-file-content.md).

## Problem

`Config::read_unvalidated_at` formats the whole `toml::de::Error` into its message. That error
quotes the source line, so an API key on the line is printed, in text and JSON output.

## Design

`read_unvalidated_at` stays the only place that parses the config file. It builds the message from:

- the path, as today;
- the 1-based line and column of the start of `span()`. Columns count characters. Lines end at
  `\n`, so CRLF files count the same. An error at the end of the file points just past the last
  character. Without a span, the position is left out;
- a fixed description, selected by how the parser's `message()` starts:

| Message starts with | Description |
| --- | --- |
| `invalid type`, `invalid value:`, `wanted string or table` | a value has the wrong type or is out of range |
| `unknown variant` | a value is not one of the accepted choices |
| `missing field` | a required setting is missing; each server needs a `url` |
| `duplicate key` | a key or table is defined more than once |
| `invalid pinned auth_method` | bzr's own text: use `header` or `query_param` |
| anything else | not valid in a bzr config; check for a missing quote, bracket or `=`, text without quotes, a backslash in double quotes, or a key used twice |

Example: `parse config file 'config.toml': line 3, column 24: not valid in a bzr
config; check for a missing quote, ...`.

`BzrError::TomlParse` has no production constructor. It goes, with its tests and its entry in the
variant list in `AGENTS.md`, whose variant count is already wrong and is dropped. Exit
code 3 and type `config` come from `BzrError::Config`, as today.

## Failure model

- **Actors and deployments:** a local user or a CI job runs bzr with a hand-edited config file.
- **Invariants:** no text from the file reaches the parse error, so it cannot reach stdout, stderr
  or a log line. The load path logs only paths and modes.
- **Accepted:** the column can show how long a value is; the position is needed for the fix. The
  config path is printed; the user chose it. No position for the parser's nesting-limit error that
  has no span. In a file with a byte order mark, columns on line 1 are one higher.
- **Covered elsewhere:** validation errors after a successful parse are a separate path and print
  no credential value (checked in `src/config/model.rs`). Other credential output — #1019.

Threat model: the boundary is the user's own file going to terminals, CI logs and pasted reports,
whose readers are not trusted. No boundary is added. The control is the fixed text above. Someone
who can already read the config file is out of scope.

## Success

1. An unclosed quote, a wrong type, a repeated key, an unknown choice, an unquoted value and a
   key pasted on a line of its own each give an error without the made-up key.
2. Each names the path, the correct line and column and the matching description, and exits 3
   with type `config`.
3. The real binary shows the same in table and JSON output with `-vvv`, without credentials.

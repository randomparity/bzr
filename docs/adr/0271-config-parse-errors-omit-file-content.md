# ADR 0271: Config parse errors carry no parser text

## Status

Accepted (2026-12-25), under the approved #1486 scope.

## Context

The config file can hold API keys. The `toml` parser's error quotes the source line, and its
short message can quote a value or an unknown choice. bzr copied the whole error into its own,
so a typing mistake next to a key printed the key.

## Decision

- An error about a config file that cannot be parsed contains the path, the line and column, and
  a description written in bzr. Text from the parser and from the file, key names included, never
  goes into it.
- The parser's message only selects one of the fixed descriptions. Unrecognized messages get a
  general description.
- `BzrError::TomlParse` is removed. Its `From` conversion let `?` turn a parser error into output.

## Consequences

- The message is less specific than the parser's: it does not say which type or choice it
  expected. The position tells the user where to look.
- A `toml` upgrade that rewords its messages can make a description more general, never unsafe.
- Library code that names `TomlParse` stops compiling. The approved scope accepts this: bzr is an
  application, not a library meant to be depended upon (ADR 0001, Context).

## Considered & rejected

- **Print the short message only.** verified: with toml 1.2.1, `x = "FAKE"` under `[servers]`
  gives ``invalid type: string "FAKE", expected struct ProfileInput``.
- **Remove quoted parts from the parser's text.** judgment: each new wording could leak again.
- **Print the parser's syntax messages, which looked free of values.** judgment: that needs a
  new proof for every `toml` release.

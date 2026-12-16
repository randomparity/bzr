# Reject an undecodable editor setting (#1271)

## Scope and success

In the terminal editor flows for `comment add` and `bug create`, the shared
`editor::launch` currently discards both environment lookup errors. Match the result
once there, before parsing or creating the draft. Keep both callers unchanged.

- Unset selects `vi`. A Unicode value goes through the existing native parser.
- On `NotUnicode`, return `BzrError::input` with a constant diagnostic naming
  `EDITOR` and requiring valid UTF-8. Exit 7 without printing the value or running an editor.

[ADR 0171](../../adr/0171-editor-utf8.md) changes only the non-Unicode fallback in ADR 0150.

## Global constraints

Rust 1.89.0, Unix and Windows. Use existing dependencies and the shared error renderer.

## Failure model

- Actors and deployments — local terminal users on Unix and Windows.
- Invariants and assets — the selected editor, input exit code and private environment value.
- Accepted failure classes — none.
- Covered elsewhere — ADR 0150 governs quoting, launch failures and editor exit status.

## Threat model

- Boundaries — existing local environment to editor command and diagnostic output.
  No added or widened boundary.
- Actors — users control their environment and trust their chosen program and search path.
  Server input does not select the editor.
- Controls — reject undecodable input before launch and omit its contents from errors.
- Out of scope — behavior of a successfully launched program remains under the user's control.

## Validation

Use a Unix unit test with a deliberately unusable draft prefix to distinguish validation
from draft I/O. Run the CLI with terminal input and a stand-in `vi` to observe selection
and diagnostics. Existing launch tests cover valid commands and argument handling.

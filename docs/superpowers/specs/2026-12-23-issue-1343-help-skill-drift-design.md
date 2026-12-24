# Help and skill-reference drift (issue #1343)

## Problem

`See ...` manpage lists in `src/cli/mod.rs`, the `--tls-pin-clear` prose,
`bzr-reference/reference/commands.md` and `collect.py`'s schema version trail the
live CLI. `drift-check.sh` compares only `commands.yml` with `bzr --help`, so
`commands.md` can fall behind unnoticed.

## Scope

- Each `See` list names one page per direct subcommand of its group; the top
  level names one per command group. Groups declared
  there with subcommands but no list gain one.
- `--tls-pin-clear` prose names every flag in its `conflicts_with_all`.
- `commands.md` writes each `commands.yml` command as a literal
  `bzr [global flags] <group> <verb>`, and documents `--field`/`--field-json`
  on `bug create` and `bug update`.
- `collect.py`, the test constant in `test_collect.py` and the fixture runner
  move to 4.0.12.
- `drift-check.sh` gains a second input, the reference (default: `commands.md`
  beside the manifest), and fails naming each manifest command it lacks. No
  ownership change: the existing drift script is extended.

Excluded: adding `collect.py` to the schema-version lockstep check (operator).

### Failure model

- Actors and deployments: bzr users and agents reading help, man pages and the
  installed skill; CI and developers running `make skills-test`.
- Invariants and assets at stake: documented invocations parse; with a binary
  available, the check never passes while a manifest command is absent.
- Accepted failure classes:
  - A literal mention in any context satisfies the check; it proves presence,
    not the quality of the text.
  - `See` lists stay hand-written and can drift again; verified once here.
  - Nested subcommands (`bug external-bug add`) are outside `commands.yml` depth.
- Covered elsewhere: flag spelling in skills by `skills-flag-check.sh`.

## Success

1. For the command groups of the built binary, each `See` list and its
   generated man pages agree.
2. The `--tls-pin-clear` prose matches its conflict list.
3. `drift-check.sh` passes on the shipped manifest and reference, and exits 1
   when one listed command is removed from the reference.
4. `collect.py`'s version equals `SCHEMA_VERSION` in `src/output/mod.rs`.

## Validation

- Reference coverage check. Mode: focused-test; `drift-check-test.sh` cases for a
  missing verb, a missing verbless command, a longer word sharing a prefix, a
  global flag before the group, and an unreadable reference; red before the
  script change, green with `sh agent-skills/tests/drift-check-test.sh`.
- `commands.md` coverage. Mode: focused-test; `sh agent-skills/tests/drift-check.sh`
  with `BZR_BIN` set; red on the current file, green after.
- Schema version constant. Mode: task-test-not-applicable; a literal whose only
  reader compares the major component, so 4.0.0 and 4.0.12 behave alike and
  lockstep enforcement is excluded.
- Flag text. Mode: task-test-not-applicable; prose, checked once against
  `bug create`/`bug update` help.
- `See` lists and TLS prose. Mode: task-test-not-applicable; doc comments with no
  executable consumer beyond rendering, compared once against generated man pages.

`make functional-test` runs before the PR: help and skills ship in the binary.

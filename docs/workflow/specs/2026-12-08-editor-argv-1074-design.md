# Editor argv grammar (#1074) — design

Decision record: [ADR 0150](../../adr/0150-editor-argv-grammar.md).

## Problem

`editor::launch` (`src/commands/runtime/interaction/editor.rs`) passes the whole `EDITOR`
value to `Command::new` as one program name. Values with arguments (`code --wait`,
`emacs -nw`) and quoted program paths fail to launch (I/O exit 6); only a bare program name
or an unquoted path, spaces included, works.

## Contract

- **Split.** `launch` splits the value with the native grammar from ADR 0150 (POSIX quoting
  without expansion on Unix, C runtime rules on Windows) before it creates the draft.
- **Launch.** The first word is the program, given to `Command::new` unchanged (Rust's own
  `PATH` and extension lookup); the remaining words follow as separate arguments, then the
  draft path as the final argument. No shell runs and no word is expanded.
- **Rejection.** An unterminated quote, a trailing unescaped backslash (Unix only), an empty
  value, a whitespace-only value, or an empty program word (`''` or `""` first) fails with
  `BzrError::InputValidation` (exit 7). The message names the configured value and says to
  quote a program path containing spaces or to unset `EDITOR`. No draft is created.
- **Spawn hint.** When the value begins with a bare (unquoted) program word followed by
  whitespace, as an unquoted spaced path does, the spawn-failure message becomes
  "failed to launch editor '<value>' for '<draft>' as program '<program>'; quote a program path
  that contains spaces: <os error>" (still exit 6), so an unquoted spaced path fails fast with
  the offending value and the remedy (operator decision, #1074).
- **Unchanged.** Unset or non-Unicode `EDITOR` selects `vi`. A spawn failure is otherwise
  `BzrError::Io` "failed to launch editor '<value>' for '<draft>'" (exit 6); an unsuccessful
  exit is "<value> exited with error while editing '<draft>'" (exit 7). Draft privacy and
  removal (#1063) and quiet-mode stdout handling (#1068) are unchanged.

## Compatibility

Old behavior from bzr 0.11.0 (`main` at `ef322ac9` launches identically); new behavior from
the contract above.

| `EDITOR` value | Old | New |
| --- | --- | --- |
| Unquoted path with a space or tab, e.g. `/opt/My Editor/edit` or `C:\Program Files\Ed\ed.exe` | launches it | runs the first word (`/opt/My`) with the rest as arguments: usually I/O exit 6, or a different program if that prefix exists |
| Unix path with a literal `'`, `"` or `\`, unquoted | launches it | quote removal: a different path, or exit 7 for an unmatched quote |
| `code --wait`, `'/opt/My Editor/edit' -n` | exit 6 | launches with the arguments (Windows: a bare name resolves only to `.exe`; write `code.cmd --wait`) |
| Leading or trailing whitespace (` vi`) | exit 6 | launches `vi` |
| empty or whitespace-only | exit 6 | exit 7 |
| Windows unquoted `C:\tools\edit.exe`, unset, bare `vi` | launches | unchanged |

## Components

- `interaction/editor.rs` — gains `Grammar::{Posix, Windows}` (`Grammar::NATIVE` chosen by
  `cfg!(windows)`), `EditorCommand { configured, program, args }` and
  `parse_editor(value: &str, grammar: Grammar) -> Result<EditorCommand>`. `launch` parses
  before `create_tempfile`; `edit_file` takes the parsed command. Keeping the grammar in this
  file keeps its tests under `editor::tests::`, which the CI "Test native editor fixtures" job
  already runs on `windows-latest`; that job's required-test list gains the new launch tests.
- Tests that set `EDITOR` to a fixture under a spaced temp directory quote it with the new
  `test_helpers::editor_value(program: &str) -> String`.
- `docs/bzr-cli.md` — an `EDITOR` row in "Environment Variables" states the grammar and the
  Windows `.exe`-only bare-name lookup; the `bug create` exit-7 list (and its source in
  `src/cli/bug/create.rs`) names a malformed `$EDITOR`; `src/cli/comment.rs` points at the row.
- `tests/functional/phases/15-comments.sh` — a quoted program path containing a space, with a
  quoted argument, receives the expected argv and posts the comment; an unterminated quote
  exits 7 without running the editor.

## Failure model

1. **Actors and deployments** — a local operator at a terminal running `comment add` or
   `bug create` with stdin a TTY, on macOS, Linux or Windows; `EDITOR` comes from that
   operator's own environment.
2. **Invariants and assets at stake** — the draft is private and removed (#1063); exit codes
   6 and 7 keep their published meaning; no shell or expansion runs on the value; the draft
   path reaches the editor as one final argument.
3. **Accepted failure classes**
   - Unquoted spaced program paths stop working (Compatibility); remedy is quoting.
   - A Windows child that decodes its command line differently from the C runtime may see
     other words; bzr guarantees the words given to `Command` (ADR 0150).
   - A `.cmd`/`.bat` editor whose arguments Rust cannot escape fails as exit 6.
   - Non-Unicode `EDITOR` still falls back to `vi` silently, as on `main`.
4. **Covered elsewhere** — draft lifecycle: #1063; inherited child output and quiet mode:
   #1068; `VISUAL` is not read, as on `main`.

## Validation

- Parser vectors for both grammars on every host: spaces, tabs, quotes, empty words,
  backslash parity, `""` in quoted Windows words, literal `$`/`%`/`~`, each rejection.
- `launch` passes configured arguments and the draft path last, rejects malformed values
  without creating a draft, and keeps exit 6 / exit 7 classification.
- Windows: the same unit tests run natively in the CI `windows-latest` editor job.
- Functional phase 15 on real containers (Unix arm only).

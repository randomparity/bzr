# 0150: Editor values use a per-platform argv grammar without a shell

## Status

Accepted (operator accepted the compatibility change on #1074, 2026-12-08)

> **Superseded by [0171](0171-editor-utf8.md)** (2026-12-15) for non-Unicode `EDITOR` only.

## Context

`bzr comment add` and `bzr bug create` open `$EDITOR` (or `vi` when it is unset). bzr passes
the whole value to `std::process::Command::new` as one program name, so `code --wait`,
`emacs -nw` or a quoted program path fail to launch with I/O exit 6, while an unquoted path
containing spaces launches (bzr 0.11.0 on macOS arm64 and Windows 11 arm64, #1074 baseline).
#1074 asks for a defined argv grammar that covers quoted paths and spaces, keeps subprocess
failure handling, and adds no implicit shell interpretation. The operator chose platform
quoting with literal arguments.

## Decision

bzr splits the `EDITOR` value into words itself, then runs the first word as the program with
the remaining words and the draft path as separate native arguments through `Command`. No
shell runs and nothing is expanded: `$VAR`, `%VAR%`, `~`, globs and `| ; & < >` stay literal.

- **Unix** uses POSIX shell quoting without expansion: unquoted space, tab and newline
  separate words; a backslash outside quotes keeps the next character, and backslash-newline
  is removed; single quotes keep every character up to the closing quote; inside double
  quotes a backslash escapes only `$`, `` ` ``, `"`, `\` and newline.
- **Windows** uses the Microsoft C runtime rules: the program word ends at the first unquoted
  space or tab, its quotes are removed and its backslashes are literal; later words follow the
  backslash-parity rules (2n backslashes before `"` give n and toggle quoting, 2n+1 give n and
  a literal `"`) and `""` inside a quoted word is a literal `"`.
- An unterminated quote, a trailing unescaped backslash (Unix), or a value whose program word
  is empty is rejected as an input error (exit 7) before the draft is created. The C runtime
  accepts an unterminated quote; rejecting it is a deliberate deviation.
- An unset or non-Unicode `EDITOR` still selects `vi`. A spawn failure stays I/O exit 6 and an
  unsuccessful editor exit stays input exit 7. When the value starts with a bare program word
  followed by whitespace, the spawn-failure message also names the program word and says to
  quote a program path that contains spaces, so a formerly working unquoted spaced path fails
  with its remedy.

## Consequences

- An unquoted program path containing spaces, which used to launch, now names its first word
  as the program; the value must quote it, for example `'/opt/My Editor/edit'` on Unix or
  `"C:\Program Files\Ed\ed.exe"` on Windows.
- On Unix an unquoted `'`, `"` or `\` in a program path is now quoting syntax.
- On Windows Rust still runs `.cmd`/`.bat` editors through `cmd.exe` and refuses arguments it
  cannot escape for it (`InvalidInput`, I/O exit 6); native programs decode their own command
  line, so bzr guarantees the words it passes to `Command`, not every child's decoding.
- On Windows Rust looks up a bare program name only as `<name>.exe`, so a `.cmd` shim such as
  VS Code's `code` must be named with its extension (`code.cmd --wait`).
- Both grammars are unit-tested on every host, and CI runs the editor launch tests natively on
  `windows-latest`; the functional suite exercises only the Unix arm.

## Considered & rejected

- **Keep one program name (do nothing).** verified: bzr 0.11.0 on macOS arm64 with
  `EDITOR='<dir>/editor --wait'` exits 6, "failed to launch editor" (#1074 baseline); flags
  cannot be configured at all.
- **Run the value through `sh -c` / `cmd /c`.** judgment: fit — the operator excluded shell
  interpretation, and expansion would make `$` and `%` in paths meaningful.
- **One portable grammar on every platform.** verified: the POSIX escape-character rule
  (XCU 2.2.1) turns the common unquoted Windows value `C:\tools\edit.exe` into
  `C:toolsedit.exe`.
- **Pass the Windows argument tail with `raw_arg`.** judgment: fit — it bypasses Rust's
  batch-file escaping, so `.cmd`/`.bat` editors would get `cmd.exe` interpretation.
- **Add the `shell-words` crate.** judgment: cost — a new dependency for about 60 lines, and
  it covers only the Unix arm.
- **Keep the whole value when it names an existing file.** judgment: fit — a filesystem
  probe makes the same value mean different things on different hosts.

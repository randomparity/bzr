# Mount-boundary handling for skill directory cleanup (#1128) — implementation plan

Goal: no skill installer or uninstaller deletes content that another mount owns below a managed
skill directory; each refuses before detach and retains-and-reports after detach (ADR 0149).

Architecture: one canonical POSIX function (`src/skills/mount_boundary.sh`) is embedded by the
existing generator into `install.sh` and `install.ps1`. PowerShell on Windows walks reparse
points; Rust implements the rule natively in `src/skills/mount_boundary.rs` behind a new
`FileOperations::mount_boundary` hook. The replacement transition table does not change.

Tech stack: POSIX sh (shellcheck, `shfmt -i 2`), PowerShell 5.1 and 7, Rust 1.89 MSRV,
Python 3 generator.

Spec: `docs/workflow/specs/2026-12-08-skill-cleanup-mount-boundary-1128-design.md`.
ADR: `docs/adr/0149-skill-cleanup-mount-boundary.md`.

Expected implementation size: 380–520 changed lines (M) — ~40 checker, ~30 generator/drift,
~60 install.sh, ~70 install.ps1, ~90 Rust, ~200 tests across four suites, ~20 docs; the
frozen M denominator was set before the test fixtures were counted.

Measured after the build: 857 changed lines outside the design records (839 added, 18
removed). Production is ~404, of which ~60 are the generated checker embeds duplicated
into both scripts; tests are ~442, over twice the estimate, because criterion 5's fault
injection is repeated for five call sites across three implementations (sh, PowerShell,
Rust) plus the checker's own fixtures. No unrequested work was found to remove.

## Global Constraints

- Rust 1.89.0 MSRV; clippy pedantic with `-D warnings`; tests in sibling `*_tests.rs` files.
- `install.sh` stays POSIX sh with no new external commands beyond `find`, `stat`, `awk`, `sed`,
  `uname`; it must run from a raw download (no generator, no binary).
- `install.ps1` must parse and run on Windows PowerShell 5.1 and `pwsh` 7.
- Generated regions change only through `python3 tools/generate-skill-replacement.py`.
- `make test*` runs with `< /dev/null`. No real mounts in tests.
- Messages (exact prefixes): `cannot establish mount-free ownership: <reason>`;
  `replacement committed; retained previous skill at '<aside>': <reason>; unmount or move it,
  then remove the directory`; `uninstall: REFUSE <target>: ...`; `uninstall: ERROR retained
  <aside>: ...`. `<reason>` is `'<path>' is on another mount` or `cannot inspect mounts: <error>`.

## Task 1 — Canonical POSIX checker and embedding

Files: create `src/skills/mount_boundary.sh`, `agent-skills/tests/mount-boundary-test.sh`;
modify `tools/generate-skill-replacement.py`, `agent-skills/tests/replacement-drift-test.sh`,
`agent-skills/tests/run.sh`; regenerate `agent-skills/install.sh`, `agent-skills/install.ps1`.

Interfaces: produces sh `mount_boundary ROOT TABLE` (exit 0 + no output = free; exit 0 +
lines = boundaries; nonzero = indeterminate) and PowerShell `Get-MountBoundaryProgram`.

Verification:
- Mode: focused-test — checker contract. `sh agent-skills/tests/mount-boundary-test.sh`:
  red before the file exists (source fails); green prints `ok` lines for: free tree; table entry
  `/root\040dir/sub`; sibling prefix `/root-other` not matched; root itself matched; unreadable
  table → nonzero; `stat` shim on PATH giving another device for `nested` → prints it.
- Mode: focused-test — embedding drift. `sh agent-skills/tests/replacement-drift-test.sh` gains
  a canonical-checker change that must invalidate both scripts.

Steps:
1. Write the test (sources `src/skills/mount_boundary.sh`, defines `uname() { echo Linux; }`
   for table cases and `echo Darwin` for device cases). Fixture tables use the physical path
   `$(cd -P "$tmp" && pwd -P)` (macOS `mktemp -d` is under the `/var` symlink), and the
   must-detect cases are positive controls. Run; expect failure.
2. Write the checker:

```sh
# Print entries at or below $1 that another mount owns (ADR 0149). $2 is the Linux mount table.
# Exit 0 without output when the tree is mount-free; nonzero when the check cannot complete.
mount_boundary() {
  case $1 in -*) set -- "./$1" "$2" ;; esac
  mount_boundary_system=$(uname -s) || return 1
  if [ "$mount_boundary_system" = Linux ]; then
    mount_boundary_root=$(cd -P -- "$1" && pwd -P) || return 1
    case $mount_boundary_root in *'
'*)
      echo "mount_boundary: cannot match a path containing a newline: $1" >&2
      return 1
      ;;
    esac
    MOUNT_BOUNDARY_ROOT=$(printf '%s\n' "$mount_boundary_root" |
      sed 's/\\/\\134/g; s/ /\\040/g; s/	/\\011/g') awk '
      $5 == ENVIRON["MOUNT_BOUNDARY_ROOT"] ||
        index($5, ENVIRON["MOUNT_BOUNDARY_ROOT"] "/") == 1 { print $5 }' "$2" || return 1
  fi
  if stat -c %d / >/dev/null 2>&1; then mount_boundary_format=-c; else mount_boundary_format=-f; fi
  mount_boundary_device=$(stat "$mount_boundary_format" %d "$1") || return 1
  find "$1" -type d ! -exec sh -c 'test "$(stat "$1" %d "$2")" = "$0"' \
    "$mount_boundary_device" "$mount_boundary_format" {} \; -print -prune
}
```

3. Generator: `mount_boundary()` reads the file like `macos_preflight()`; `render_shell` appends
   it after `macos_staging_acl`; `render_powershell` adds `function Get-MountBoundaryProgram {
   @' ... '@ }`. Run `python3 tools/generate-skill-replacement.py`; `--check` exits 0.
4. Drift test: copy `src/skills/mount_boundary.sh` into the scratch tree, append a comment,
   expect `--check` to name both scripts. Add the new test to `run.sh`. Commit.

## Task 2 — `install.sh` replacement and uninstall

Files: modify `agent-skills/install.sh` (hand-written region), `agent-skills/tests/replacement-fault-test.sh`.

Interfaces: consumes `mount_boundary`; adds global `MOUNT_TABLE=/proc/self/mountinfo` and
`mount_free PATH` (returns 0, or sets `reason` and returns 1).

Verification:
- Mode: focused-test — refusal before detach, retained aside after commit, uninstall refusal,
  uninstall retention, uninstall removal failure. New faults in `replacement-fault-test.sh`
  override `mount_boundary` per `$state`/path; red until wired. Green: `sh
  agent-skills/tests/replacement-fault-test.sh`. Assertions: `mount_inspect` exit 1, target bytes
  old, no workspace; `mount_discard` exit 0, stderr has `replacement committed` and the aside
  path, aside retained with old bytes, target new; uninstall `mount_target` exit 1 and target
  intact; `mount_aside` exit 1, stderr `retained`, aside intact; `rm_failure` exit 1.

Steps:
1. Add the fault cases; run; expect failures.
2. Add `mount_free`:

```sh
# Return 0 when $1 is mount-free; otherwise set reason and return 1 (ADR 0149).
mount_free() {
  if ! boundary=$(mount_boundary "$1" "$MOUNT_TABLE"); then
    reason="cannot inspect mounts below $1"
    return 1
  fi
  [ -z "$boundary" ] && return 0
  reason="'${boundary%%
*}' is on another mount"
  return 1
}
```

3. `inspect_candidate`: after its `case`, when `state=inspect`, `outcome=ok` and the kind is
   `directory`, call `mount_free "$1"`; on failure set `outcome=failed` and
   `replacement_error "REFUSE $1: cannot establish mount-free ownership: $reason"`.
4. `discard_aside` operation calls new `discard_detached`: `mount_free "$aside"` then
   `remove_entry "$aside"`, else `outcome=failed` with the retained message.
5. `uninstall_skill`: `mount_free "$target"` before `mv` (REFUSE, return 1); `mount_free
   "$aside"` after `mv` (ERROR retained, return 1); `rm -rf "$aside"` failure → `uninstall:
   ERROR retained <aside>: removal failed`, return 1. Run tests green; shellcheck/shfmt; commit.

## Task 3 — `install.ps1` replacement and uninstall

Files: modify `agent-skills/install.ps1`, `agent-skills/tests/native-replacement.ps1`.

Interfaces: `Find-MountBoundary [string]$Path` → first boundary path or `$null`, throws when
indeterminate; `Get-MountBoundaryReason [string]$Path` → reason string or `$null`.

Verification:
- Mode: focused-test — `Test-Fault mount-inspect clean_stage old absent absent 'mount-free
  ownership'`, `Test-Fault mount-discard discard_aside new absent old 'replacement committed'`
  (exit 0), and an uninstall fault pair via a new `Test-UninstallMount`; stubs override
  `Find-MountBoundary`. Windows CI adds a real junction below the target: standalone and `bzr`
  refuse and the junction's referent keeps its bytes. Green: `pwsh -NoProfile -File
  agent-skills/tests/native-replacement.ps1 -BzrBin target/debug/bzr` (macOS/Linux locally,
  both shells on Windows CI).

Steps:
1. Add the faults; run; expect failures.
2. Implement:

```powershell
function Find-MountBoundary {
    param([string]$Path)
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        # stdin avoids legacy native argument quoting on pwsh 7.0-7.2.
        $program = (Get-MountBoundaryProgram) + "`n" +
            'mount_boundary "$BZR_MOUNT_BOUNDARY_ROOT" /proc/self/mountinfo'
        $env:BZR_MOUNT_BOUNDARY_ROOT = $Path   # restored in finally
        $found = @($program | & /bin/sh -s)
        if ($LASTEXITCODE -ne 0) { throw "mount check exited $LASTEXITCODE" }
        if ($found.Count) { return $found[0] }
        return $null
    }
    $pending = [Collections.Generic.Queue[IO.DirectoryInfo]]::new()
    $pending.Enqueue([IO.DirectoryInfo]::new($Path))
    while ($pending.Count) {
        foreach ($entry in $pending.Dequeue().GetDirectories()) {
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $entry.FullName }
            $pending.Enqueue($entry)
        }
    }
    return $null
}
```

3. `Test-ReplacementCandidate` (not `-Detached`) returns `failed` with the refusal message;
   `discard_aside` checks first and returns `failed` with the retained message.
4. `Invoke-Uninstall`: resolve `$dest` with `GetUnresolvedProviderPathFromPSPath`; refuse
   before `[IO.Directory]::Move`; recheck the aside; remove with `Remove-ReplacementTree`;
   each failure writes `uninstall: ERROR ...` to stderr and sets `$script:Failed`. Commit.

## Task 4 — Rust installer

Files: create `src/skills/mount_boundary.rs`, `src/skills/mount_boundary_tests.rs`; modify
`src/skills/installer.rs`, `src/skills/installer_transaction.rs`, `src/skills/installer_tests.rs`.

Interfaces: `mount_boundary::find(root: &Path) -> io::Result<Option<PathBuf>>`;
`FileOperations::mount_boundary(&mut self, root: &Path) -> io::Result<Option<PathBuf>>`
(default `find`); `installer::mount_boundary_reason(path, ops) -> Option<String>`.

Verification:
- Mode: focused-test — parsing (`mount_point_under` with escaped space, sibling prefix, root
  itself; `decode_mount_path` octal), walk (`walk` with a predicate flagging a nested dir; free
  temp tree → `None`). `make test-one T=mount_boundary < /dev/null`.
- Mode: focused-test — installer: `TestOps` failures `MountAtTarget`, `MountAtAside`,
  `MountCheckError` → inspect refusal leaves target bytes and returns `DataIntegrity` containing
  `mount-free ownership`; discard retention returns `Ok` with a warning containing `replacement
  committed` and the aside path, aside retained. `make test-one T=installer < /dev/null`.

Steps: write tests (red), add module (`#[path = "mount_boundary.rs"] mod mount_boundary;` in
`installer.rs`), `walk` and `crosses` per platform (Unix `dev()` differs for directories;
Windows directory + reparse attributes), Linux table check via `fs::canonicalize`, wire
`preflight_destination`, `Transaction::inspect`, `Transaction::discard_aside`; green; commit.

## Task 5 — Docs and functional coverage

Files: `agent-skills/README.md`, `docs/bzr-cli.md`, `tests/functional/phases/18c-skills-install.sh`.

Verification:
- Mode: focused-test — functional `skills-reinstall-nested-tree-mount-free`: install, add a
  nested directory to a managed skill, reinstall; exit 0, empty stderr (warnings print there),
  no `.bzr-skill.*` residue. `make functional-test-all`.
- Mode: task-test-not-applicable — README/CLI prose: no executable consumer reads it.

Steps: add the paragraph (ownership rule, refusal, retained-aside warning, uninstall exit);
add the phase test; `make lint`, `make test`, `make skills-test`; commit.

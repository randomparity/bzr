# Mount-boundary handling for skill directory cleanup (#1128)

Decision record: [ADR 0149](../../adr/0149-skill-cleanup-mount-boundary.md).

## Problem

Five call sites recursively delete a detached skill directory: the replacement `discard_aside`
step of `agent-skills/install.sh`, `agent-skills/install.ps1` and `bzr skills install`
(`src/skills/installer_transaction.rs`), and the `--uninstall`/`-Uninstall` paths of both
standalone scripts. None checks for storage mounted below the directory, so a recursive delete
removes independently mounted content. The PowerShell uninstall also uses `Remove-Item -Recurse`,
which follows junctions on Windows PowerShell 5.1, and the POSIX uninstall ignores a failed
`rm` and reports success.

## Scope

Ownership rule (ADR 0149): a managed directory owns entries on its root's mount. A boundary is
a Linux `mountinfo` mount point at or below the root's physical path, a POSIX directory whose
device ID differs from the root's, or a Windows directory reparse point below the root.

| Caller | Before detach | After detach, before delete |
|---|---|---|
| `install.sh` replacement | `inspect` of an existing directory fails: `REFUSE <target>: cannot establish mount-free ownership: <reason>` | `discard_aside` fails: `replacement committed; retained previous skill at '<aside>': <reason>` → `warning`, exit 0 |
| `install.sh --uninstall` | `uninstall: REFUSE <target>: ...`, target untouched, exit 1 | `uninstall: ERROR retained <aside>: <reason>`, exit 1 |
| `install.ps1` | same two outcomes and messages | same |
| `bzr skills install` | `Transaction::inspect` and `preflight_destination` refuse (`DataIntegrity`, exit 10) | `discard_aside` warning naming the aside; command succeeds |

`<reason>` is `'<path>' is on another mount` (a Linux mount point found by the shell check is
shown octal-escaped as in `mountinfo`) or the error that stopped the check. The
replacement transition table (`tools/generate-skill-replacement.py` `EDGES`) is unchanged.

Components:

- `src/skills/mount_boundary.sh` — canonical POSIX function `mount_boundary ROOT TABLE`.
  Exit 0 and no output: mount-free. Exit 0 and output: the boundary paths. Nonzero: the check
  could not complete. Linux reads `TABLE` (field 5, octal-escaped) and walks device IDs; other
  systems walk device IDs with `stat -c %d` or `stat -f %d`, whichever the host accepts.
- The generator embeds it in `install.sh` (called with `"$MOUNT_TABLE"`, a global set to
  `/proc/self/mountinfo`) and in `install.ps1` as `Get-MountBoundaryProgram`, run with `/bin/sh -s`
  on non-Windows. `Find-MountBoundary` in `install.ps1` walks reparse points on Windows.
- `src/skills/mount_boundary.rs` — `find(root) -> io::Result<Option<PathBuf>>` with the same
  rule; `FileOperations::mount_boundary` defaults to it so tests inject outcomes.
- Both uninstalls use exact-name moves, recheck, and report a failed removal; PowerShell uses
  `[IO.Directory]::Move` and `Remove-ReplacementTree`.

Ownership: each caller keeps its own deletion; the POSIX check gains one canonical owner
shared by both scripts (criteria 2–3). No compatibility path is retained.

## Failure model

1. Actors and deployments: a local operator running `install.sh`, `install.ps1` (Windows
   PowerShell 5.1 or `pwsh` on Linux, macOS, Windows) or `bzr skills install` on Linux, macOS or
   Windows; CI running the same entry points.
2. Invariants and assets: bytes on a mount below a managed directory are never deleted by these
   callers; a committed install stays active and exits 0; refusal moves nothing.
3. Accepted failure classes:
   - A mount created after the recheck and before deletion — one writer per destination
     (ADR 0118); the window is one function call.
   - A POSIX mount (not Linux) that reports its parent's device ID — no portable metadata
     identifies it; recorded in ADR 0149.
   - Windows trees containing any directory reparse point are refused even when the link is
     not a mount — the installer never writes one; refusal loses nothing. This includes
     cloud-sync placeholders: a skill inside such a folder cannot be replaced or uninstalled
     in place until moved; the docs say so.
   - Stage and lock directories are not checked — the installer creates them privately.
4. Covered elsewhere: activation, rollback, permissions (#1044, ADR 0118); inventory (#1080);
   archive and offline inventory (#1178); concurrent installers (maintainer).

### Threat model

- Boundary inventory: existing — filesystem metadata of the destination tree (no new input);
  added — `/proc/self/mountinfo` text read by the shell and Rust checks.
- Actor model: the local operator and other processes of the same user; trust is placed in the
  kernel's mount table and `stat`.
- Controls: the shell compares mount table paths in the kernel's escaped form and reports them
  escaped; Rust decodes before comparing; names never reach a command
  line except as quoted arguments, and PowerShell hands the path to `/bin/sh` in the
  environment; an unreadable table or failed walk refuses or retains.
- Out of scope: another user racing the walk (destination is private, ADR 0118).

## Success

1. Each of the five callers refuses before detach when a boundary or failed check exists below
   an existing managed target; the target is byte-identical afterwards.
2. Each replacement caller retains the detached directory on a post-commit boundary, warns with
   its path and `replacement committed`, and exits 0.
3. Each uninstall retains and reports on a post-detach boundary or failed removal and exits 1.
4. Mount-free replacement and uninstall behave as before.

## Validation

- Shell checker: `agent-skills/tests/mount-boundary-test.sh` (focused-test) — fixture mount
  tables (escaped space, sibling-prefix non-match, root itself, unreadable table) and a `stat`
  shim reporting another device for one nested directory.
- `install.sh` flows: `agent-skills/tests/replacement-fault-test.sh` (focused-test) —
  injected boundary at inspect, discard and both uninstall points.
- PowerShell: `agent-skills/tests/native-replacement.ps1` (focused-test) — stubbed
  `Find-MountBoundary` faults; a junction inside the target on Windows CI.
  `installer-ps1-test.sh` (focused-test, run wherever `pwsh` is, including Linux CI) —
  the `/bin/sh` check through a reinstall, an uninstall and a quoted path under legacy passing.
- Rust: `src/skills/mount_boundary_tests.rs` and `installer_tests.rs` (focused-test) —
  mountinfo parsing and decoding, walk predicate, injected inspect and discard outcomes.
  Windows CI filters to `skills::installer::tests` and macOS CI runs no lib tests, so there
  `mount_boundary` is exercised through `installer_tests` and the native scripts only.
  CI feeds no real other-device entry to the device walk, and its `stat -f` arm runs only
  on macOS hosts, so both are verified by local macOS runs.
- Functional: `18c-skills-install.sh` reinstall over a nested managed tree (mount-free path).
  A real mount needs privileges the harness does not have (task-test-not-applicable for the
  boundary arm; covered by the fault tests above).
- Docs: `agent-skills/README.md`, `docs/bzr-cli.md` (task-test-not-applicable: prose).

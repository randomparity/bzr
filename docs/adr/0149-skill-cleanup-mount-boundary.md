# ADR 0149: Stop skill directory cleanup at mount boundaries

## Status

Accepted (2026-12-08), for #1128 under q1128-4b13dfe3.

## Context

Replacing a managed skill directory detaches the old tree and recursively removes it after the
new tree is active (ADR 0118). The standalone `--uninstall` paths detach and remove a managed
tree too. Owning the top-level directory, proven by its sentinel, does not establish ownership
of storage mounted below it. A recursive delete descends into a mounted directory and removes
the mounted filesystem's content before it fails to remove the mount point itself. Windows
PowerShell 5.1 `Remove-Item -Recurse` used by the PowerShell uninstall also follows directory
junctions.

## Decision

A managed skill directory owns its root and the entries that live on the root's mount. A
*mount boundary* is an entry at or below the root that another mount owns:

- **Linux:** a mount point listed in `/proc/self/mountinfo` at or below the root's physical
  path (this catches same-filesystem bind mounts and bind-mounted files), or a directory whose
  device ID differs from the root's.
- **macOS and other POSIX systems:** a directory whose device ID differs from the root's.
- **Windows:** a directory reparse point below the root (junction, volume mount point or
  directory symbolic link); the reparse tag is not inspected.

Every native caller checks before and after detachment:

1. Before detaching an existing directory for replacement or uninstall, a boundary, or a check
   that cannot complete, refuses. Nothing moves; `--force` does not bypass it.
2. After detachment and immediately before deletion, the caller rechecks the detached
   directory. A boundary or incomplete check retains it and reports its path, the reason, and
   whether the replacement already committed.
3. A committed install that retains its backup warns and exits successfully, the existing
   `discard_aside` → `warning` edge. An uninstall that retains a directory, or fails to remove
   one, exits nonzero.

The POSIX check has one canonical source, `src/skills/mount_boundary.sh`, embedded by
`tools/generate-skill-replacement.py` into `install.sh` and, for `pwsh` on Linux and macOS,
into `install.ps1`. PowerShell on Windows and the Rust installer implement the same rule
natively. The replacement transition table is unchanged.

## Consequences

The mount check reads metadata only and never follows symbolic links. A managed tree with no
mounts behaves as before. On Linux an unreadable `/proc/self/mountinfo` refuses replacement of
an existing directory and uninstall; a first install is unaffected. On Windows a managed tree
containing any directory reparse point is refused. The private staging directory and lock
directory are created by the installer and are not checked. A mount created between the
recheck and the delete is not detected (one writer per destination, ADR 0118). On POSIX
systems other than Linux, a mount that reports its parent's device ID is not detected. The
standalone POSIX check needs a `stat` that accepts `-c %d` or `-f %d`; a host without one
refuses replacement and uninstall of existing skills.

## Considered & rejected

- **Compare device IDs only, as `rm --one-file-system` does.** verified: a Linux bind mount
  exposes a subtree of an already-mounted filesystem, so it reports that filesystem's `st_dev`
  (source: mount(8) "Bind mount operation"; stat(2) `st_dev`).
- **Delete with a primitive that skips other mounts (`rm -x`, `--one-file-system`).**
  verified: macOS `man rm` documents `-x` ("do not cross mount points"), GNU uses
  `--one-file-system`, and neither covers same-device bind mounts or exists in .NET. It also
  deletes the rest of the tree, leaving a partial backup instead of a retained one.
- **Parse `mount` output on macOS.** verified: `mount | head -3` on macOS 27.2.1 prints
  `devfs on /dev (devfs, local, nobrowse)` with unescaped paths, so a path containing ` on `
  or ` (` is ambiguous.
- **Restore an uninstall's detached directory instead of retaining it.** judgment: the operator
  chose to retain and report the detached directory.
- **Run the POSIX script from the Rust installer.** judgment: Rust reads device IDs and the
  mount table natively; a shell dependency adds a failure mode to the offline installer.
- **Do nothing and document the hazard.** judgment: #1128 requires preserving independently
  mounted content.

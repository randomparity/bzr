# ADR 0118: Generate the skill installer replacement transaction

## Status

Proposed

## Context

ADR 0018 retains two standalone installers and an offline compiled installer.
Each installs a directory by staging files, moving the old directory aside and
activating the stage. Historically the three implementations took different
recovery actions after a failed move or failed removal of the backup.

## Decision

Maintain one finite transition table in development tooling. Check generated
native transitions into both standalone scripts and the Rust installer. Each
caller stages its payload in privately reserved space on the destination
filesystem. The native adapters perform operations and report their outcomes.

The supported shared contract is one writer per destination. All entry points
refuse regular-file targets and symlinks, including with standalone force.
Activating the staged directory commits the installation. Before commit, a
known failure restores the previous directory when possible. An uncertain
move retains recoverable content and reports its locations. After commit,
failure to remove a backup produces a warning and leaves the new skill active.
On Windows, apply the normal destination inheritance to installed directories and
files after confirmed activation. A permission adjustment failure warns while
leaving the committed skill active. A detached original keeps its previous permissions
and bytes throughout restoration or retention, including on its descendants. The
reservation and new stage use owner-private permissions.
On Linux, the installer verifies that its empty reservation is a directory owned by the
effective user, with no group or other access, before writing payloads. If that check
fails, it attempts to remove the empty reservation and reports any cleanup error.
Select a destination that supports private, user-owned directories.
The original macOS staging requirement is superseded by the maintainer decision in
[issue #1200](https://github.com/randomparity/bzr/issues/1200) (2026-12-04):

On macOS, installation proceeds with one warning on stderr when the destination volume
ignores ownership, another principal has an inheritable grant permitting modification,
or the read-only permission check cannot run or parse its result. The warning says that
other principals can modify skills installed at that destination. Read-only grants do not
warn. These warnings leave successful installation output and exit status unchanged.

## Consequences

The standalone scripts continue to run without a binary or generator, including
when fetching historical refs. The binary continues to use its embedded
payload. Maintainers regenerate outputs when editing the table or the embedded macOS
ACL preflight. CI checks for
drift and exercises sequential replacement through the native entry points.
A shared locking protocol would require a separate decision.

## Considered & rejected

- Delegate to the compiled command. This would remove the existing pre-binary
  bootstrap and select the executable's payload for historical ref installs.
- Retain three implementations with a conformance suite. Tests can catch
  divergence but leave three implementations deciding whether to restore.
- Coordinate concurrent installs across runtimes. This requires a distinct
  interoperable locking protocol and exceeds the sequential-install contract.

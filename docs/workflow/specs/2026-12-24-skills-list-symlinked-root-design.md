# Installed-skill listing below a linked root

## Problem and scope

`skills list` reports a valid installation as `foreign` when the selected home or project
folder is reached through a link ([#1471](https://github.com/randomparity/bzr/issues/1471)).
[ADR 0269](../../adr/0269-inspect-below-resolved-root.md) records the decision. Following
links below the root (ADR 0254) and changing `skills install` are out of scope.

## Design

`inventory_for` in `src/skills/inventory.rs` owns the change. After its absolute and Unicode
checks it opens the selected root with the no-follow reader. If the reader rejects a link, it
canonicalizes the root, and falls back to the given root when that fails.
It derives a second destination list from the resolved root with
`installer::destinations_for`, opens those paths, and reports the paths derived from the
selected root. The command layer, the reader and the installer do not change. This is a clean
extension: no caller migrates and no path becomes obsolete.

## Success

- S1. For a linked project, a project below a linked parent and a linked home, each skill
  that `skills install` placed reports `installed`, under the selected path.
- S2. A link below the root reports `foreign`, whether or not the root is a link.
- S3. A root that cannot be resolved keeps today's result: `missing` for an absent folder
  with no link on its path; `foreign` for a dangling or looping link, or an absent folder
  below a linked parent.
- S4. `docs/bzr-cli.md`, `README.md`, `skills list --help` and the embedded
  `bzr-reference/reference/commands.md` say that the selected root is resolved and that
  links below it are not followed.

Unit tests cover S1 to S3 on Unix and a junction root on Windows. Phase 18c covers S1 and S2
with the real binary and without credentials.

## Failure model

1. **Actors and deployments:** a local user, or a CI job acting as one, on Linux, macOS or
   Windows, listing their own home or project folder.
2. **Invariants and assets:** listing writes nothing; links below the root are not followed;
   the record schema does not change.
3. **Accepted failure classes:** a resolved path with an unreadable parent fails with a
   filesystem error, as the same unlinked path does today; a non-Unicode root fails with
   exit 7 even when its target is Unicode; reported paths can differ from the resolved ones install prints.
4. **Covered elsewhere:** links below the root: ADR 0254. Install behavior: the operator.

### Threat model

- **Boundary widened:** the selected root path, supplied by the local user through `HOME`
  or `--project`, may now pass through links. No boundary is added.
- **Untrusted party:** another local account that can write inside the selected tree.
- **Control:** the reader opens the resolved path one component at a time without following
  links, so an entry planted below the root is not read through a link.
- **Out of scope:** an account that controls the root or its ancestors. It could already
  replace the tree, and install follows the same links.

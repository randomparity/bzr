# ADR 0152: Standalone installers take their skill inventory from the payload

## Status

Proposed. The operator decides policy choices P1–P3 in the
[#1178 design](../workflow/specs/2026-12-08-standalone-skill-inventory-1178-design.md).
This record states the recommended options. If accepted, it partly supersedes ADR
0145: its clause that the standalone installers keep the six-core-skill selection
no longer applies.

## Context

`agent-skills/install.sh` and `install.ps1` hard-code six skill names for install,
dry-run, list and uninstall. `build.rs` embeds every skill under `content/skills/`,
twelve at this writing. Tagged payloads have held 5, 6, 8 and 12 skills (#1178
design, Problem table), so no single fixed list is right for every ref a user can
pin. The binary and both scripts write the same `.bzr-skill-managed` sentinel
(ADR 0018). The binary has no uninstall or list command. ADR 0018 and ADR 0118
keep both scripts runnable with no binary and no generator.

## Decision

- **Install** takes as its inventory the valid skills of the resolved payload: the
  local checkout, the pinned-ref archive or the custom archive. A valid skill is an
  immediate child directory (not a link), with a name matching
  `^[a-z0-9]+(-[a-z0-9]+)*$`, that contains a regular `SKILL.md`. Any other entry in
  the payload root stops the run with exit 1 before any destination write. This is
  the same rule `build.rs` applies, so a standalone install and the binary built
  from one payload agree.
- **Dry-run** resolves the payload as install does and prints that inventory,
  without writing to any destination.
- **List and uninstall** never fetch. Each handles the names in the local payload,
  if there is one, together with the names *discovered* in the destination.
  Discovery keeps each valid-named, non-link directory whose sentinel is a regular
  file of at most 16 KiB declaring `managed-by: bzr-skill` and `installed-skill:`
  equal to the directory's name. Each candidate then passes the existing link,
  ownership and mount checks before it is removed.
- Install never removes a name that it does not install. A collision on one name
  keeps the existing per-skill refusal.

## Consequences

- A fresh standalone install from a checkout installs the same skills as
  `bzr skills install` built from that checkout. This includes the reporting
  skills; their runtimes stay operator-provided (ADR 0145).
- Pinning v0.5.0 now succeeds with five skills; it used to exit 1. Pinning v0.8.2
  now installs eight skills; it used to install six.
- Uninstall now removes owned skills installed by the binary or from another ref.
  Before, they were left in place.
- A POSIX dry-run without a checkout now downloads, as PowerShell already does.
- A payload with a stray file or a directory missing `SKILL.md` is refused as a
  whole. No tagged release has such an entry.
- The README inventory table loses its `Standalone` column.

## Considered & rejected

- **A fixed historical set for each layout.** verified: `git ls-tree v0.5.0:agent-skills/skills`
  lists 5 skills and `git ls-tree v0.8.2:content/skills` lists 8 (this repository), so the
  six- and twelve-name sets fail both pins.
- **The script's own list intersected with the archive.** judgment: it never fails, but it
  drops every skill a newer ref adds, so `main` falls behind the binary again.
- **A generated current-name list plus discovery.** judgment: a second generated region
  and drift check, kept only so a run without a checkout can print absent rows.
- **Dry-run that never fetches.** judgment: a pinned dry-run could not name what it would
  install; PowerShell would also lose the resolution it performs today.
- **Skip malformed entries and install the rest.** judgment: it accepts payloads that no
  binary can embed, which reopens the mismatch this record closes.
- **Do nothing.** verified: `agent-skills/install.sh:10` lists 6 names while
  `src/skills/embedded_tests.rs` asserts 12 (origin/main 0daed8ee).

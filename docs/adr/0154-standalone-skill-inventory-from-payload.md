# ADR 0154: Standalone installers take their skill inventory from the payload

## Status

[ADR 0163](0163-strict-sentinel-replacement.md) supersedes the existence-only replacement clause.

Accepted (2026-12-08). The operator selected P1-A, P2-A and P3-A in the
[#1178 design](../workflow/specs/2026-12-08-standalone-skill-inventory-1178-design.md).
This record partly supersedes ADR 0145: its clause that the standalone installers keep
the six-core-skill selection no longer applies.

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
  `\A[a-z0-9]+(-[a-z0-9]+)*\z`, that holds an entry named exactly `SKILL.md`
  that is a regular file. This is the top-level rule `build.rs` applies.
  - Ignored: directories that contain no files, and top-level entries whose
    names start with `.`.
  - Any other entry stops the run with exit 1 before any destination write.
- **Dry-run** resolves the payload as install does and prints that inventory,
  without writing to any destination.
- **List and uninstall** never fetch, and the payload never adds names. In each
  destination they act on the *discovered* skills: valid-named directories (not
  links) whose `.bzr-skill-managed` file passes the binary's sentinel reader
  (`parse_sentinel`: regular file of at most 16 KiB, unique `key: value` lines,
  all four fields present, `managed-by: bzr-skill`, `installed-skill` equal to
  the directory name). Uninstall removes each one through the existing mount
  checks.
- Install never removes a name that it does not install. A collision on one name
  keeps the existing per-skill refusal.

## Consequences

- A fresh standalone install from a checkout installs the same skills as
  `bzr skills install` built from that checkout. This includes the reporting
  skills; their runtimes stay operator-provided (ADR 0145). Standalone staging
  leaves out each skill's direct `tests/` directory, as `build.rs` does (ADR 0151),
  for the checkout and for pinned archives alike.
- Pinning v0.5.0 now succeeds with five skills; it used to exit 1. Pinning v0.8.2
  now installs eight skills; it used to install six.
- Uninstall now removes owned skills installed by the binary or from another ref.
  It no longer removes a folder whose sentinel exists but fails the reader.
  The ownership test narrows. The set of removable names grows from six fixed
  names to every discovered skill. Install's replacement keeps its
  existence-only check (#1044).
- List shows installed bzr skills only. The `absent` and `shadowed` rows are
  gone, and so is uninstall's `skip` output for foreign folders.
- A POSIX dry-run without a checkout now downloads, as PowerShell already does.
- A payload with a stray non-dot file, or a directory missing `SKILL.md`, is
  refused as a whole. No tagged release has such an entry. A Finder `.DS_Store`
  is ignored here, although `build.rs` rejects it.
- The README inventory table loses its `Standalone` column.

## Considered & rejected

- **A fixed historical set for each layout.** verified: `git ls-tree v0.5.0:agent-skills/skills`
  lists 5 skills and `git ls-tree v0.8.2:content/skills` lists 8 (this repository), so the
  six- and twelve-name sets fail both pins.
- **The script's own list intersected with the archive.** judgment: it never fails, but it
  drops every skill a newer ref adds, so `main` falls behind the binary again.
- **Local-payload names plus discovery for list and uninstall.** verified: under `curl | sh`,
  `SCRIPT_DIR` resolves to `$PWD` (`agent-skills/install.sh:6`), so the payload consulted
  depends on the caller's directory; payload names would also need the strict reader at removal.
- **A generated or hand-kept current-name list.** judgment: a second inventory and drift check,
  kept only so list can print `absent` rows.
- **Keep today's existence-only ownership check.** verified: with it, a payload-named folder
  whose sentinel says `installed-skill: something-else` is removed by `--uninstall` on the
  current script (design review, origin/main 0daed8ee).
- **Dry-run that never fetches.** judgment: a pinned dry-run could not name what it would
  install; PowerShell would also lose the resolution it performs today.
- **Skip malformed entries and install the rest.** judgment: it accepts payloads that no
  binary can embed, which reopens the mismatch this record closes.
- **Do nothing.** verified: `agent-skills/install.sh:10` lists 6 names while
  `src/skills/embedded_tests.rs` asserts 12 (origin/main 0daed8ee).

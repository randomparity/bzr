# Standalone installers install the payload's skill inventory (#1178)

Status: design under review. Three policy choices (P1–P3 below) await an operator
decision; each lists its options and the recommended one. The rest of the design
assumes the recommended options. Decision record:
[ADR 0152](../../adr/0152-standalone-skill-inventory-from-payload.md).

## Problem

`agent-skills/install.sh` (line 10) and `agent-skills/install.ps1` (line 24) hard-code
six skill names. Install, dry-run, list and uninstall all use that list. `build.rs`
embeds every skill directory under `content/skills/`: twelve today, asserted by
`src/skills/embedded_tests.rs`. A fresh standalone install therefore omits six
skills that a binary built from the same payload installs.

The fixed list is also wrong for pinned archives. Tagged layouts, observed with
`git ls-tree <tag>:<payload-root>` on this repository:

| Tags | Payload root | Skills |
|---|---|---|
| v0.5.0, v0.6.0 | `agent-skills/skills/` | 5 (no `bzr-bulk-triage`) |
| v0.7.0–v0.8.1 | `agent-skills/skills/` | the 6 listed names |
| v0.8.2 | `content/skills/` | 8 |
| v0.9.0–v0.11.0 | `content/skills/` | the 12 current names |

Pinning v0.5.0 today fails on the missing `bzr-bulk-triage` and exits 1. Pinning
v0.8.2 silently drops `bzr-dry-run-confirm` and `bzr-release-tracking`.
Every tagged payload root contains only skill directories, each with a `SKILL.md`.

ADR 0145 records that the standalone installers keep the six-core selection. ADR
0152 partly supersedes that clause.

## Scope

In scope: how both standalone entry points choose the skill names they install,
plan, list and uninstall. Payload resolution stays as it is: the local checkout
first, otherwise the `BZR_SKILL_REF`/`BZR_SKILL_TARBALL_URL` archive with its
`content/skills/` layout or the historical `agent-skills/skills/` layout. The
canonical layout wins when both are present. Also in scope: replacement,
ownership, locking, mount and staging checks, and the README inventory table and
its parity test.

Excluded, with owners: replacement, activation, rollback and permissions (#1044);
per-entry-point inventory verification and docs (#1080); mount and cleanup policy
and the shared mount checker (#1128, ADR 0149), which stays byte-identical; and the
skill payload test layout, `build.rs` and `src/skills/embedded*` (#1065). This
change does not edit `src/skills/embedded_tests.rs`.

### Policy choices (operator decision pending)

**P1. Inventory for a checkout, pinned ref or custom archive.**
- **P1-A (recommended): the valid skills the selected payload provides.** A valid
  skill is an immediate child of the payload root that is a real directory (not a
  link), whose name matches `^[a-z0-9]+(-[a-z0-9]+)*$` (the rule in `build.rs`),
  and that contains a regular file named `SKILL.md`. A directory with no regular
  file at any depth is ignored, as `build.rs` ignores it. The same rule applies
  to the local checkout. Files inside a skill are staged as they are today
  (#1044). Pinning v0.5.0 then installs 5 skills, v0.8.2 installs 8, and `main`
  installs 12, which is what each ref's own binary embeds.
- P1-B: a specified set for each layout: the six names for `agent-skills/skills/`
  and the current twelve for `content/skills/`. v0.5.0 still fails, v0.8.2 still
  fails on four missing skills, and every new skill needs a list edit.
- P1-C: the script's own fixed list, intersected with the archive. Nothing fails,
  but skills that the ref adds are dropped, so `main` and new refs fall behind.

**P2. Names for dry-run, list and uninstall, including other-ref and binary-installed skills.**
- **P2-A (recommended): the payload when it is local, plus discovery.**
  *Discovery* means reading the immediate children of a destination and keeping
  each valid-named directory (not a link) whose `.bzr-skill-managed` sentinel is a
  regular file of at most 16 KiB containing the lines `managed-by: bzr-skill` and
  `installed-skill: <that directory's name>`. Before comparing, the installer
  drops a leading UTF-8 BOM and a trailing CR on each line, because Windows
  PowerShell 5 writes both. The binary writes the same sentinel
  (`src/skills/installer.rs:787`), and ADR 0018 makes the format shared. So a skill
  installed by `bzr skills install`, or by a script run against another ref, is
  found the same way.
  - Dry-run resolves the payload exactly as install does and prints its valid
    skills. It writes nothing to a destination. A checkout run stays offline. A
    pinned or raw run downloads into a temporary directory and removes it.
    PowerShell already resolves before a dry-run; POSIX gains this.
  - List never fetches (the existing `list does not fetch` test). It shows a row
    for each name in the local payload, if there is one, and for each discovered
    name, once each, sorted.
  - Uninstall never fetches. Its candidates are the same names as list, and each
    one goes through the existing `uninstall_skill`/`Remove-OwnedSkill` checks.
- P2-A′ (dry-run variant): dry-run never fetches. Without a local payload it
  prints `skills: the valid skills of the selected archive, resolved at install
  time` and no names. This keeps POSIX dry-run offline but gives no names for
  pinned refs. PowerShell would lose its current fetch.
- P2-B: a current-name list generated into both scripts by
  `tools/generate-skill-replacement.py` and checked for drift, plus discovery.
  List and dry-run then show the current names even without a checkout, at the
  cost of a second generated region and a drift test.
- P2-C: one hand-maintained list of twelve names. Skills from other refs, and
  binary-only names, stay invisible to list and uninstall.

**P3. Missing or malformed entries and single-name collisions.**
- **P3-A (recommended): reject the whole payload before any destination write.**
  The installer stops if the payload root contains any entry that is not a valid
  skill: a file, a link, an invalid name, or a directory that has files but no
  regular `SKILL.md`. Directories with no files at all are ignored. Dry-run
  stops the same way. The error names the entry and exits 1 before any lock or
  staging. `build.rs` refuses the same payload, so no binary
  could disagree with this choice. All tagged payloads pass (Problem table).
- P3-B: skip each invalid entry with a warning, install the rest, and exit 1.
- P3-C: skip invalid entries silently and exit 0.

The following behavior is the same under every option:
- If a skill is absent from the payload, install leaves any installed copy alone.
  Install never removes a name it does not install. List and uninstall still
  find that copy by discovery.
- A collision on one name keeps today's per-skill result. A foreign folder is
  refused unless `--force` is given. A link or a non-directory is always refused.
  The other skills continue and the run exits 1.
- Discovery excludes a directory whose sentinel is missing, malformed, larger
  than 16 KiB, or names a different skill. List shows such a directory only when
  its name is in the local payload, in the existing `shadowed (foreign folder)`
  form. Uninstall skips it.
- Installer working entries (`.bzr-skill.lock`, `.bzr-skill.work.*`,
  `.bzr-skill.rm.*`) fail the name rule, so discovery never finds them.
- A name found both in the payload and by discovery is handled once.

### Failure model

1. Actors and deployments: a local operator who runs either script from a
   checkout, a raw download, a pinned ref or a custom archive URL, on Linux,
   macOS or Windows; and CI running `make skills-test`.
2. Invariants and assets at stake:
   - Uninstall removes only directories that a bzr installer marked as its own.
   - Install replaces only owned folders, or foreign folders when `--force` is given.
   - The mount checker and the replacement table stay unchanged.
   - A fresh checkout install matches what the binary embeds.
   - Historical archives stay installable.
3. Accepted failure classes:
   - A user can forge a valid sentinel in a folder they own; uninstall then
     removes it. This is the same trust as today's six names: the operator owns
     the destination.
   - A pinned archive may change what its own skills mean. The trust anchor is
     TLS plus GitHub (ADR 0018).
4. Covered elsewhere: replacement and rollback (#1044, ADR 0118), mount
   boundaries (ADR 0149), and archive download trust (ADR 0018).

### Threat model

- Boundaries: the extracted archive tree (new: its names now decide which
  directories are created and read); the destination's existing entries (widened:
  discovery reads every sentinel at the top level).
- Actors: the archive host (trusted through TLS, per ADR 0018); local processes
  that write into the operator's destination (they can already plant folders).
- Controls: the payload name rule and the regular-`SKILL.md` check run before any
  write. Names are compared literally and never used as find or glob patterns,
  which keeps the `entry_kind` invariant. Sentinel reads are limited to 16 KiB and
  never follow links. Every removal still passes the existing link, ownership and
  mount checks.
- Out of scope: verifying archive signatures (ADR 0018 rejected it).

## Success

1. A fresh install from this checkout, on both entry points, produces exactly the
   set of directories that `bzr skills install` produces from the same commit
   (criterion 1).
2. Under P1-A, archives in the `content/skills/` layout, the historical layout,
   and with both layouts present each install exactly their valid skills. A
   five-skill historical archive exits 0 (criteria 2 and 3).
3. List and uninstall handle a discovered skill that is absent from the local
   payload. Uninstall leaves foreign folders, links, and folders whose sentinel
   names another skill untouched (criteria 3 and 4).
4. A malformed payload entry stops the run before any destination change, on both
   entry points (criterion 3).
5. Ownership, lock, staging and mount behavior keeps its existing tests green
   (criterion 2).

## Validation

- Success 1: `focused-test`. `installer-cli-compat-test.sh` compares each
  entry point's fresh install with the README table, which now has one inventory
  column. Phase `18c-skills-install.sh` compares a script install with a binary
  install on a real host.
- Success 2: `focused-test`. Fixtures in `installer-test.sh` and
  `installer-ps1-test.sh` with 5, 6 and 7 skills across the three layouts.
- Success 3: `focused-test`. The same suites plant a sentinel for an
  other-ref skill, a mismatched sentinel, a foreign folder and a link, then check
  list and uninstall.
- Success 4: `focused-test`. An archive with a stray file and an archive with a
  `SKILL.md`-less directory both exit 1, and the destination tree is unchanged.
- Success 5: `focused-test`. The existing `run.sh` suites, `replacement-drift-test.sh`
  and `mount-boundary-test.sh`, unchanged.
- ADR 0145 banner and README prose: `task-test-not-applicable`. These are prose
  records that no executable consumer reads, apart from the table, which
  Success 1 covers.

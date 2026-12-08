# Standalone installers install the payload's skill inventory (#1178)

Status: decided. On 2026-12-08 the operator selected the recommended option of each
policy choice (P1-A, P2-A, P3-A below) and approved the partial supersession of
ADR 0145. Decision record:
[ADR 0154](../../adr/0154-standalone-skill-inventory-from-payload.md).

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
0154 partly supersedes that clause.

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

### Policy choices (decided: P1-A, P2-A, P3-A)

**P1. Inventory for a checkout, pinned ref or custom archive.**
- **P1-A (recommended): the valid skills the selected payload provides.** A valid
  skill is an immediate child of the payload root that is a real directory (not a
  link), whose name matches `\A[a-z0-9]+(-[a-z0-9]+)*\z`, and that contains an
  entry named exactly `SKILL.md` (compared by listing, so `skill.md` on a
  case-insensitive volume does not count) that is a regular file. This is the
  top-level name and entrypoint rule `build.rs` applies. A directory with no
  regular file at any depth is ignored, as `build.rs` ignores it. Validation of
  files nested inside a skill stays with the existing staging (#1044); `build.rs`
  checks more there. Staging leaves out each skill's direct `tests/` directory, as
  `build.rs` does (ADR 0151), so the installed files match the binary's. The same rule applies to the local checkout. Pinning v0.5.0
  then installs 5 skills, v0.8.2 installs 8, and `main` installs 12, which is
  what each ref's own binary embeds.
- P1-B: a specified set for each layout: the six names for `agent-skills/skills/`
  and the current twelve for `content/skills/`. v0.5.0 still fails, v0.8.2 still
  fails on four missing skills, and every new skill needs a list edit.
- P1-C: the script's own fixed list, intersected with the archive. Nothing fails,
  but skills that the ref adds are dropped, so `main` and new refs fall behind.

**P2. Names for dry-run, list and uninstall, including other-ref and binary-installed skills.**
- **P2-A (recommended): dry-run uses the payload; list and uninstall use
  discovery alone, per destination.** *Discovery* reads the immediate children of
  one destination and keeps each valid-named directory (not a link) whose
  `.bzr-skill-managed` sentinel passes the binary's ownership reader
  (`parse_sentinel`, `src/skills/installer.rs:452-525`): a regular file (not a
  link) of at most 16 KiB; an optional leading UTF-8 BOM; CR allowed only
  before LF; every line `key: value` with a non-empty key without `:` and a
  non-empty value; no duplicate key; `managed-by`, `installed-skill`,
  `source-version` and `source-commit` present with ASCII values;
  `managed-by` equal to `bzr-skill` and `installed-skill` equal to the
  directory's name. The scripts also reject any line with a character outside
  printable ASCII, NUL included, which is stricter than the binary and only
  narrows removal. Keys compare case-sensitively, as in the binary.
  Every bzr installer since v0.5.0, and the binary, writes
  such a sentinel, so a skill installed by `bzr skills install` or from another
  ref is found the same way.
  - Dry-run resolves the payload exactly as install does and prints its valid
    skills. It writes nothing to a destination. A checkout run stays offline. A
    pinned or raw run downloads into a temporary directory and removes it,
    also when the payload is refused. PowerShell already resolves before a
    dry-run; POSIX gains this.
  - List never fetches, and the payload does not decide which rows appear. Per
    destination it prints
    one row per discovered skill, sorted: `present (V)` when V equals the local
    `VERSION`, `present, stale (installed V, source S) -- re-run install.sh`
    when it differs and the local payload directory has that name,
    `present (installed V)` when there is no local payload directory, and
    `present (installed V, not in this payload)` otherwise. The local `VERSION`
    and payload directory only choose that wording. Under `curl | sh` they are
    relative to the current directory, as today. A destination with
    none prints `(no bzr-managed skills)`. The `absent`, `symlink (shadowed)`
    and `shadowed (foreign folder)` rows go away.
  - Uninstall never fetches and never reads the payload. Per destination it
    removes each discovered skill through the existing `uninstall_skill` /
    `Remove-OwnedSkill` path, with its mount checks. A folder that discovery
    rejects is not a candidate, so it is left alone without a message. Today a
    folder among the six names whose sentinel merely exists is removed. Under
    this option it is kept unless its sentinel passes the reader. The ownership
    test narrows, but the set of names grows: from six fixed names to every
    discovered skill. Install's replacement keeps its existing check that the
    sentinel exists (#1044), so install and uninstall judge ownership
    differently. Both script suites share one set of sentinel fixtures.
- P2-A′ (dry-run variant): dry-run never fetches. Without a local payload it
  prints `skills: the valid skills of the selected archive, resolved at install
  time` and no names. This keeps POSIX dry-run offline but gives no names for
  pinned refs. PowerShell would lose its current fetch.
- P2-B: local-payload names plus discovery for list and uninstall. This keeps the
  `absent` and `shadowed` rows. But the payload is cwd-relative under `curl | sh`
  (`SCRIPT_DIR` is `$PWD`). A stray payload entry would also block uninstall.
  And payload names would need the strict reader applied again at removal.
- P2-C: one list of current names, generated into both scripts by
  `tools/generate-skill-replacement.py` or kept by hand, plus or minus
  discovery. Skills from other refs stay invisible without discovery, and the
  list adds a drift check or manual upkeep.

**P3. Missing or malformed entries and single-name collisions.**
- **P3-A (recommended): reject the whole payload before any destination write.**
  The installer stops if the payload root contains any entry that is not a valid
  skill: a file, a link, an invalid name, or a directory that has files but no
  `SKILL.md`. It ignores directories that contain no files. It also ignores
  top-level entries whose names start with `.`, such as a `.DS_Store` that
  Finder writes into a checkout. `build.rs` rejects such a file, so the two
  diverge there, deliberately. Dry-run stops the same way. The error names the
  entry and exits 1 before any lock or staging. All tagged payloads pass
  (Problem table).
- P3-A″: as P3-A but without the dot-entry exception. This matches `build.rs`
  exactly, but a Finder `.DS_Store` then blocks a macOS checkout install.
- P3-B: skip each invalid entry with a warning, install the rest, and exit 1.
- P3-C: skip invalid entries silently and exit 0.

The following behavior is the same under every option:
- If a skill is absent from the payload, install leaves any installed copy alone.
  Install never removes a name it does not install.
- A collision on one name keeps today's per-skill result. A foreign folder is
  refused unless `--force` is given. A link or a non-directory is always refused.
  The other skills continue and the run exits 1.
- Installer working entries (`.bzr-skill.lock`, `.bzr-skill.work.*`,
  `.bzr-skill.rm.*`, `.bzr-skill.<name>.<guid>`) fail the name rule. Discovery
  never finds them.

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

1. A fresh install from this checkout, on both entry points, produces the same
   set of skill directories as `bzr skills install` from the same commit
   (criterion 1).
2. Under P1-A, archives in the `content/skills/` layout, the historical layout,
   and with both layouts present each install exactly their valid skills. A
   five-skill historical archive exits 0 (criteria 2 and 3).
3. In each destination, list and uninstall handle exactly the discovered skills.
   This includes one absent from the local payload, and works from a raw run.
   Uninstall leaves these untouched: foreign folders, links, a folder whose
   sentinel names another skill or fails the reader, and a folder whose name
   is discovered only in the other destination (criteria 3 and 4).
4. A malformed payload entry stops install and dry-run with exit 1, on both
   entry points. The destination is unchanged and no temporary directory remains.
   A top-level dot entry does not stop it (criterion 3).
5. The existing ownership, lock, staging and mount tests stay green. The one
   exception is the `list flags shadowed` assertion in `installer-test.sh`. P2-A
   removes that row, so it is replaced by the Success 3 assertions. Any fixture
   that plants a sentinel must write one that passes the reader (criterion 2).

## Validation

- Success 1: `focused-test`. `installer-cli-compat-test.sh` compares each entry
  point's fresh install with the README table, which loses its `Standalone`
  column. Phase `18c-skills-install.sh` compares the `install.sh` listing with
  the binary install's listing in the same phase.
- Success 2: `focused-test`. Archive fixtures in `installer-test.sh` and
  `installer-ps1-test.sh` with 5 and 7 skills across the three layouts, and a
  pinned dry-run that names the archive's skills.
- Success 3: `focused-test`. The same suites, in both destinations (`--agent
  all`): an other-ref skill with a valid sentinel, a BOM+CRLF sentinel, a
  mismatched sentinel on a payload name, a sentinel missing `source-commit`, a
  foreign folder and a link. `native-replacement.ps1` adds an uninstall of a
  skill that Windows PowerShell 5.1 installed (Windows CI job).
- Success 4: `focused-test`. A copied-checkout fixture for each entry point
  holds a stray file, a link, a directory without `SKILL.md` and a `.DS_Store`.
  The stray-file case also runs as a pinned dry-run with a `TMPDIR` leak check.
- Success 5: `focused-test`. The existing `run.sh` suites,
  `replacement-drift-test.sh` and `mount-boundary-test.sh`.
- ADR 0145 banner and README prose: `task-test-not-applicable`. These are prose
  records with no executable reader. The table is the exception, and Success 1
  covers it.

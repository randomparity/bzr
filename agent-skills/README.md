# Agent Skills for bzr

Installable agent skills that teach AI coding agents (Claude Code, Codex, IBM
Bob, and other agents that read `~/.agents/skills`) how to drive the
[`bzr`](https://github.com/randomparity/bzr) Bugzilla CLI correctly. These ship
inside the `bzr` repo so they stay in lockstep with the CLI they document:
`agent-skills/VERSION` matches the crate version in `Cargo.toml`, as does every
"authored against `bzr` X.Y.Z" claim in `content/skills/`. `make skills-test` enforces
that (`tests/version-check.sh`), so refreshing the skills for a new CLI surface
and bumping the version are one change, not two.

## Skills

`bzr skills install` and the POSIX and PowerShell standalone installers each
install every skill in their payload ([ADR 0154](../docs/adr/0154-standalone-skill-inventory-from-payload.md)).
A pinned or older standalone payload installs the skills it contains.

| Skill | Purpose |
|-------|---------|
| `bzr-reference` | Command surface, `--json`, auth, and safe command use |
| `bzr-setup` | Configure a Bugzilla server and credentials |
| `bzr-file-bug` | File a well-formed bug |
| `bzr-find-related` | Find active and closed matches and confirm dependencies or duplicates |
| `bzr-triage-bug` | Read before updating an existing bug |
| `bzr-search-report` | Search and build a digest with `--json` and `jq` |
| `bzr-bulk-triage` | Preview and update batches of bugs |
| `bzr-dry-run-confirm` | Preview, verify, and apply a mutation |
| `bzr-dependency-analysis` | Collect and visualize Bugzilla dependency graphs |
| `bzr-project-manager-reporting` | Turn Bugzilla search results into a project report |
| `bzr-release-readiness` | Report release progress, blockers, and missing evidence |
| `bzr-release-tracking` | Track and reconcile bugs on a release milestone |
| `bzr-weekly-status` | Compare weekly snapshots and summarize changes |

## Install

With `bzr` installed, use the offline payload embedded in that exact binary release.
Choose the destination scope explicitly:

```
bzr skills install --agent all --global
bzr skills install --agent all --project .
```

`standard`/`bob`/`codex` install to `.agents/skills`; `claude` installs to
`.claude/skills`; `all` installs both. Global scope places those layouts below the
current user's home. Project scope places them below the supplied existing directory;
`.` means the current repository. The binary refuses foreign same-named skill folders
and symlinked destination components, and re-running it updates managed folders.

Without `bzr`, install straight from GitHub with the standalone installer:

```
curl -fsSL https://raw.githubusercontent.com/randomparity/bzr/main/agent-skills/install.sh | sh -s -- --agent all
```

Windows (PowerShell):

```
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/randomparity/bzr/main/agent-skills/install.ps1))) -Agent all
```

When run without the repository's canonical `content/skills/` directory (the piped
case), the standalone installer downloads the skill payload from `main`. Override the
source with `BZR_SKILL_REF` (a branch, tag, or commit) or `BZR_SKILL_TARBALL_URL` (a
full tarball/zip URL, or a local path for offline installs). This path may provide a
newer or explicitly pinned payload; unlike `bzr skills install`, it is not tied to the
version of a locally installed binary.

From a clone of this repo, run the installer in this directory instead:

```
cd agent-skills
./install.sh --agent all        # ~/.agents/skills and ~/.claude/skills
```

Standalone targets: `standard`/`bob`/`codex` → `~/.agents/skills`, `claude` →
`~/.claude/skills`, `all` → both. Run with no `--agent` to be prompted (a
terminal is required; the piped form must pass `--agent`). Other flags:
`--dry-run`, `--force` (overwrite a foreign same-named folder), `--uninstall`,
`--list`. Windows: `install.ps1` with the same options. `--list` and `--uninstall`
act on the skill folders in each destination whose `.bzr-skill-managed` file is a
well-formed `bzr-skill` record naming that folder, whichever payload installed them.
Install stops before writing anything when the payload holds an entry that is not a
skill directory with a `SKILL.md` file.

Before replacing a skill, both scripts validate the same marker used by list
and uninstall. They check the original skill name again after moving the folder
aside. The marker must be a regular file of at most 16 KiB with unique
`key: value` lines, `managed-by: bzr-skill`, the matching `installed-skill`,
and nonempty `source-version` and `source-commit`. Both scripts require printable
ASCII fields. They accept LF or CRLF and an optional leading UTF-8 BOM.

POSIX and PowerShell reserve `.bzr-skill.lock` per destination during
installation and uninstall. Both refuse an existing lock even with force.
If a lock blocks installation, wait for active installers to finish and retry.
If a lock remains after an interruption or a cleanup error, pause other
installs and confirm no installer is using that destination. Inspect the lock
and its contents. Leave uncertain locks, unfamiliar files and links untouched.
After independently confirming abandonment, move a legacy `pid` file to a
safe, unused path. A PID alone cannot establish ownership. Use `rmdir` on
the empty owner directory if present, then on the empty lock directory.
Run installers sequentially when mixing POSIX and the
binary or when another lock handoff or recovery is in progress. PowerShell
coordinates with one peer at a time.

If a marker is missing or invalid,
inspect the existing directory before using `--force` or `-Force` to replace it.
Force skips marker contents and still requires a known directory and marker
metadata. An unreadable marker without force stops replacement. If reading fails
after the move, use the reported paths to recover the old directory.
Regular files and symlinks are refused as replacement targets. If a move has an uncertain
outcome, the installer preserves recoverable bytes and reports their locations.
On Windows the installed skill and its contents inherit destination permissions after
activation. Permission and backup cleanup failures each produce a warning and leave
the installed skill active.
A restored or retained original keeps its previous permissions, including on Windows.
Existing readers can retain access to the reported recovery path.
A managed skill folder owns only the storage on its own mount. Before replacing or
uninstalling an existing folder, the installers refuse when anything below it belongs to
another mount, or when they cannot check: a Linux mount point (bind mounts included), a
directory on another device, or a Windows directory junction, mount point or link. If such
a mount appears after the old folder is detached, the installer keeps the detached copy and
reports its path. A replacement still succeeds with a warning; an uninstall exits non-zero.
On Windows any directory reparse point counts, including cloud-sync placeholders such as
OneDrive folders, so keep managed skills outside cloud-synced folders.
On Linux, the installer verifies that its empty reservation is a directory owned by the
effective user, with no group or other access, before writing payloads. If that check
fails, it attempts to remove the empty reservation and reports any cleanup error.
Select a destination that supports private, user-owned directories.
On macOS, installation proceeds with one warning on stderr when the destination volume
ignores ownership, another principal has an inheritable grant permitting modification,
or the read-only permission check cannot run or parse its result. The warning says that
other principals can modify skills installed at that destination. Read-only grants do not
warn. These warnings leave successful installation output and exit status unchanged.

The skills call the real `bzr` binary — install it from
<https://github.com/randomparity/bzr> if you have not.

## Reporting runtimes

Dependency analysis ships `collect.py`, `analyze.py`, and `render.py` inside its skill;
they require Python 3.9+ and only its standard library. Weekly status ships shell/jq
helpers and a shared strict UTF-8/JSON validator for fingerprints, snapshots, baselines, comparisons,
publication and output escaping.
They require a POSIX environment, `sh`, Python 3.9+ (standard library only), `jq`, filesystem
utilities, and `sha256sum` or `shasum`. Missing Python stops validation; installers do not provision it.
Use the installed skill's absolute root and explicit interpreters as shown in its instructions.
The compiled `bzr skills install` command provides the reporting programs; the operator provides
these runtimes. Standalone installers deliver the same skill folders, including these
programs, from their own payload.
Live collection requires Bugzilla connectivity; processing existing evidence does not need a checkout or download.
[ADR 0145](../docs/adr/0145-embedded-reporting-runtime.md) records ownership and the retained
offline delivery contract. `make skills-test` exercises the installed reporting runtimes from
a fresh project outside the checkout, using local evidence at the Bugzilla boundary.

## Updating

Pull the repo and re-run `./install.sh`. `./install.sh --list` shows which
installed skills are stale relative to your checkout.

## Development

```
make skills-test    # from the repo root: builds bzr, runs the full suite
```

`make skills-test` validates skill frontmatter, runs the command-surface drift
check in both directions against the freshly built `bzr`, verifies each
installer inventory against the table, exercises installer guards, enforces
the version contract above, and lints the shell sources. The command surface is authored
against `bzr` 0.11.1-dev. The installer copies whole skill folders, marks each
with a `.bzr-skill-managed` sentinel so it only ever touches its own folders, and
refuses to write through a symlinked destination or overwrite an unmarked
("foreign") folder without `--force`.

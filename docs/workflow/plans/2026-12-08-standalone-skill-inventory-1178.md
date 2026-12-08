# Standalone installers install the payload's skill inventory (#1178) — implementation plan

Goal: both standalone installers install, plan, list and uninstall the payload-derived skill
inventory of ADR 0152, replacing the fixed six-name lists.

Architecture: each script gains three small helpers — a name rule, a payload inventory that
rejects malformed entries, and a destination discovery that reads strict sentinels. Install and
dry-run iterate the payload inventory; list and uninstall iterate the union of local-payload and
discovered names. Replacement, ownership, lock, staging and mount code stay untouched.

Tech stack: POSIX sh (shellcheck, `shfmt -i 2`), PowerShell 5.1 and 7, bash functional phase.

Spec: `docs/workflow/specs/2026-12-08-standalone-skill-inventory-1178-design.md`.
ADR: `docs/adr/0152-standalone-skill-inventory-from-payload.md`.

This plan implements the recommended options P1-A, P2-A, P3-A. A different operator decision
revises the affected task before the build.

Expected implementation size: 230–330 changed lines (M) — ~45 install.sh, ~45 install.ps1,
~140 test fixtures and assertions across two suites, ~30 compat/functional, ~25 docs.

## Global Constraints

- `install.sh` stays POSIX sh; new external commands are limited to `find`, `wc`, `awk`, `sort`,
  already used by the script or its generated region. Names are never used as find/glob patterns.
- `install.ps1` keeps `#Requires -Version 5`; no new modules.
- Generated regions (`BEGIN/END GENERATED REPLACEMENT`) and `src/skills/*` stay byte-identical;
  `python3 tools/generate-skill-replacement.py --check` must still pass.
- Skill name rule: `^[a-z0-9]+(-[a-z0-9]+)*$`; sentinel cap 16384 bytes.
- Do not edit `docs/adr/README.md` (index row pending, orchestrator-owned) or
  `src/skills/embedded_tests.rs`.
- Tests: `make skills-test < /dev/null` (~10 min, background) and
  `make functional-test-all` (Docker; drop podman from PATH).

## File map

| File | Change |
|---|---|
| `agent-skills/install.sh` | drop `SKILL_NAMES`; add `valid_skill_name`, `payload_skills`, `declares_skill`, `managed_names`; dry-run resolves the payload |
| `agent-skills/install.ps1` | drop `$SkillNames`; add `Test-SkillName`, `Get-PayloadSkills`, `Test-DeclaresSkill`, `Get-ManagedNames` |
| `agent-skills/tests/installer-test.sh` | variable-size fixtures; malformed/discovery/list/uninstall cases |
| `agent-skills/tests/installer-ps1-test.sh` | the same cases for PowerShell |
| `agent-skills/tests/replacement-fault-test.sh` | it exports `SKILL_NAMES`; switch to a one-skill `SKILLS_SRC` |
| `agent-skills/tests/installer-cli-compat-test.sh` | parser reads a `Skill \| Purpose` table; every installer matches it |
| `agent-skills/README.md` | table loses `Standalone`; prose says standalone installs the payload's skills |
| `tests/functional/phases/18c-skills-install.sh` | parity arm: `install.sh` vs `bzr skills install` |
| `docs/adr/0145-embedded-reporting-runtime.md` | Status banner only: partially superseded by 0152 |

## Task 1 — POSIX inventory

Verification:
- Contract: fresh checkout install equals the valid payload set. Mode: focused-test.
  `installer-test.sh` "checkout install matches payload directories"; red: 6 ≠ 12; green:
  `sh agent-skills/tests/installer-test.sh`.
- Contract: archive inventory per layout (5-skill historical, 7-skill current, both). Mode:
  focused-test; red: historical 5-skill archive exits 1 today.
- Contract: malformed payload refused before writes (stray file; dir with files but no
  `SKILL.md`; link). Mode: focused-test; red: exit 0 today; green asserts exit 1 and an
  unchanged destination listing.
- Contract: list/uninstall discovery (other-ref owned skill found and removed; mismatched
  sentinel, foreign folder, link untouched; BOM+CRLF sentinel discovered). Mode: focused-test;
  red: other-ref skill not removed today.
- Contract: dry-run names the resolved payload (pinned fixture archive). Mode: focused-test.

Steps:
1. Write the fixtures: generalize `write_skills <root> <marker> <names...>`; add the cases above.
   Run `sh agent-skills/tests/installer-test.sh`; expect the listed red failures.
2. Implement in `install.sh`, replacing line 10 and the four `$SKILL_NAMES` loops:

```sh
valid_skill_name() {
  case "$1" in
  '' | -* | *- | *--* | *[!abcdefghijklmnopqrstuvwxyz0123456789-]*) return 1 ;;
  esac
}

# Set SKILLS to the payload's skills (ADR 0152); die on any other non-empty entry.
payload_skills() {
  SKILLS=""
  for entry in "$SKILLS_SRC"/* "$SKILLS_SRC"/.[!.]* "$SKILLS_SRC"/..?*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    if [ -d "$entry" ] && [ ! -L "$entry" ] && [ -z "$(find "$entry" -type f -print)" ]; then
      continue
    fi
    if ! valid_skill_name "${entry##*/}" || [ -L "$entry" ] || [ ! -d "$entry" ] ||
      [ -L "$entry/SKILL.md" ] || [ ! -f "$entry/SKILL.md" ]; then
      die "payload entry is not a skill directory with SKILL.md: $entry"
    fi
    SKILLS="$SKILLS ${entry##*/}"
  done
  [ -n "$SKILLS" ] || die "payload has no skills: $SKILLS_SRC"
}

declares_skill() {
  sentinel="$1/$SENTINEL"
  [ -f "$sentinel" ] && [ ! -L "$sentinel" ] || return 1
  size=$(wc -c <"$sentinel") && [ "$size" -le 16384 ] || return 1
  SKILL="$2" awk 'NR == 1 { sub(/^\357\273\277/, "") }
    { sub(/\r$/, "") }
    $0 == "managed-by: bzr-skill" { managed = 1 }
    $0 == "installed-skill: " ENVIRON["SKILL"] { named = 1 }
    END { exit !(managed && named) }' "$sentinel"
}

# Set SKILLS to local-payload names plus names discovered in each destination, sorted, unique.
managed_names() {
  local_names=""
  if [ -d "$SKILLS_SRC/bzr-reference" ]; then payload_skills; local_names=$SKILLS; fi
  SKILLS=$(
    for name in $local_names; do printf '%s\n' "$name"; done
    for dest in "$@"; do
      for entry in "$dest"/*; do
        name=${entry##*/}
        if valid_skill_name "$name" && [ -d "$entry" ] && [ ! -L "$entry" ] &&
          declares_skill "$entry" "$name"; then printf '%s\n' "$name"; fi
      done
    done | LC_ALL=C sort -u
  )
}
```

   Glob expansion is sorted in the C locale only when `LC_ALL=C`; set `LC_ALL=C` for the loop
   or sort `SKILLS` afterwards. `do_install` calls `payload_skills` once after
   `resolve_skills_src`; `main` calls `resolve_skills_src` for dry-run too (temp dir removed by
   the existing `cleanup` trap). `do_list`/`do_uninstall` call `managed_names "$@"` and loop
   over `$SKILLS`.
3. Re-run the suite; expect all green. `shellcheck agent-skills/install.sh` and
   `shfmt -i 2 -d agent-skills/install.sh` clean. Commit `fix(skills): install the payload's skill inventory from install.sh`.

## Task 2 — PowerShell inventory

Verification: the same five contracts as Task 1, in `installer-ps1-test.sh` (runs under `pwsh`);
red/green as in Task 1; green: `sh agent-skills/tests/installer-ps1-test.sh`.

Steps:
1. Add the cases (generalized `write_skills`, zip fixtures via `Compress-Archive`).
2. Implement, replacing line 24 and the three `$SkillNames` loops:

```powershell
function Test-SkillName { param([string]$Name) $Name -cmatch '^[a-z0-9]+(-[a-z0-9]+)*$' }

function Get-PayloadSkills {
    $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
    $names = [Collections.Generic.List[string]]::new()
    foreach ($entry in Get-ChildItem -LiteralPath $script:SkillsSrc -Force) {
        $isDir = ($entry.Attributes -band $invalid) -eq [IO.FileAttributes]::Directory
        if ($isDir -and -not (Get-ChildItem -LiteralPath $entry.FullName -Recurse -File -Force)) {
            continue
        }
        $md = Get-EntryAttributes (Join-Path $entry.FullName 'SKILL.md')
        if (-not (Test-SkillName $entry.Name) -or -not $isDir -or $null -eq $md -or ($md -band $invalid)) {
            throw "payload entry is not a skill directory with SKILL.md: $($entry.FullName)"
        }
        $names.Add($entry.Name)
    }
    if ($names.Count -eq 0) { throw "payload has no skills: $script:SkillsSrc" }
    $sorted = $names.ToArray(); [Array]::Sort($sorted, [StringComparer]::Ordinal); $sorted
}

function Test-DeclaresSkill {
    param([string]$Folder, [string]$Skill)
    $path = Join-Path $Folder $Sentinel
    $attrs = Get-EntryAttributes $path
    $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
    if ($null -eq $attrs -or ($attrs -band $invalid)) { return $false }
    if ((Get-Item -LiteralPath $path -Force).Length -gt 16384) { return $false }
    $lines = [IO.File]::ReadAllText($path).TrimStart([char]0xFEFF) -split "`r?`n"
    ($lines -ccontains 'managed-by: bzr-skill') -and ($lines -ccontains "installed-skill: $Skill")
}

function Get-ManagedNames {
    param([string[]]$Dests)
    $names = [Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
    if ($script:SkillsSrc -and (Test-Path (Join-Path $script:SkillsSrc 'bzr-reference') -PathType Container)) {
        Get-PayloadSkills | ForEach-Object { [void]$names.Add($_) }
    }
    foreach ($dest in $Dests | Where-Object { Test-Path -LiteralPath $_ -PathType Container }) {
        foreach ($entry in Get-ChildItem -LiteralPath $dest -Directory -Force) {
            if ((Test-SkillName $entry.Name) -and -not (Test-IsSymlink $entry.FullName) -and
                (Test-DeclaresSkill $entry.FullName $entry.Name)) { [void]$names.Add($entry.Name) }
        }
    }
    @($names)
}
```

   `Invoke-Install` computes `$skills = Get-PayloadSkills` once (dry-run already follows
   `Resolve-SkillsSrc`); `Invoke-Uninstall`/`Invoke-List` loop over `Get-ManagedNames $Dests`.
   Confirm `Get-EntryAttributes` returns `$null` for an absent path before relying on it.
3. Re-run; green. Commit `fix(skills): install the payload's skill inventory from install.ps1`.

## Task 3 — Inventory parity and records

Verification:
- Contract: every entry point's fresh install equals the README table. Mode: focused-test;
  `installer-cli-compat-test.sh` with the parser requiring `Skill | Purpose` and no installer
  filter; red before Task 1/2 lands is the posix 6 ≠ 12 mismatch; parser fixtures updated so
  each existing rejection case still bites.
- Contract: standalone vs binary parity on the functional host. Mode: focused-test; new 18c
  test `skills-standalone-matches-binary` installs `agent-skills/install.sh --agent standard`
  into a `FUNC_CONFIG_DIR` root and compares its `ls` with `SKILLS_EXPECTED`; red on main.
- Contract: README prose and ADR 0145 banner. Mode: task-test-not-applicable — prose with no
  executable consumer other than the table covered above.

Steps: update parser and fixtures; edit README table/prose (lines 14–28, 118); add the 18c test;
add `> **Partially superseded by [0152](0152-standalone-skill-inventory-from-payload.md)**
(2026-12-08): standalone inventory clause` to ADR 0145 Status; run `make skills-test < /dev/null`
and `make functional-test-all`; commit `test(skills): check standalone inventory parity`.

## Rollback

Each task is one commit; revert restores the fixed lists. No persisted state changes format.

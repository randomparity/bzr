# Standalone installers install the payload's skill inventory (#1178) — implementation plan

Goal: both standalone installers install and plan the payload-derived inventory, and list and
uninstall the discovered skills of each destination (ADR 0154), replacing the fixed six-name lists.

Architecture: each script gains a name rule, a payload inventory that rejects malformed entries,
and a per-destination discovery that applies the binary's sentinel reader. Install and dry-run
iterate the payload inventory; list and uninstall iterate discovery. Replacement, lock, staging
and mount code stay untouched.

Tech stack: POSIX sh (shellcheck, `shfmt -i 2`), PowerShell 5.1 and 7, bash functional phase.

Spec: `docs/workflow/specs/2026-12-08-standalone-skill-inventory-1178-design.md`.
ADR: `docs/adr/0154-standalone-skill-inventory-from-payload.md`.

This plan implements the operator-selected options P1-A, P2-A, P3-A (2026-12-08).

Expected implementation size: about 790 changed lines (corrected after the build from 300–420) —
~130 install.sh, ~135 install.ps1, ~350 fixtures and assertions in two suites, ~140
compat/native/fault/functional, ~50 docs. The first estimate counted additions only and missed
that the malformed-payload and discovery fixtures are written once per suite. Scope is unchanged.

## Global Constraints

- `install.sh` stays POSIX sh; new external commands are limited to `find`, `awk`, `wc`, `sort`, `tail`, `od`.
  Names are compared literally, never used as find or glob patterns.
- `install.ps1` keeps `#Requires -Version 5`; no new modules.
- Generated regions (`BEGIN/END GENERATED REPLACEMENT`) and `src/skills/*` stay byte-identical;
  `python3 tools/generate-skill-replacement.py --check` passes.
- Name rule `\A[a-z0-9]+(-[a-z0-9]+)*\z`; sentinel cap 16384 bytes; sentinel reader = spec P2-A.
- Do not edit `docs/adr/README.md` (index row pending, orchestrator-owned) or
  `src/skills/embedded_tests.rs`.
- Gates: `make skills-test < /dev/null` (~10 min, background), `make functional-test-all`
  (Docker; drop podman from PATH), and the `agent-skills.yml` Windows job green on the PR.

## File map

| File | Change |
|---|---|
| `agent-skills/install.sh` | drop `SKILL_NAMES`; add `valid_skill_name`, `payload_skills`, `sentinel_owns`, `discovered_skills`; dry-run resolves under the cleanup trap; list rows per spec |
| `agent-skills/install.ps1` | drop `$SkillNames`; add `Test-SkillName`, `Get-PayloadSkills`, `Test-SentinelOwns`, `Get-DiscoveredSkills` |
| `agent-skills/tests/installer-test.sh` | variable-size archive fixtures; copied-checkout malformed fixture; discovery cases; replace `list flags shadowed` |
| `agent-skills/tests/installer-ps1-test.sh` | the same cases for PowerShell |
| `agent-skills/tests/replacement-fault-test.sh` | stop exporting `SKILL_NAMES`; its one-skill `SKILLS_SRC` already defines the inventory |
| `agent-skills/tests/native-replacement.ps1` | delete three dead `$SkillNames` assignments; add one PS-5.1 uninstall discovery check |
| `agent-skills/tests/installer-cli-compat-test.sh` | parser reads a `Skill \| Purpose` table; every installer matches all rows |
| `agent-skills/README.md` | table loses `Standalone`; prose (lines 14–15, 118, 79–80 mirror) says standalone installs the payload's skills |
| `tests/functional/phases/18c-skills-install.sh` | test `skills-standalone-matches-binary` |
| `docs/adr/0145-embedded-reporting-runtime.md` | Status banner only |

## Task 1 — POSIX inventory, dry-run and discovery

Verification (all in `agent-skills/tests/installer-test.sh`; green: `sh agent-skills/tests/installer-test.sh`):
- Fresh checkout install equals the payload directories. focused-test; red: 6 ≠ 12.
- Archive inventory: 5-skill historical (red: exits 1 today), 7-skill current, both-layout precedence.
- Pinned dry-run prints the archive's 7 names, writes nothing, leaves `TMPDIR` empty; red: prints 6.
- Malformed copied checkout (copy `install.sh` into `<fx>/agent-skills/`, build
  `<fx>/content/skills` with valid skills plus one of: stray `notes.txt`, link `bzr-link`,
  `bzr-nomd/` holding only `README.md`, `bzr-case/skill.md`): each install and dry-run exits 1,
  destination absent; a `.DS_Store` alone does not stop it. red: exit 0 today.
- Discovery with `--agent all` from a raw run (`cd "$root/raw" && sh -s -- ... <"$INSTALL"`):
  other-ref `bzr-zeta` with a valid sentinel (BOM+CRLF form in `.claude/skills`) is listed as
  `not in this payload` and removed; payload-named `bzr-setup` whose sentinel says
  `installed-skill: other`, `bzr-file-bug` whose sentinel lacks `source-commit`, a foreign
  folder, a link, and a `.claude/skills/bzr-zeta` with an empty sentinel all survive.
  red: `bzr-zeta` survives and the mismatched `bzr-setup` is removed today.
- The `list flags shadowed` assertion is replaced by a `(no bzr-managed skills)` check on an empty
  destination; other existing assertions unchanged.

Steps:
1. Add the fixtures and cases; generalize `write_skills <root> <marker> <names...>`. Run the suite;
   expect the listed red results.
2. In `install.sh` delete line 10 and add:

```sh
valid_skill_name() {
  case "$1" in
  '' | -* | *- | *--* | *[!abcdefghijklmnopqrstuvwxyz0123456789-]*) return 1 ;;
  esac
}

# Set SKILLS to the payload's skills (ADR 0154); die on any entry that is not one.
payload_skills() {
  SKILLS=""
  for entry in "$SKILLS_SRC"/*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    if [ -d "$entry" ] && [ ! -L "$entry" ] && [ -z "$(find "$entry" -type f -print)" ]; then
      continue
    fi
    entrypoint=""
    if [ -d "$entry" ] && [ ! -L "$entry" ]; then
      for file in "$entry"/*; do
        if [ "${file##*/}" = SKILL.md ] && [ -f "$file" ] && [ ! -L "$file" ]; then entrypoint=1; fi
      done
    fi
    valid_skill_name "$name" && [ -n "$entrypoint" ] ||
      die "payload entry is not a skill directory with SKILL.md: $entry"
    SKILLS="$SKILLS $name"
  done
  [ -n "$SKILLS" ] || die "payload has no skills: $SKILLS_SRC"
}

# Succeed when $1/$SENTINEL passes the binary's sentinel reader for skill $2
# (installer.rs parse_sentinel); non-ASCII lines are rejected, which is stricter.
sentinel_owns() {
  sentinel="$1/$SENTINEL"
  [ -f "$sentinel" ] && [ ! -L "$sentinel" ] || return 1
  size=$(wc -c <"$sentinel") && [ "$size" -le 16384 ] || return 1
  case $(tail -c 1 "$sentinel" | od -An -tx1) in *0d*) return 1 ;; esac
  SKILL="$2" LC_ALL=C awk '
    NR == 1 { sub(/^\357\273\277/, "") }
    { sub(/\r$/, "") }
    /\r/ || /[^ -~]/ || !/^[^:]+: ./ { bad = 1; next }
    {
      split_at = index($0, ": ")
      key = substr($0, 1, split_at - 1)
      if (key in seen) bad = 1
      seen[key] = substr($0, split_at + 2)
    }
    END {
      exit !(!bad && seen["managed-by"] == "bzr-skill" &&
        seen["installed-skill"] == ENVIRON["SKILL"] &&
        seen["source-version"] != "" && seen["source-commit"] != "")
    }' "$sentinel"
}

# Print the skills discovered in destination $1, one per line, sorted.
discovered_skills() {
  for entry in "$1"/*; do
    name=${entry##*/}
    if valid_skill_name "$name" && [ -d "$entry" ] && [ ! -L "$entry" ] &&
      sentinel_owns "$entry" "$name"; then printf '%s\n' "$name"; fi
  done | LC_ALL=C sort
}
```

   The `tail | od` guard and the `/\r/` test reject a CR anywhere but before LF
   (`normalize_sentinel_line`, `src/skills/installer.rs:505`); cover both with one fixture each.
   In `main`, move `trap cleanup EXIT` / `trap 'exit 1' INT TERM` and `resolve_skills_src` out of
   the `DRY_RUN` branch (keep `probe_bzr` inside it). `do_install` calls `payload_skills` before
   the staging/lock loop and iterates `$SKILLS`. `do_uninstall` iterates
   `discovered_skills "$dest"` per destination. `do_list` prints rows per spec P2-A, testing
   `[ -d "$SKILLS_SRC/$name" ]` only to pick the stale text, and `(no bzr-managed skills)` when
   discovery is empty.
3. Re-run the suite (green); `shellcheck` and `shfmt -i 2 -d` on `install.sh` clean. Edit
   `replacement-fault-test.sh` line 22 to stop exporting `SKILL_NAMES`; run it green.

## Task 2 — PowerShell inventory, dry-run and discovery

Verification: the same contracts as Task 1 in `installer-ps1-test.sh` (archives as zips via
`Compress-Archive`; the malformed and checkout cases use a copied-checkout fixture with
`install.ps1` in `<fx>/agent-skills/`); green: `sh agent-skills/tests/installer-ps1-test.sh`.
`native-replacement.ps1`: delete the `$SkillNames` lines (187, 282, 432) and, after its existing
standalone install, assert `-Uninstall` removes the skill PowerShell wrote (red: none today,
it is a new assertion over existing behavior; it bites if discovery rejects PS 5.1's BOM+CRLF).

Steps:
1. Add the cases; run; expect red as in Task 1.
2. Replace line 24 and the three `$SkillNames` loops:

```powershell
function Test-SkillName { param([string]$Name) $Name -cmatch '\A[a-z0-9]+(-[a-z0-9]+)*\z' }

function Get-PayloadSkills {
    $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
    $names = [Collections.Generic.List[string]]::new()
    foreach ($entry in Get-ChildItem -LiteralPath $script:SkillsSrc -Force) {
        if ($entry.Name.StartsWith('.')) { continue }
        $isDir = ($entry.Attributes -band $invalid) -eq [IO.FileAttributes]::Directory
        if ($isDir -and -not (Get-ChildItem -LiteralPath $entry.FullName -Recurse -File -Force)) { continue }
        $md = if ($isDir) {
            Get-ChildItem -LiteralPath $entry.FullName -Force |
                Where-Object { $_.Name -ceq 'SKILL.md' -and -not ($_.Attributes -band $invalid) }
        }
        if (-not (Test-SkillName $entry.Name) -or -not $md) {
            throw "payload entry is not a skill directory with SKILL.md: $($entry.FullName)"
        }
        $names.Add($entry.Name)
    }
    if ($names.Count -eq 0) { throw "payload has no skills: $script:SkillsSrc" }
    $sorted = $names.ToArray(); [Array]::Sort($sorted, [StringComparer]::Ordinal); $sorted
}

function Test-SentinelOwns {
    param([string]$Folder, [string]$Skill)
    $path = Join-Path $Folder $Sentinel
    $attrs = Get-EntryAttributes $path
    $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
    if ($null -eq $attrs -or ($attrs -band $invalid)) { return $false }
    $bytes = [IO.File]::ReadAllBytes($path)
    if ($bytes.Length -gt 16384) { return $false }
    $text = [Text.UTF8Encoding]::new($false, $true).GetString($bytes).TrimStart([char]0xFEFF)
    $fields = @{}
    $lines = $text -split "`n"
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        if ($i -eq $lines.Count - 1 -and $line -eq '') { break }
        if ($line.EndsWith("`r")) {
            if ($i -eq $lines.Count - 1) { return $false }
            $line = $line.Substring(0, $line.Length - 1)
        }
        if ($line -notmatch '\A([^:]+): ([\x20-\x7e]+)\z' -or $fields.ContainsKey($Matches[1])) { return $false }
        $fields[$Matches[1]] = $Matches[2]
    }
    $fields['managed-by'] -ceq 'bzr-skill' -and $fields['installed-skill'] -ceq $Skill -and
        $fields['source-version'] -and $fields['source-commit']
}

function Get-DiscoveredSkills {
    param([string]$Dest)
    if (-not (Test-Path -LiteralPath $Dest -PathType Container)) { return @() }
    $names = foreach ($entry in Get-ChildItem -LiteralPath $Dest -Directory -Force) {
        if ((Test-SkillName $entry.Name) -and -not (Test-IsSymlink $entry.FullName) -and
            (Test-SentinelOwns $entry.FullName $entry.Name)) { $entry.Name }
    }
    $sorted = [string[]]@($names); [Array]::Sort($sorted, [StringComparer]::Ordinal); $sorted
}
```

   Bind `$Matches` before testing `ContainsKey` (split the condition) and catch the strict
   decoder's exception as `$false`. `Invoke-Install` calls `Get-PayloadSkills` once after
   `Resolve-SkillsSrc` (dry-run already resolves); `Invoke-Uninstall`/`Invoke-List` loop over
   `Get-DiscoveredSkills $dest` and print the spec P2-A rows.
3. Run green. Then the compat change: `documented_inventory` requires header `Skill | Purpose`,
   prints every row for every installer; update its fixtures so each rejection case still fails.
   Edit README table and prose. `sh agent-skills/tests/installer-cli-compat-test.sh` with
   `BZR_BIN=target/debug/bzr` green.
4. Commit Tasks 1–2 together (`fix(skills): install the payload skill inventory standalone`) so
   no commit leaves the compat test red.

## Task 3 — Functional parity and records

Verification:
- `skills-standalone-matches-binary` in `18c-skills-install.sh`: install with
  `BZR_SKILL_DEST_ROOT=<root> bash "$REPO_ROOT/agent-skills/install.sh" --agent standard`, then
  compare `ls "<root>/.agents/skills"` with `ls "$SKILLS_PROJECT/.agents/skills"` from the
  phase's binary install. focused-test; red on main (6 vs 12); green:
  `make functional-test-all`.
- ADR 0145 banner: task-test-not-applicable — an append-only Status line with no reader.

Steps: add the test with a unique semantic ID (`make check-functional-test-ids`); add to ADR 0145
Status `> **Partially superseded by [0154](0154-standalone-skill-inventory-from-payload.md)**
(2026-12-08): the standalone six-core-skill selection`; run `make skills-test < /dev/null` and
`make functional-test-all`; commit `test(skills): check standalone and binary inventory parity`.

## Rollback

Revert the Task 3 commit, then the Tasks 1–2 commit. No persisted format changes; sentinels are
read, never rewritten, by the new code.

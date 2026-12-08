#!/bin/sh
# Smoke-test install.ps1 via pwsh. Skips cleanly when pwsh is unavailable.
set -eu
# shellcheck disable=SC1007  # CDPATH= is intentional: zero it before cd
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# shellcheck disable=SC1091  # lib.sh path is dynamic; resolved at runtime
. "$HERE/lib.sh"
PS1="$HERE/../install.ps1"

if ! command -v pwsh >/dev/null 2>&1; then
  printf 'installer-ps1-test: pwsh not found; skipping.\n'
  exit 0
fi

fx=$(mktemp -d)
trap 'rm -r "$fx"' EXIT
trap 'exit 1' HUP INT TERM
unset BZR_SKILL_REF BZR_SKILL_TARBALL_URL
pwsh_bin=$(command -v pwsh)
mkdir "$fx/native-tools"
for tool in mkdir id stat; do
  ln -s "$(command -v "$tool")" "$fx/native-tools/$tool"
done

run_ps() {
  PS_RC=0
  BZR_SKILL_DEST_ROOT="$1" pwsh -NoProfile -File "$PS1" -Agent standard \
    >"$fx/output" 2>"$fx/error" || PS_RC=$?
}

root="$fx/clean"
run_ps "$root"
assert_eq "ps1 clean install exits 0" "0" "$PS_RC"
assert_file "ps1 installs SKILL.md" "$root/.agents/skills/bzr-reference/SKILL.md"
assert_file "ps1 stamps sentinel" "$root/.agents/skills/bzr-reference/.bzr-skill-managed"

root="$fx/foreign"
mkdir -p "$root/.agents/skills/bzr-reference"
printf 'MINE\n' >"$root/.agents/skills/bzr-reference/keep.txt"
run_ps "$root"
assert_eq "ps1 foreign refusal exits non-zero" "1" "$PS_RC"
assert_file "ps1 foreign content kept" "$root/.agents/skills/bzr-reference/keep.txt"

# A managed reinstall and uninstall run the /bin/sh mount check on the target and its aside.
root="$fx/quote\"d managed"
run_ps "$root"
run_ps "$root"
assert_eq "ps1 managed reinstall exits 0" "0" "$PS_RC"
assert_not_contains "ps1 managed reinstall retains nothing" "$(cat "$fx/error")" "retained"
set -- "$root/.agents/skills"/.bzr-skill.*
assert_no_path "ps1 managed reinstall removes its backup" "$1"
PS_RC=0
BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile -File "$PS1" -Agent standard -Uninstall \
  >"$fx/output" 2>"$fx/error" || PS_RC=$?
assert_eq "ps1 mount-free uninstall exits 0" "0" "$PS_RC"
assert_no_path "ps1 uninstall removes the skill" "$root/.agents/skills/bzr-reference"
PS_RC=0
pwsh -NoProfile -File "$HERE/mount-check-path.ps1" -Installer "$PS1" -Root "$fx" \
  >"$fx/output" 2>"$fx/error" || PS_RC=$?
assert_eq "ps1 mount check keeps a quoted path ($(cat "$fx/error"))" "0" "$PS_RC"

# Execute the documented ScriptBlock entry from a directory with only the raw script.
cp "$PS1" "$fx/install.ps1"
cd "$fx"
PS_RC=0
pwsh -NoProfile -Command '& ([scriptblock]::Create((Get-Content -Raw ./install.ps1))) -Help' \
  >output 2>error || PS_RC=$?
assert_eq "pathless -Help exits 0" "0" "$PS_RC"
assert_contains "pathless -Help prints usage" "$(cat output)" 'Usage: install.ps1'

write_skills() {
  for skill in \
    bzr-reference bzr-setup bzr-file-bug bzr-triage-bug \
    bzr-search-report bzr-bulk-triage; do
    mkdir -p "$1/$skill"
    printf '%s\n' "$2" >"$1/$skill/SKILL.md"
  done
}

archive_install() {
  layout=$1
  expected=$2
  version=$3
  source_root="$fx/$layout/bzr-fixture"
  mkdir -p "$source_root/agent-skills"
  printf '%s\n' "$version" >"$source_root/agent-skills/VERSION"
  if [ "$layout" != historical ]; then
    write_skills "$source_root/content/skills" "$expected"
  fi
  if [ "$layout" = historical ]; then
    write_skills "$source_root/agent-skills/skills" "$expected"
  elif [ "$layout" = both ]; then
    write_skills "$source_root/agent-skills/skills" "HISTORICAL-LOSES"
  fi
  archive="$fx/$layout.zip"
  # shellcheck disable=SC2016 # PowerShell expands its environment variables.
  ARCHIVE_SRC="$source_root" ARCHIVE_FILE="$archive" pwsh -NoProfile -Command \
    'Compress-Archive -LiteralPath $env:ARCHIVE_SRC -DestinationPath $env:ARCHIVE_FILE'
  root="$fx/dest $layout"
  PS_RC=0
  if [ "$layout" = historical ]; then
    BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_TARBALL_URL="$archive" BZR_SKILL_REF=pinned-old \
      PATH="$fx/native-tools" "$pwsh_bin" -NoProfile -Command \
      '& ([scriptblock]::Create((Get-Content -Raw ./install.ps1))) -Agent standard' \
      >output 2>error || PS_RC=$?
    assert_contains "pathless install bootstraps without bzr" "$(cat output)" 'bzr not found on PATH'
    commit=remote:pinned-old
  else
    BZR_SKILL_TARBALL_URL="$archive" run_ps "$root"
    commit=remote:url
  fi
  installed="$root/.agents/skills/bzr-reference"
  assert_eq "ps1 $layout remote install exits 0" "0" "$PS_RC"
  marker=$(cat "$installed/SKILL.md" 2>/dev/null || :)
  sentinel=$(cat "$installed/.bzr-skill-managed" 2>/dev/null || :)
  assert_eq "ps1 $layout payload" "$expected" "$marker"
  assert_contains "ps1 $layout version" "$sentinel" "source-version: $version"
  assert_contains "ps1 $layout ref" "$sentinel" "source-commit: $commit"
}

archive_install current CURRENT-ONLY CURRENT-9.9.1
archive_install historical HISTORICAL-ONLY HISTORICAL-9.9.2
archive_install both CURRENT-WINS BOTH-9.9.3
report "installer-ps1-test"

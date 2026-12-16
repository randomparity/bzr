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

test_sentinel_replacement ps1

fx=$(mktemp -d)
trap 'rm -r "$fx"' EXIT
trap 'exit 1' HUP INT TERM
unset BZR_SKILL_REF BZR_SKILL_TARBALL_URL
pwsh_bin=$(command -v pwsh)
pwsh -NoProfile -File "$HERE/destination-lock.ps1" -Root "$fx" \
  -Binary "${BZR_BIN:-$HERE/../../target/debug/bzr}" -ShellPath "$pwsh_bin"
mkdir "$fx/native-tools"
for tool in mkdir id stat; do
  ln -s "$(command -v "$tool")" "$fx/native-tools/$tool"
done

run_ps() {
  PS_RC=0
  BZR_SKILL_DEST_ROOT="$1" pwsh -NoProfile -File "$PS1" -Agent standard \
    >"$fx/output" 2>"$fx/error" || PS_RC=$?
}

# Exercise a failing Linux workspace check after the destination lock succeeds.
if [ "$(uname -s)" = Linux ]; then
  mkdir "$fx/fail-stage"
  cat >"$fx/fail-stage/stat" <<'STUB'
#!/bin/sh
set -eu
case "${4-}" in
*/.bzr-skill.bzr-reference.*)
  printf 'fixture\n' >"$4/keep"
  exit 1
  ;;
esac
exec "$REAL_STAT" "$@"
STUB
  chmod 700 "$fx/fail-stage/stat"
  root="$fx/linux-stage"
  REAL_STAT=$(command -v stat) PATH="$fx/fail-stage:$PATH" run_ps "$root"
  assert_eq "Linux staging fault fails" 1 "$PS_RC"
  dest="$root/.agents/skills"
  assert_no_path "failed staging releases its lock" "$dest/.bzr-skill.lock"
  set -- "$dest"/.bzr-skill.bzr-reference.*/keep
  assert_eq "failed staging preserves foreign bytes" fixture "$(cat "$1")"
fi

root="$fx/clean"
run_ps "$root"
assert_eq "ps1 clean install exits 0" "0" "$PS_RC"
assert_file "ps1 installs SKILL.md" "$root/.agents/skills/bzr-reference/SKILL.md"
assert_file "ps1 stamps sentinel" "$root/.agents/skills/bzr-reference/.bzr-skill-managed"
expected=$(for skill in "$HERE"/../../content/skills/*; do
  [ -f "$skill/SKILL.md" ] && printf '%s\n' "${skill##*/}"
done | LC_ALL=C sort)
installed=$(for skill in "$root"/.agents/skills/*; do
  printf '%s\n' "${skill##*/}"
done | LC_ALL=C sort)
assert_eq "ps1 checkout install matches payload directories" "$expected" "$installed"
assert_eq "ps1 checkout install omits each skill's tests directory" "" \
  "$(find "$root/.agents/skills" -mindepth 2 -maxdepth 2 -name tests -print)"

# A literal newline and glob must not split or expand into other destinations.
spaced="$fx/team
project[1]"
mv "$root" "$spaced"
root=$spaced

# Reveal the PowerShell tree only when POSIX takes its second destination lock.
mkdir -p "$root/.claude/skills" "$root/.agents/skills/.bzr-skill.lock" "$fx/reveal"
mv "$root/.agents" "$root/pending"
cat >"$fx/reveal/mkdir" <<'STUB'
#!/bin/sh
set -eu
mv "$BZR_SKILL_DEST_ROOT/pending" "$BZR_SKILL_DEST_ROOT/.agents"
exec "$REAL_MKDIR" "$@"
STUB
chmod 700 "$fx/reveal/mkdir"
(
  cd "$fx"
  REAL_MKDIR=$(command -v mkdir) PATH="$fx/reveal:$PATH" BZR_SKILL_DEST_ROOT="$root" \
    sh "$HERE/../install.sh" --agent all --uninstall
)
assert_file "uninstall skips the unreserved tree" "$root/.agents/skills/bzr-reference/SKILL.md"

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

# write_skills <root> <marker> [names...]; the default is the six names of v0.7.0.
write_skills() {
  skills_root=$1
  marker=$2
  shift 2
  [ "$#" -gt 0 ] || set -- bzr-reference bzr-setup bzr-file-bug bzr-triage-bug \
    bzr-search-report bzr-bulk-triage
  for skill in "$@"; do
    mkdir -p "$skills_root/$skill"
    printf '%s\n' "$marker" >"$skills_root/$skill/SKILL.md"
  done
}
FIVE="bzr-reference bzr-setup bzr-file-bug bzr-triage-bug bzr-search-report"
SEVEN="$FIVE bzr-bulk-triage bzr-new-skill"
count_skills() {
  n=0
  for entry in "$1"/*; do
    [ -d "$entry" ] && n=$((n + 1))
  done
  printf '%s\n' "$n"
}

archive_install() {
  layout=$1
  expected=$2
  version=$3
  source_root="$fx/$layout/bzr-fixture"
  mkdir -p "$source_root/agent-skills"
  printf '%s\n' "$version" >"$source_root/agent-skills/VERSION"
  if [ "$layout" != historical ]; then
    # shellcheck disable=SC2086 # the name list splits on purpose
    write_skills "$source_root/content/skills" "$expected" $SEVEN
  fi
  if [ "$layout" = historical ]; then
    # shellcheck disable=SC2086 # v0.5.0 shipped five skills
    write_skills "$source_root/agent-skills/skills" "$expected" $FIVE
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
  assert_eq "ps1 $layout skill count" "$4" "$(count_skills "$root/.agents/skills")"
}

archive_install current CURRENT-ONLY CURRENT-9.9.1 7
archive_install historical HISTORICAL-ONLY HISTORICAL-9.9.2 5
archive_install both CURRENT-WINS BOTH-9.9.3 7

# A pinned dry-run plans the archive's skills, writes nothing, and leaves no temp dir.
root="$fx/dest dry-run"
tmpd="$fx/tmp dry-run"
mkdir "$tmpd"
PS_RC=0
TMPDIR="$tmpd" BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_REF=pinned \
  BZR_SKILL_TARBALL_URL="$fx/current.zip" pwsh -NoProfile -File "$PS1" -Agent standard -DryRun \
  >"$fx/output" 2>"$fx/error" || PS_RC=$?
assert_eq "ps1 pinned dry-run exits 0" "0" "$PS_RC"
assert_contains "ps1 pinned dry-run names the archive's skills" "$(cat "$fx/output")" "bzr-new-skill"
assert_no_path "ps1 pinned dry-run writes nothing" "$root/.agents"
assert_eq "ps1 pinned dry-run leaves no temp dir" "" "$(ls -A "$tmpd")"

# A malformed payload entry stops install and dry-run before any write (ADR 0154).
make_checkout() {
  mkdir -p "$1/agent-skills"
  cp "$PS1" "$1/agent-skills/install.ps1"
  printf '%s\n' 'CHECKOUT-1.0.0' >"$1/agent-skills/VERSION"
  write_skills "$1/content/skills" "CHECKOUT" bzr-reference bzr-setup
}
for defect in stray-file link no-entrypoint lowercase-entrypoint bad-name; do
  co="$fx/checkout-$defect"
  make_checkout "$co"
  payload="$co/content/skills"
  case "$defect" in
  stray-file) printf 'notes\n' >"$payload/notes.txt" ;;
  link) ln -s bzr-reference "$payload/bzr-link" ;;
  no-entrypoint) mkdir "$payload/bzr-nomd" && printf 'x\n' >"$payload/bzr-nomd/README.md" ;;
  lowercase-entrypoint) mkdir "$payload/bzr-case" && printf 'x\n' >"$payload/bzr-case/skill.md" ;;
  bad-name) mkdir "$payload/Bzr_X" && printf 'x\n' >"$payload/Bzr_X/SKILL.md" ;;
  esac
  for mode in install dry-run; do
    root="$fx/dest $defect $mode"
    PS_RC=0
    if [ "$mode" = dry-run ]; then
      BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile -File "$co/agent-skills/install.ps1" \
        -Agent standard -DryRun >"$fx/output" 2>"$fx/error" || PS_RC=$?
    else
      BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile -File "$co/agent-skills/install.ps1" \
        -Agent standard >"$fx/output" 2>"$fx/error" || PS_RC=$?
    fi
    assert_eq "ps1 $defect payload refuses $mode" "1" "$PS_RC"
    assert_contains "ps1 $defect payload $mode names the entry" "$(cat "$fx/error")" \
      "payload entry is not a skill directory with SKILL.md"
    assert_no_path "ps1 $defect payload $mode writes nothing" "$root/.agents"
  done
done

# Top-level dot entries and directories without files do not stop an install.
co="$fx/checkout-dot"
make_checkout "$co"
printf 'finder\n' >"$co/content/skills/.DS_Store"
mkdir "$co/content/skills/bzr-empty"
root="$fx/dest dot"
PS_RC=0
BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile -File "$co/agent-skills/install.ps1" -Agent standard \
  >"$fx/output" 2>"$fx/error" || PS_RC=$?
assert_eq "ps1 dot entry does not stop install" "0" "$PS_RC"
assert_eq "ps1 dot entry install delivers the two skills" "2" "$(count_skills "$root/.agents/skills")"

# List and uninstall act on the bzr-owned skills of each destination (ADR 0154).
root="$fx/discovery"
agents="$root/.agents/skills"
claude="$root/.claude/skills"
plant_discovery_skills "$agents" "$claude"
mkdir -p "$agents/bzr-foreign"
printf 'mine\n' >"$agents/bzr-foreign/keep.txt"
plant_sentinel "$root/elsewhere/bzr-link" valid/bzr-link
ln -s "$root/elsewhere/bzr-link" "$agents/bzr-link"
run_pathless() {
  PS_RC=0
  BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile -Command \
    "& ([scriptblock]::Create((Get-Content -Raw ./install.ps1))) $*" \
    >"$fx/output" 2>"$fx/error" || PS_RC=$?
}
run_pathless -List
listing=$(cat "$fx/output")
assert_eq "ps1 pathless list exits 0" "0" "$PS_RC"
assert_contains "ps1 list shows an other-ref skill" "$listing" \
  "$(printf '%-18s present (installed 0.0.9)' bzr-zeta)"
assert_contains "ps1 list reads a BOM+CRLF sentinel" "$listing" \
  "$(printf '%-18s present (installed 0.0.9)' bzr-eta)"
for name in bzr-setup bzr-file-bug bzr-dup bzr-cr bzr-bom2 bzr-midcr bzr-upper bzr-nul bzr-foreign bzr-link; do
  assert_not_contains "ps1 list omits $name" "$listing" "$name"
done
run_pathless -Agent all -Uninstall
assert_eq "ps1 pathless uninstall exits 0 ($(cat "$fx/error"))" "0" "$PS_RC"
assert_no_path "ps1 uninstall removes an other-ref skill" "$agents/bzr-zeta"
assert_no_path "ps1 uninstall removes a BOM+CRLF skill" "$claude/bzr-eta"
assert_file "ps1 uninstall keeps a name owned only in the other destination" \
  "$claude/bzr-zeta/SKILL.md"
for name in bzr-setup bzr-file-bug bzr-dup bzr-cr bzr-bom2 bzr-midcr bzr-upper bzr-nul; do
  assert_file "ps1 uninstall keeps $name with a rejected sentinel" "$agents/$name/SKILL.md"
done
assert_file "ps1 uninstall keeps a foreign folder" "$agents/bzr-foreign/keep.txt"
assert_file "ps1 uninstall leaves a link target" "$root/elsewhere/bzr-link/SKILL.md"
if [ -L "$agents/bzr-link" ]; then
  _pass "ps1 uninstall leaves a link"
else
  _fail "ps1 uninstall leaves a link" "the link at $agents/bzr-link is gone"
fi

# With a local payload, list names a discovered skill the payload lacks.
co="$fx/checkout-list"
make_checkout "$co"
root="$fx/checkout-list-dest"
plant_sentinel "$root/.agents/skills/bzr-zeta" valid/bzr-zeta
PS_RC=0
BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile -File "$co/agent-skills/install.ps1" -Agent standard \
  -List >"$fx/output" 2>"$fx/error" || PS_RC=$?
assert_eq "ps1 checkout list exits 0" "0" "$PS_RC"
assert_contains "ps1 checkout list names a skill outside its payload" "$(cat "$fx/output")" \
  "$(printf '%-18s present (installed 0.0.9, not in this payload)' bzr-zeta)"
report "installer-ps1-test"

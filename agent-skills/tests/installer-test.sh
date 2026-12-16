#!/bin/sh
set -eu
# shellcheck disable=SC1007  # CDPATH= is a per-command env var, not an assignment
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# shellcheck disable=SC1091  # lib.sh path is dynamic; resolved at runtime
. "$HERE/lib.sh"
INSTALL="$HERE/../install.sh"
test_sentinel_replacement sh
SENTINEL=".bzr-skill-managed"

newroot() { mktemp -d; }
count_skills() {
  n=0
  for entry in "$1"/*; do
    [ -d "$entry" ] && n=$((n + 1))
  done
  printf '%s\n' "$n"
}

# --help exits 0 and mentions usage
out=$("$INSTALL" --help 2>&1) && rc=0 || rc=$?
assert_eq "help exits 0" "0" "$rc"
assert_contains "help shows --agent" "$out" "--agent"

# unknown agent exits non-zero
root=$(newroot)
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent bogus 2>&1) && rc=0 || rc=$?
assert_eq "unknown agent fails" "1" "$rc"
rm -rf "$root"

# dry-run standard: names all five skills, writes nothing
root=$(newroot)
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --dry-run 2>&1) && rc=0 || rc=$?
assert_eq "dry-run exits 0" "0" "$rc"
assert_contains "dry-run names reference" "$out" "bzr-reference"
assert_contains "dry-run names triage" "$out" "bzr-triage-bug"
assert_contains "dry-run names every payload skill" "$out" "bzr-weekly-status"
assert_contains "dry-run targets agents dir" "$out" ".agents/skills"
assert_no_path "dry-run wrote nothing" "$root/.agents/skills/bzr-reference"
rm -rf "$root"

# dry-run all: targets both dirs
root=$(newroot)
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent all --dry-run 2>&1) && rc=0 || rc=$?
assert_contains "dry-run all targets claude dir" "$out" ".claude/skills"
rm -rf "$root"

# real install writes folders + sentinels, reference subtree lands
root=$(newroot)
BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard >/dev/null 2>&1
assert_file "installs reference SKILL.md" "$root/.agents/skills/bzr-reference/SKILL.md"
assert_file "stamps sentinel" "$root/.agents/skills/bzr-reference/$SENTINEL"
assert_file "copies reference subtree" "$root/.agents/skills/bzr-reference/reference/commands.md"
sv=$(cat "$root/.agents/skills/bzr-reference/$SENTINEL")
assert_contains "sentinel records source-version" "$sv" "source-version:"

# idempotent re-run: still exits 0, folder still present
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "re-run idempotent exit 0" "0" "$rc"
assert_file "re-run keeps SKILL.md" "$root/.agents/skills/bzr-reference/SKILL.md"
rm -rf "$root"

# foreign folder (no sentinel) is refused, left intact, non-zero
root=$(newroot)
mkdir -p "$root/.agents/skills/bzr-reference"
printf 'MINE\n' >"$root/.agents/skills/bzr-reference/keep.txt"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "foreign folder refusal non-zero" "1" "$rc"
assert_file "foreign content untouched" "$root/.agents/skills/bzr-reference/keep.txt"
assert_no_path "foreign folder not stamped" "$root/.agents/skills/bzr-reference/$SENTINEL"

# --force overwrites the foreign folder
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --force 2>&1) && rc=0 || rc=$?
assert_eq "force overwrites foreign exit 0" "0" "$rc"
assert_file "force stamps sentinel" "$root/.agents/skills/bzr-reference/$SENTINEL"
assert_no_path "force replaced foreign content" "$root/.agents/skills/bzr-reference/keep.txt"
rm -rf "$root"

# symlink destination refused even with --force
root=$(newroot)
mkdir -p "$root/.agents/skills" "$root/elsewhere"
ln -s "$root/elsewhere" "$root/.agents/skills/bzr-reference"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --force 2>&1) && rc=0 || rc=$?
assert_eq "symlink refused even with force" "1" "$rc"
assert_no_path "nothing written through symlink" "$root/elsewhere/SKILL.md"
rm -rf "$root"

root=$(newroot)
dest="$root/.agents/skills"
mkdir -p "$dest/.bzr-skill.work.foreign"
printf 'unrelated scratch\n' >"$dest/.bzr-skill.work.foreign/keep"
printf 'foreign bytes\n' >"$dest/bzr-reference"
ln -s "$root/missing" "$dest/bzr-setup"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --force 2>&1) && rc=0 || rc=$?
assert_eq "force refuses regular files and dangling links" "1" "$rc"
assert_eq "regular file keeps its bytes" "foreign bytes" "$(cat "$dest/bzr-reference")"
assert_eq "dangling link keeps its destination" "$root/missing" "$(readlink "$dest/bzr-setup")"
assert_eq "foreign scratch keeps its bytes" "unrelated scratch" \
  "$(cat "$dest/.bzr-skill.work.foreign/keep")"
assert_not_contains "refusal does not announce success" "$out" "ok   bzr-reference"
assert_file "later skills still install" "$dest/bzr-file-bug/SKILL.md"
rm -rf "$root"

for holder in "$$" 999999 malformed; do
  root=$(newroot)
  lock="$root/.agents/skills/.bzr-skill.lock"
  mkdir -p "$lock"
  printf '%s\n' "$holder" >"$lock/pid"
  if [ "$holder" = malformed ]; then printf 'mine\n' >"$lock/keep"; fi
  out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --force 2>&1) && rc=0 || rc=$?
  assert_eq "refuse existing PID $holder" 1 "$rc"
  assert_contains "show lock path" "$out" "$lock"
  assert_contains "explain recovery" "$out" "inspect the lock"
  assert_eq "keep PID" "$holder" "$(cat "$lock/pid")"
  if [ "$holder" = malformed ]; then
    assert_eq "keep foreign file" mine "$(cat "$lock/keep")"
  fi
  assert_no_path "no installation" "$root/.agents/skills/bzr-reference"
  rm -r "$root"
done

# Change the first reservation as the installer takes its second lock.
root=$(newroot)
mkdir "$root/tools"
cat >"$root/tools/mkdir" <<'STUB'
#!/bin/sh
set -eu
if [ "$1" = "$BZR_SKILL_DEST_ROOT/.claude/skills/.bzr-skill.lock" ]; then
  lock="$BZR_SKILL_DEST_ROOT/.agents/skills/.bzr-skill.lock"
  case "$SCENARIO" in
  replace)
    mv "$lock" "$lock.old"
    "$REAL_MKDIR" "$lock"
    mv "$lock.old"/* "$lock/"
    ;;
  link)
    mv "$lock" "$lock.old"
    ln -s "$lock.old" "$lock"
    ;;
  marker)
    for entry in "$lock"/*; do
      mv "$entry" "$lock.old"
      "$REAL_MKDIR" "$entry"
    done
    ;;
  nested)
    for entry in "$lock"/owner.*; do
      if [ -d "$entry" ]; then printf 'mine\n' >"$entry/keep"; fi
    done
    ;;
  foreign) printf 'mine\n' >"$lock/keep" ;;
  esac
fi
exec "$REAL_MKDIR" "$@"
STUB
chmod +x "$root/tools/mkdir"
for scenario in replace link marker nested foreign; do
  project="$root/$scenario"
  mkdir -p "$project/.agents/skills" "$project/.claude/skills"
  lock="$project/.agents/skills/.bzr-skill.lock"
  out=$(REAL_MKDIR=$(command -v mkdir) PATH="$root/tools:$PATH" SCENARIO="$scenario" \
  BZR_SKILL_DEST_ROOT="$project" "$INSTALL" --agent all --uninstall 2>&1) && rc=0 || rc=$?
  assert_eq "$scenario fails release" 1 "$rc"
  assert_contains "$scenario reports retention" "$out" "cannot release destination lock"
  assert_no_path "$scenario releases Claude" "$project/.claude/skills/.bzr-skill.lock"
  if [ "$scenario" = nested ]; then
    assert_eq "preserve marker contents" mine "$(cat "$lock"/owner.*/keep)"
  elif [ "$scenario" = foreign ]; then
    assert_eq "preserve foreign bytes" mine "$(cat "$lock/keep")"
  else
    assert_eq "$scenario preserves marker" 1 "$(count_skills "$lock")"
  fi
done
rm -r "$root"

root=$(newroot)
mkdir "$root/tools"
printf '#!/bin/sh\nexit 1\n' >"$root/tools/mktemp"
chmod +x "$root/tools/mktemp"
mkdir -p "$root/.claude/skills"
out=$(PATH="$root/tools:$PATH" BZR_SKILL_DEST_ROOT="$root" \
  "$INSTALL" --agent claude --uninstall 2>&1) && rc=0 || rc=$?
assert_eq "failed publication stops uninstall" 1 "$rc"
assert_contains "failed publication explains recovery" "$out" "inspect the lock"
if [ ! -d "$root/.claude/skills/.bzr-skill.lock" ]; then
  _fail "preserve unconfirmed reservation" "missing Claude lock"
fi
rm -r "$root"

# uninstall removes owned folders, leaves a foreign same-named folder alone
root=$(newroot)
BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard >/dev/null 2>&1
mkdir -p "$root/.agents/skills/bzr-setup" # turn bzr-setup foreign by removing sentinel
rm -f "$root/.agents/skills/bzr-setup/$SENTINEL"
printf 'FOREIGN\n' >"$root/.agents/skills/bzr-setup/foreign.txt"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --uninstall 2>&1) && rc=0 || rc=$?
assert_eq "uninstall exits 0" "0" "$rc"
assert_no_path "owned folder removed" "$root/.agents/skills/bzr-reference"
assert_file "foreign folder kept" "$root/.agents/skills/bzr-setup/foreign.txt"
rm -rf "$root"

# list shows present, absent, shadowed, and stale states
root=$(newroot)
BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard >/dev/null 2>&1
# make bzr-file-bug stale by rewriting its sentinel version
sed 's/^source-version:.*/source-version: 0.0.1/' \
  "$root/.agents/skills/bzr-file-bug/$SENTINEL" >"$root/sm" && mv "$root/sm" "$root/.agents/skills/bzr-file-bug/$SENTINEL"
# make bzr-setup shadowed (foreign)
rm -f "$root/.agents/skills/bzr-setup/$SENTINEL"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --list 2>&1) && rc=0 || rc=$?
assert_eq "list exits 0" "0" "$rc"
assert_contains "list shows present" "$out" "present"
assert_contains "list flags stale" "$out" "bzr-file-bug       present, stale (installed 0.0.1"
assert_not_contains "list omits a folder without a sentinel" "$out" "bzr-setup"
rm -rf "$root"

# list reports an empty destination
root=$(newroot)
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --list 2>&1) && rc=0 || rc=$?
assert_eq "empty list exits 0" "0" "$rc"
assert_contains "empty list says so" "$out" "(no bzr-managed skills)"
rm -rf "$root"

# A fresh checkout install delivers exactly the payload's skills (ADR 0154).
root=$(newroot)
BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard >/dev/null 2>&1
expected=$(for skill in "$HERE"/../../content/skills/*; do
  [ -f "$skill/SKILL.md" ] && printf '%s\n' "${skill##*/}"
done | LC_ALL=C sort)
installed=$(for skill in "$root"/.agents/skills/*; do
  printf '%s\n' "${skill##*/}"
done | LC_ALL=C sort)
assert_eq "checkout install matches payload directories" "$expected" "$installed"
assert_eq "checkout install omits each skill's tests directory" "" \
  "$(find "$root/.agents/skills" -mindepth 2 -maxdepth 2 -name tests -print)"
rm -rf "$root"

# install warns (but succeeds) when bzr is not on PATH.
# Build a tool dir with the coreutils the installer needs but no bzr, so the
# probe fires while the install still finds its tools. Keying the PATH off a
# single tool's dir (e.g. dirname "$(command -v cp)") is not portable: on macOS
# cp is in /bin but dirname is in /usr/bin, so that drops dirname and the
# installer's own dirname call fails for the wrong reason.
root=$(newroot)
toolbin="$root/.toolbin"
mkdir -p "$toolbin"
for t in sh dirname cp mkdir mv rm rmdir cat mktemp find uname id stat; do
  p=$(command -v "$t" 2>/dev/null) && ln -sf "$p" "$toolbin/$t"
done
out=$(PATH="$toolbin" BZR_SKILL_DEST_ROOT="$root" sh "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "install succeeds without bzr" "0" "$rc"
assert_contains "warns about missing bzr" "$out" "bzr not found on PATH"
rm -rf "$root"

# FIX C2: dest root containing a space installs to the correct path (no word-splitting)
parent=$(newroot)
root="$parent/a b"
mkdir -p "$root"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "spacey dest root install exits 0" "0" "$rc"
assert_file "spacey dest root got skill" "$root/.agents/skills/bzr-reference/SKILL.md"
rm -rf "$parent"

# FIX C1: intermediate-path symlink is refused even with --force; nothing written through
root=$(newroot)
mkdir -p "$root/outside"
ln -s "$root/outside" "$root/.agents"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard --force 2>&1) && rc=0 || rc=$?
assert_eq "intermediate symlink refused" "1" "$rc"
assert_no_path "nothing written through ancestor symlink" "$root/outside/skills/bzr-reference/SKILL.md"
rm -rf "$root"

# FIX I4: --agent all: if the claude lock is held live, the agents lock must not leak
root=$(newroot)
mkdir -p "$root/.claude/skills/.bzr-skill.lock"
printf '%s\n' "$$" >"$root/.claude/skills/.bzr-skill.lock/pid"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent all 2>&1) && rc=0 || rc=$?
assert_eq "all aborts when claude locked" "1" "$rc"
assert_no_path "agents lock not leaked" "$root/.agents/skills/.bzr-skill.lock"
assert_file "other installer retains its Claude lock" "$root/.claude/skills/.bzr-skill.lock/pid"
rm -rf "$root"

# FIX M5: empty pid file is treated as live (fail-closed), not stale
root=$(newroot)
emptylock="$root/.agents/skills/.bzr-skill.lock"
mkdir -p "$emptylock"
: >"$emptylock/pid"
out=$(BZR_SKILL_DEST_ROOT="$root" "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "empty pid lock blocks (fail-closed)" "1" "$rc"
assert_contains "empty pid lock message contains locked" "$out" "locked"
rm -rf "$root"

# --- remote mode (issue #480) ---------------------------------------------
# Archives from current releases carry content/skills. Explicitly pinned
# historical releases carry agent-skills/skills. Keep both layouts covered, and
# ensure a transition archive prefers the current source when both are present.
fxroot=$(mktemp -d)

# write_skills <root> <marker> [names...]; the default is the six names of v0.7.0.
write_skills() {
  root="$1"
  marker="$2"
  shift 2
  [ "$#" -gt 0 ] || set -- bzr-reference bzr-setup bzr-file-bug bzr-triage-bug \
    bzr-search-report bzr-bulk-triage
  for skill in "$@"; do
    mkdir -p "$root/$skill"
    printf '%s\n' "$marker" >"$root/$skill/SKILL.md"
  done
}
FIVE="bzr-reference bzr-setup bzr-file-bug bzr-triage-bug bzr-search-report"
SEVEN="$FIVE bzr-bulk-triage bzr-new-skill"

current_root="$fxroot/current/bzr-fixture"
mkdir -p "$current_root/content" "$current_root/agent-skills"
# shellcheck disable=SC2086 # the name lists split on purpose
write_skills "$current_root/content/skills" "CURRENT-ONLY" $SEVEN
printf '%s\n' 'CURRENT-9.9.1' >"$current_root/agent-skills/VERSION"
(cd "$fxroot/current" && tar czf "$fxroot/current.tgz" bzr-fixture)

historical_root="$fxroot/historical/bzr-fixture"
mkdir -p "$historical_root/agent-skills"
# shellcheck disable=SC2086 # v0.5.0 shipped five skills
write_skills "$historical_root/agent-skills/skills" "HISTORICAL-ONLY" $FIVE
printf '%s\n' 'HISTORICAL-9.9.2' >"$historical_root/agent-skills/VERSION"
(cd "$fxroot/historical" && tar czf "$fxroot/historical.tgz" bzr-fixture)

both_root="$fxroot/both/bzr-fixture"
mkdir -p "$both_root/content" "$both_root/agent-skills"
write_skills "$both_root/content/skills" "CURRENT-WINS"
write_skills "$both_root/agent-skills/skills" "HISTORICAL-LOSES"
printf '%s\n' 'BOTH-9.9.3' >"$both_root/agent-skills/VERSION"
(cd "$fxroot/both" && tar czf "$fxroot/both.tgz" bzr-fixture)

# Current-only remote archive installs the canonical content/skills payload.
root=$(newroot)
tmpd=$(mktemp -d)
out=$(TMPDIR="$tmpd" BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_TARBALL_URL="$fxroot/current.tgz" \
  "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "current-layout remote install exits 0" "0" "$rc"
marker=$(cat "$root/.agents/skills/bzr-reference/SKILL.md" 2>/dev/null || true)
assert_contains "current-layout remote installs canonical payload" "$marker" "CURRENT-ONLY"
sv=$(cat "$root/.agents/skills/bzr-reference/$SENTINEL")
assert_contains "current-layout remote uses canonical version" "$sv" "CURRENT-9.9.1"
assert_eq "current-layout remote installs all seven skills" "7" "$(count_skills "$root/.agents/skills")"
assert_eq "no temp workdir leaked on success" "" "$(ls -A "$tmpd")"
rm -rf "$root" "$tmpd"

# Historical archives remain supported for an explicitly pinned pre-migration ref.
root=$(newroot)
mkdir "$root/raw"
out=$(cd "$root/raw" && BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_REF=pinned-old \
  BZR_SKILL_TARBALL_URL="$fxroot/historical.tgz" sh -s -- --agent standard <"$INSTALL" 2>&1) &&
  rc=0 || rc=$?
assert_eq "historical-layout remote install exits 0" "0" "$rc"
marker=$(cat "$root/.agents/skills/bzr-reference/SKILL.md" 2>/dev/null || true)
assert_contains "historical-layout remote installs fallback payload" "$marker" "HISTORICAL-ONLY"
sv=$(cat "$root/.agents/skills/bzr-reference/$SENTINEL")
assert_contains "historical-layout remote uses fallback version" "$sv" "HISTORICAL-9.9.2"
assert_contains "raw piped installer stamps pinned ref" "$sv" "source-commit: remote:pinned-old"
assert_eq "five-skill historical archive installs five" "5" "$(count_skills "$root/.agents/skills")"
rm -rf "$root"

# During the transition, the canonical payload must win over the legacy copy.
root=$(newroot)
out=$(BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_TARBALL_URL="$fxroot/both.tgz" \
  "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "both-layout remote install exits 0" "0" "$rc"
marker=$(cat "$root/.agents/skills/bzr-reference/SKILL.md" 2>/dev/null || true)
assert_contains "both-layout prefers canonical payload" "$marker" "CURRENT-WINS"
sv=$(cat "$root/.agents/skills/bzr-reference/$SENTINEL")
assert_contains "both-layout remote uses canonical version" "$sv" "BOTH-9.9.3"
rm -rf "$root"

# bogus tarball path aborts non-zero, writes nothing, leaks no temp dir
root=$(newroot)
tmpd=$(mktemp -d)
out=$(TMPDIR="$tmpd" BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_TARBALL_URL="$tmpd/nope.tgz" \
  "$INSTALL" --agent standard 2>&1) && rc=0 || rc=$?
assert_eq "bogus tarball aborts non-zero" "1" "$rc"
assert_no_path "bogus tarball writes nothing" "$root/.agents/skills/bzr-reference"
assert_eq "no temp workdir leaked on failure" "" "$(ls -A "$tmpd")"
rm -rf "$root" "$tmpd"

# --list with an env override set must NOT attempt a fetch (exit 0)
root=$(newroot)
out=$(BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_TARBALL_URL="/nonexistent/x.tgz" \
  "$INSTALL" --agent standard --list 2>&1) && rc=0 || rc=$?
assert_eq "list does not fetch" "0" "$rc"
rm -rf "$root"

# A pinned dry-run plans the archive's skills, writes nothing, and leaves no temp dir.
root=$(newroot)
tmpd=$(mktemp -d)
out=$(TMPDIR="$tmpd" BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_REF=pinned \
  BZR_SKILL_TARBALL_URL="$fxroot/current.tgz" "$INSTALL" --agent standard --dry-run 2>&1) &&
  rc=0 || rc=$?
assert_eq "pinned dry-run exits 0" "0" "$rc"
assert_contains "pinned dry-run names the archive's skills" "$out" "bzr-new-skill"
assert_no_path "pinned dry-run writes nothing" "$root/.agents"
assert_eq "pinned dry-run leaves no temp dir" "" "$(ls -A "$tmpd")"
rm -rf "$root" "$tmpd"

# A malformed payload entry stops install and dry-run before any write (ADR 0154).
# make_checkout <dir>: a private copy of the installer beside a two-skill payload.
make_checkout() {
  mkdir -p "$1/agent-skills"
  cp "$INSTALL" "$1/agent-skills/install.sh"
  printf '%s\n' 'CHECKOUT-1.0.0' >"$1/agent-skills/VERSION"
  write_skills "$1/content/skills" "CHECKOUT" bzr-reference bzr-setup
}
for defect in stray-file link no-entrypoint lowercase-entrypoint bad-name; do
  co="$fxroot/checkout-$defect"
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
    root=$(newroot)
    if [ "$mode" = dry-run ]; then
      out=$(BZR_SKILL_DEST_ROOT="$root" sh "$co/agent-skills/install.sh" --agent standard \
        --dry-run 2>&1) && rc=0 || rc=$?
    else
      out=$(BZR_SKILL_DEST_ROOT="$root" sh "$co/agent-skills/install.sh" --agent standard 2>&1) &&
        rc=0 || rc=$?
    fi
    assert_eq "$defect payload refuses $mode" "1" "$rc"
    assert_contains "$defect payload $mode names the entry" "$out" \
      "payload entry is not a skill directory with SKILL.md"
    assert_no_path "$defect payload $mode writes nothing" "$root/.agents"
    rm -rf "$root"
  done
done

# Top-level dot entries and directories without files do not stop an install.
co="$fxroot/checkout-dot"
make_checkout "$co"
printf 'finder\n' >"$co/content/skills/.DS_Store"
mkdir "$co/content/skills/bzr-empty"
root=$(newroot)
out=$(BZR_SKILL_DEST_ROOT="$root" sh "$co/agent-skills/install.sh" --agent standard 2>&1) &&
  rc=0 || rc=$?
assert_eq "dot entry does not stop install" "0" "$rc"
assert_eq "dot entry install delivers the two skills" "2" "$(count_skills "$root/.agents/skills")"
rm -rf "$root"

# A refused remote payload leaves no temp dir either.
bad_root="$fxroot/bad/bzr-fixture"
mkdir -p "$bad_root/content" "$bad_root/agent-skills"
write_skills "$bad_root/content/skills" "BAD"
printf 'stray\n' >"$bad_root/content/skills/notes.txt"
(cd "$fxroot/bad" && tar czf "$fxroot/bad.tgz" bzr-fixture)
root=$(newroot)
tmpd=$(mktemp -d)
out=$(TMPDIR="$tmpd" BZR_SKILL_DEST_ROOT="$root" BZR_SKILL_TARBALL_URL="$fxroot/bad.tgz" \
  "$INSTALL" --agent standard --dry-run 2>&1) && rc=0 || rc=$?
assert_eq "refused remote dry-run exits 1" "1" "$rc"
assert_eq "refused remote dry-run leaves no temp dir" "" "$(ls -A "$tmpd")"
rm -rf "$root" "$tmpd"

# list and uninstall act on the bzr-owned skills of each destination (ADR 0154).
root=$(newroot)
agents="$root/.agents/skills"
claude="$root/.claude/skills"
plant_discovery_skills "$agents" "$claude"
mkdir -p "$agents/bzr-foreign"
printf 'mine\n' >"$agents/bzr-foreign/keep.txt"
plant_sentinel "$root/elsewhere/bzr-link" valid/bzr-link
ln -s "$root/elsewhere/bzr-link" "$agents/bzr-link"
mkdir "$root/raw"
out=$(cd "$root/raw" && BZR_SKILL_DEST_ROOT="$root" sh -s -- --agent all --list <"$INSTALL" 2>&1) &&
  rc=0 || rc=$?
assert_eq "raw list exits 0" "0" "$rc"
assert_contains "list shows an other-ref skill" "$out" \
  "$(printf '%-18s present (installed 0.0.9)' bzr-zeta)"
assert_contains "list reads a BOM+CRLF sentinel" "$out" \
  "$(printf '%-18s present (installed 0.0.9)' bzr-eta)"
for name in bzr-setup bzr-file-bug bzr-dup bzr-cr bzr-bom2 bzr-midcr bzr-upper bzr-nul bzr-foreign bzr-link; do
  assert_not_contains "list omits $name" "$out" "$name"
done
out=$(cd "$root/raw" && BZR_SKILL_DEST_ROOT="$root" sh -s -- --agent all --uninstall \
  <"$INSTALL" 2>&1) && rc=0 || rc=$?
assert_eq "raw uninstall exits 0" "0" "$rc"
assert_no_path "uninstall removes an other-ref skill" "$agents/bzr-zeta"
assert_no_path "uninstall removes a BOM+CRLF skill" "$claude/bzr-eta"
assert_file "uninstall keeps a name owned only in the other destination" "$claude/bzr-zeta/SKILL.md"
for name in bzr-setup bzr-file-bug bzr-dup bzr-cr bzr-bom2 bzr-midcr bzr-upper bzr-nul; do
  assert_file "uninstall keeps $name with a rejected sentinel" "$agents/$name/SKILL.md"
done
assert_file "uninstall keeps a foreign folder" "$agents/bzr-foreign/keep.txt"
assert_file "uninstall leaves a link target" "$root/elsewhere/bzr-link/SKILL.md"
if [ -L "$agents/bzr-link" ]; then
  _pass "uninstall leaves a link"
else
  _fail "uninstall leaves a link" "the link at $agents/bzr-link is gone"
fi
rm -rf "$root"

# With a local payload, list names a discovered skill the payload lacks.
co="$fxroot/checkout-list"
make_checkout "$co"
root=$(newroot)
plant_sentinel "$root/.agents/skills/bzr-zeta" valid/bzr-zeta
out=$(BZR_SKILL_DEST_ROOT="$root" sh "$co/agent-skills/install.sh" --agent standard --list 2>&1) &&
  rc=0 || rc=$?
assert_eq "checkout list exits 0" "0" "$rc"
assert_contains "checkout list names a skill outside its payload" "$out" \
  "$(printf '%-18s present (installed 0.0.9, not in this payload)' bzr-zeta)"
rm -rf "$root"
rm -rf "$fxroot"

report "installer-test"
sh "$HERE/replacement-fault-test.sh"

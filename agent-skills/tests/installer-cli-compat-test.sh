#!/bin/sh
set -eu

# shellcheck disable=SC1007
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# shellcheck disable=SC1091
. "$HERE/lib.sh"

INSTALL_SH="$HERE/../install.sh"
INSTALL_PS1="$HERE/../install.ps1"
BZR_BIN=${BZR_BIN:?installer CLI compatibility test requires BZR_BIN}
SENTINEL=.bzr-skill-managed
TEST_ROOT=$(mktemp -d)

cleanup() {
  rm -rf "$TEST_ROOT"
}
trap cleanup EXIT HUP INT TERM

install_with() {
  case "$1" in
  rust) "$BZR_BIN" skills install --agent standard --project "$2" ;;
  posix) BZR_SKILL_DEST_ROOT="$2" "$INSTALL_SH" --agent standard ;;
  powershell) BZR_SKILL_DEST_ROOT="$2" pwsh -NoProfile -File "$INSTALL_PS1" -Agent standard ;;
  esac
}

# Print the skills every installer delivers according to the README's "## Skills"
# table (ADR 0154). Every line of that section containing a pipe must be the
# expected header, the separator, or a data row naming one skill; anything else
# fails with its line number instead of dropping out of the comparison.
documented_inventory() {
  awk -F '|' '
    function fail(reason) {
      printf "README Skills table line %d: %s: %s\n", NR, reason, raw > "/dev/stderr"
      failed = 1
      exit 1
    }
    { sub(/\r$/, ""); raw = $0 }
    /^## / { in_skills = ($0 == "## Skills"); next }
    !in_skills || $0 !~ /\|/ { next }
    $0 !~ /^(   |  | )?\|/ { fail("table row does not start with |") }
    {
      gsub(/^[[:blank:]]+|[[:blank:]]+$/, "", $2)
      rows++
    }
    rows == 1 && ($2 != "Skill" || $3 !~ /^[[:blank:]]*Purpose[[:blank:]]*$/) { fail("expected the Skill | Purpose header") }
    rows == 1 { next }
    rows == 2 && raw !~ /^[ |:-]+$/ { fail("expected the header separator") }
    rows == 2 { next }
    $2 !~ /^`[a-z0-9]+(-[a-z0-9]+)*`$/ { fail("skill cell is not one backticked skill name") }
    { print substr($2, 2, length($2) - 2) }
    END {
      if (!failed && rows < 3) {
        print "README has no Skills table data rows" > "/dev/stderr"
        exit 1
      }
    }
  ' "$1"
}

assert_documented_inventory() {
  installer=$1
  destination=$2
  documented=$(documented_inventory "$HERE/../README.md")
  expected=$(printf '%s\n' "$documented" | LC_ALL=C sort)
  installed=$(
    for skill in "$destination/.agents/skills/"*; do
      [ -f "$skill/SKILL.md" ] || continue
      printf '%s\n' "${skill##*/}"
    done | LC_ALL=C sort
  )
  assert_eq "$installer fresh install matches the README inventory" "$expected" "$installed"
}

# write_inventory: a README fixture whose Skills table ends with the rows read
# from stdin, framed by valid-looking tables in other sections.
write_inventory() {
  {
    cat <<'EOF'
# Fixture

## Other

| Skill | Purpose |
| ----- | ------- |
| `before-table` | Outside the Skills section |

## Skills

| Skill | Purpose |
| ----- | ------- |
|  `bzr-included`   | Included skill |
| `bzr-second` | Bundled skill |
EOF
    cat
    cat <<'EOF'

## Install

| `after-table` | Outside the Skills section |
EOF
  } >"$TEST_ROOT/inventory.md"
}

# assert_inventory <name> <expected>
assert_inventory() {
  if actual=$(documented_inventory "$TEST_ROOT/inventory.md"); then
    assert_eq "$1" "$2" "$actual"
  else
    _fail "$1" "the inventory parser rejected the fixture"
  fi
}

# assert_inventory_rejected <name> <line> <reason> <original-row>
assert_inventory_rejected() {
  if diagnostic=$(documented_inventory "$TEST_ROOT/inventory.md" 2>&1 >/dev/null); then
    _fail "$1" "a malformed row was accepted"
  else
    assert_eq "$1" "README Skills table line $2: $3: $4" "$diagnostic"
  fi
}

write_inventory </dev/null
assert_inventory "inventory reads only the Skills table" "bzr-included
bzr-second"
write_inventory <<'EOF'
| `bug-summary` | Unprefixed skill |
   | `bzr-indented` | Indented row |
EOF
assert_inventory "unprefixed and indented rows stay in the inventory" "bzr-included
bzr-second
bug-summary
bzr-indented"
awk '{ printf "%s\r\n", $0 }' "$TEST_ROOT/inventory.md" >"$TEST_ROOT/crlf.md"
mv "$TEST_ROOT/crlf.md" "$TEST_ROOT/inventory.md"
assert_inventory "CRLF line endings keep the inventory" "bzr-included
bzr-second
bug-summary
bzr-indented"
write_inventory <<'EOF'
|  bzr-plain   | Unquoted name |
EOF
assert_inventory_rejected "unnamed skill row fails" 15 \
  "skill cell is not one backticked skill name" '|  bzr-plain   | Unquoted name |'
write_inventory <<'EOF'
`bzr-bare` | No leading pipe |
EOF
assert_inventory_rejected "row without a leading pipe fails" 15 \
  "table row does not start with |" "\`bzr-bare\` | No leading pipe |"
cat >"$TEST_ROOT/inventory.md" <<'EOF'
## Skills

| Skill | Standalone | Purpose |
| ----- | ---------- | ------- |
| `bzr-first` | Yes | Old header |
EOF
assert_inventory_rejected "superseded Standalone header fails" 3 \
  "expected the Skill | Purpose header" '| Skill | Standalone | Purpose |'
cat >"$TEST_ROOT/inventory.md" <<'EOF'
## Skills

| `bzr-first` | No header |
EOF
assert_inventory_rejected "missing table header fails" 3 \
  "expected the Skill | Purpose header" "| \`bzr-first\` | No header |"
cat >"$TEST_ROOT/inventory.md" <<'EOF'
## Skills

| Skill | Purpose |
| ----- | invalid |
| `bzr-first` | Valid name |
EOF
assert_inventory_rejected "malformed header separator fails" 4 \
  "expected the header separator" '| ----- | invalid |'
printf '%s\n' '## Skills' '' 'No table.' >"$TEST_ROOT/inventory.md"
if diagnostic=$(documented_inventory "$TEST_ROOT/inventory.md" 2>&1 >/dev/null); then
  _fail "missing Skills table fails" "an empty inventory was accepted"
else
  assert_eq "missing Skills table fails" "README has no Skills table data rows" "$diagnostic"
fi

# Invoke Rust synchronously while POSIX holds its first reservation.
root="$TEST_ROOT/contention"
mkdir -p "$root/tools" "$root/.agents/skills" "$root/.claude/skills"
cat >"$root/tools/mkdir" <<'STUB'
#!/bin/sh
set -eu
project=$BZR_SKILL_DEST_ROOT
if [ "$1" = "$project/.claude/skills/.bzr-skill.lock" ]; then
  rc=0
  "$BZR_BIN" skills install --agent standard --project "$project" >"$project/log" 2>&1 || rc=$?
  printf '%s\n' "$rc" >"$project/status"
fi
exec "$REAL_MKDIR" "$@"
STUB
chmod +x "$root/tools/mkdir"
REAL_MKDIR=$(command -v mkdir) PATH="$root/tools:$PATH" BZR_SKILL_DEST_ROOT="$root" \
  "$INSTALL_SH" --agent all --uninstall
assert_eq "binary refuses live POSIX lock" 10 "$(cat "$root/status")"
assert_contains "binary names destination lock" "$(cat "$root/log")" "destination lock"
assert_no_path "POSIX releases first lock" "$root/.agents/skills/.bzr-skill.lock"
assert_no_path "POSIX releases second lock" "$root/.claude/skills/.bzr-skill.lock"

installers="rust posix"
if command -v pwsh >/dev/null 2>&1; then
  installers="$installers powershell"
else
  printf 'skip: pwsh unavailable; exercising BOM+CRLF sentinel separately\n'
fi

for producer in $installers; do
  for consumer in $installers; do
    pair="$producer-to-$consumer"
    root="$TEST_ROOT/$pair with spaces"
    target="$root/.agents/skills/bzr-reference"
    mkdir "$root"
    install_with "$producer" "$root" >/dev/null
    assert_documented_inventory "$producer" "$root"
    printf 'obsolete bytes\n' >"$target/obsolete.txt"
    printf 'stale command reference\n' >"$target/reference/commands.md"
    install_with "$consumer" "$root" >/dev/null
    assert_no_path "$pair removed stale files" "$target/obsolete.txt"
    for relative in SKILL.md reference/commands.md reference/commands.yml; do
      if cmp -s "$HERE/../../content/skills/bzr-reference/$relative" "$target/$relative"; then
        _pass "$pair installed canonical $relative"
      else
        _fail "$pair installed canonical $relative" "Content differed at $target/$relative"
      fi
    done
    assert_contains "$pair sentinel manager" "$(cat "$target/$SENTINEL")" "managed-by: bzr-skill"
    assert_contains "$pair sentinel version" "$(cat "$target/$SENTINEL")" "source-version:"
    assert_contains "$pair sentinel commit" "$(cat "$target/$SENTINEL")" "source-commit:"
  done
done

# Windows PowerShell 5.1 writes a BOM and CRLF, even when pwsh 7 is absent.
printf '%b%b%b%b' \
  '\357\273\277managed-by: bzr-skill\r\n' \
  'installed-skill: bzr-reference\r\n' \
  'source-version: fixture\r\n' \
  'source-commit: fixture\r\n' \
  >"$root/.agents/skills/bzr-reference/$SENTINEL"
"$BZR_BIN" skills install --agent standard --project "$root" >/dev/null
assert_contains "binary replaced BOM+CRLF sentinel" "$(cat "$target/$SENTINEL")" "source-version:"
assert_not_contains "binary refreshed BOM+CRLF sentinel" "$(cat "$target/$SENTINEL")" "fixture"
report "installer-cli-compat-test"

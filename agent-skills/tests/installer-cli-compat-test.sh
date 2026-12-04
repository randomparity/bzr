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

documented_inventory() {
  awk -F '|' -v installer="$1" '
    {
      gsub(/^[[:blank:]]+|[[:blank:]]+$/, "", $2)
      gsub(/^[[:blank:]]+|[[:blank:]]+$/, "", $3)
    }
    $2 ~ /^`bzr-[a-z0-9-]+`$/ && (installer == "rust" || $3 == "Yes") {
      print substr($2, 2, length($2) - 2)
    }
  ' "$2"
}

assert_documented_inventory() {
  installer=$1
  destination=$2
  documented=$(documented_inventory "$installer" "$HERE/../README.md")
  expected=$(printf '%s\n' "$documented" | LC_ALL=C sort)
  installed=$(
    for skill in "$destination/.agents/skills/"*; do
      [ -f "$skill/SKILL.md" ] || continue
      printf '%s\n' "${skill##*/}"
    done | LC_ALL=C sort
  )
  assert_eq "$installer fresh install matches the README inventory" "$expected" "$installed"
}

cat >"$TEST_ROOT/inventory.md" <<'EOF'
| Skill | Standalone | Purpose |
| ----- | ---------- | ------- |
|  `bzr-included`   |  Yes   | Included skill |
| `bzr-binary-only` | — | Bundled skill |
EOF
assert_eq "padded Markdown cells preserve standalone membership" "bzr-included" \
  "$(documented_inventory posix "$TEST_ROOT/inventory.md")"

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

#!/bin/sh
# Exercise actual macOS ACL inheritance through each published installer.
set -eu
[ "$(uname -s)" = Darwin ] || exit 0
# shellcheck disable=SC1007
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(mktemp -d)
ROOT=$(cd "$ROOT" && pwd -P)
cleanup() {
  rc=$?
  if [ "$rc" -ne 0 ]; then
    for output in "$ROOT/out" "$ROOT/err"; do
      if [ -f "$output" ]; then cat "$output" >&2; fi
    done
  fi
  chmod -RN "$ROOT"
  rm -r "$ROOT"
  exit "$rc"
}
trap cleanup EXIT
PATH="$(dirname "$BZR_BIN"):$PATH"
export PATH
owner=$(id -un)
installers='rust posix'
if command -v pwsh >/dev/null; then installers="$installers powershell"; fi

install() {
  case "$1" in
  rust) "$BZR_BIN" skills install --agent standard --project "$2" ;;
  posix) BZR_SKILL_DEST_ROOT="$2" sh "$HERE/../install.sh" --agent standard ;;
  powershell) BZR_SKILL_DEST_ROOT="$2" pwsh -NoProfile -File "$HERE/../install.ps1" -Agent standard ;;
  esac
}

# Synthetic ACL text isolates read-only, mutation and malformed parsing outcomes.
check_entries() {
  rights=$1
  expected=$2
  cat "$HERE/../../src/skills/macos_staging.js" >"$ROOT/probe.js"
  printf '\nfunction run() { checkEntries(["!#acl 1", "group:fixture:20:allow,file_inherit:%s"], "501"); }\n' \
    "$rights" >>"$ROOT/probe.js"
  if /usr/bin/osascript -l JavaScript "$ROOT/probe.js" >"$ROOT/out" 2>"$ROOT/err"; then
    [ "$expected" = safe ]
  else
    [ "$expected" = warning ]
  fi
}
check_entries "" safe
check_entries read,readattr,readextattr,readsecurity safe
check_entries read,synchronize safe
check_entries write,synchronize warning
for right in write append delete delete_child writeattr writeextattr writesecurity chown; do
  check_entries "$right" warning
done
check_entries unknown_right warning

# Writable disposable images prove successful installation with ownership ignored.
mkdir -p "$ROOT/empty-project/.agents/skills"
hdiutil create -quiet -size 32m -format UDRW -fs HFS+ -volname BzrPolicyTest \
  -srcfolder "$ROOT/empty-project" "$ROOT/policy.dmg"
check_volume() (
  owners=$1
  mountpoint=$(mktemp -d)
  if ! hdiutil attach -quiet -nobrowse -owners "$owners" \
    -mountpoint "$mountpoint" "$ROOT/policy.dmg"; then
    rmdir "$mountpoint"
    exit 1
  fi
  trap 'hdiutil detach -quiet "$mountpoint" && rmdir "$mountpoint"' EXIT
  for installer in $installers; do
    if ! install "$installer" "$mountpoint" >"$ROOT/out" 2>"$ROOT/err"; then
      cat "$ROOT/err" >&2
      exit 1
    fi
    check_install "$mountpoint/.agents/skills" "$owners"
  done
)

check_install() {
  cmp "$HERE/../../content/skills/bzr-reference/SKILL.md" "$1/bzr-reference/SKILL.md"
  grep -Fq 'bzr-reference' "$ROOT/out"
  if [ "$2" = off ]; then
    [ "$(grep -c 'warning: other principals can modify skills installed at' "$ROOT/err")" -eq 1 ]
    [ "$(wc -l <"$ROOT/err" | tr -d ' ')" -eq 1 ]
  else
    [ ! -s "$ROOT/err" ]
  fi
}
check_volume on
check_volume off
echo "ok - macOS volume ownership controls"

for installer in $installers; do
  for policy in ordinary owner deny local readonly shared; do
    root="$ROOT/$installer $policy"
    dest="$root/.agents/skills"
    mkdir -p "$dest"
    case "$policy" in
    owner) chmod +a "$owner allow write,file_inherit,directory_inherit" "$dest" ;;
    deny) chmod +a 'everyone deny chown,file_inherit' "$dest" ;;
    local) chmod +a 'everyone allow list' "$dest" ;;
    readonly) chmod +a 'everyone allow read,file_inherit,directory_inherit' "$dest" ;;
    shared) chmod +a 'everyone allow write,file_inherit,directory_inherit' "$dest" ;;
    esac
    install "$installer" "$root" >"$ROOT/out" 2>"$ROOT/err"
    if [ "$policy" = shared ]; then
      check_install "$dest" off
    else
      check_install "$dest" on
    fi
    echo "ok - $installer macOS $policy ACL"
  done
done

# Copies of the standalone entry points exercise their degraded-check paths.
mkdir -p "$ROOT/fault/agent-skills"
ln -s "$HERE/../../content" "$ROOT/fault/content"
for fault in execution parse; do
  case "$fault" in
  execution) replacement='s|/usr/bin/osascript|/nonexistent/bzr-fixture-osascript|g' ;;
  parse) replacement='s|!#acl 1|!#acl fixture|g' ;;
  esac
  for extension in sh ps1; do
    sed "$replacement" "$HERE/../install.$extension" >"$ROOT/fault/agent-skills/install.$extension"
  done
  for installer in $installers; do
    [ "$installer" != rust ] || continue
    root="$ROOT/$installer-$fault"
    dest="$root/.agents/skills"
    mkdir -p "$dest"
    chmod +a 'everyone allow read,file_inherit,directory_inherit' "$dest"
    case "$installer" in
    posix) BZR_SKILL_DEST_ROOT="$root" sh "$ROOT/fault/agent-skills/install.sh" --agent standard \
      >"$ROOT/out" 2>"$ROOT/err" ;;
    powershell) BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile \
      -File "$ROOT/fault/agent-skills/install.ps1" -Agent standard >"$ROOT/out" 2>"$ROOT/err" ;;
    esac
    check_install "$dest" off
    echo "ok - $installer macOS $fault failure warns"
  done
done

# JXA uses its own stdin stream without consuming the caller's input.
if command -v pwsh >/dev/null; then
  printf 'caller stdin remains available\n' >"$ROOT/caller-input"
  cat >"$ROOT/native-mode.ps1" <<'POWERSHELL'
$PSNativeCommandArgumentPassing = $env:BZR_TEST_NATIVE_MODE
& $env:BZR_TEST_INSTALLER -Agent standard
[IO.File]::WriteAllText($env:BZR_TEST_STDIN_OUT, [Console]::In.ReadToEnd())
POWERSHELL
  for mode in Standard Legacy; do
    root="$ROOT/PowerShell Ω $mode"
    BZR_TEST_NATIVE_MODE="$mode" BZR_TEST_INSTALLER="$HERE/../install.ps1" \
      BZR_TEST_STDIN_OUT="$ROOT/caller-output" BZR_SKILL_DEST_ROOT="$root" \
      pwsh -NoProfile -File "$ROOT/native-mode.ps1" \
      <"$ROOT/caller-input" >"$ROOT/out" 2>"$ROOT/err"
    check_install "$root/.agents/skills" on
    cmp "$ROOT/caller-input" "$ROOT/caller-output"
    echo "ok - PowerShell macOS $mode preserves caller stdin"
  done
fi

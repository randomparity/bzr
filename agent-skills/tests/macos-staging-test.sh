#!/bin/sh
# Exercise actual macOS ACL inheritance through each published installer.
set -eu
[ "$(uname -s)" = Darwin ] || exit 0
# shellcheck disable=SC1007
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(mktemp -d)
ROOT=$(cd "$ROOT" && pwd -P)
trap 'chmod -RN "$ROOT"; rm -r "$ROOT"' EXIT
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

for installer in $installers; do
  for policy in ordinary owner deny local shared; do
    root="$ROOT/$installer $policy"
    dest="$root/.agents/skills"
    target="$dest/bzr-reference"
    mkdir -p "$dest"
    case "$policy" in
    owner) chmod +a "$owner allow read,file_inherit,directory_inherit" "$dest" ;;
    deny) chmod +a 'everyone deny chown,file_inherit' "$dest" ;;
    local) chmod +a 'everyone allow list' "$dest" ;;
    shared) chmod +a 'everyone allow read,file_inherit,directory_inherit' "$dest" ;;
    esac
    if [ "$policy" = shared ]; then
      mkdir "$target"
      printf '%s\n' 'managed-by: bzr-skill' 'installed-skill: bzr-reference' \
        'source-version: fixture' 'source-commit: fixture' >"$target/.bzr-skill-managed"
      printf '%s\n' 'original bytes' >"$target/keep"
      if install "$installer" "$root" >"$ROOT/out" 2>"$ROOT/err"; then
        echo "$installer accepted an exposed stage" >&2
        exit 1
      fi
      grep -Fq "cannot stage privately in '$dest'" "$ROOT/err"
      grep -Fq 'private destination or adjust its inheritable ACL' "$ROOT/err"
      [ "$(cat "$target/keep")" = 'original bytes' ]
      [ -z "$(find "$dest" -name '.bzr-skill.*' -print)" ]
      [ ! -e "$dest/bzr-setup" ]
    else
      install "$installer" "$root" >"$ROOT/out"
      cmp "$HERE/../../content/skills/bzr-reference/SKILL.md" "$target/SKILL.md"
    fi
    echo "ok - $installer macOS $policy ACL"
  done
done

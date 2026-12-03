#!/bin/sh
# Exercise the Linux reservation metadata boundary with ordinary private temp directories.
set -eu
[ "$(uname -s)" = Linux ] || exit 0
HERE=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
root=$(mktemp -d)
trap 'rm -r "$root"' EXIT
mkdir "$root/bin"
REAL_STAT=$(command -v stat)
REAL_ID=$(command -v id)
export REAL_STAT REAL_ID
cat >"$root/bin/stat" <<'STUB'
#!/bin/sh
if [ "$1" = -c ] && [ "$2" = '%u:%a:%A' ]; then
  case "$CONTROL" in
  setgid) echo "$(id -u):2700:drwx--S---"; exit 0 ;;
  zero) echo "$(id -u):0:d---------"; exit 0 ;;
  foreign)
    other=0
    if [ "$(id -u)" = 0 ]; then other=1; fi
    echo "$other:700:drwx------"; exit 0 ;;
  shared) echo "$(id -u):750:drwxr-x---"; exit 0 ;;
  file) echo "$(id -u):700:-rwx------"; exit 0 ;;
  failure) exit 1 ;;
  cleanup) printf '%s\n' 'fixture' >"$4/keep"; exit 1 ;;
  esac
fi
exec "$REAL_STAT" "$@"
STUB
cat >"$root/bin/id" <<'STUB'
#!/bin/sh
if [ "$CONTROL" = id_failure ]; then exit 1; fi
exec "$REAL_ID" "$@"
STUB
chmod 700 "$root/bin/stat" "$root/bin/id"
PATH="$root/bin:$PATH"
export PATH
installers=posix
if command -v pwsh >/dev/null; then installers="$installers powershell"; fi
for installer in $installers; do
  for CONTROL in ordinary setgid zero foreign shared file failure id_failure cleanup; do
    BZR_SKILL_DEST_ROOT="$root/$installer-$CONTROL"
    export CONTROL BZR_SKILL_DEST_ROOT
    dest="$BZR_SKILL_DEST_ROOT/.agents/skills"
    if [ "$installer" = posix ]; then
      set -- sh "$HERE/../install.sh" --agent standard
    else
      set -- pwsh -NoProfile -File "$HERE/../install.ps1" -Agent standard
    fi
    expected=refuse
    case "$CONTROL" in ordinary | setgid | zero) expected=install ;; esac
    if "$@" >"$root/out" 2>"$root/err"; then
      if [ "$expected" != install ]; then
        echo "$installer accepted $CONTROL" >&2
        exit 1
      fi
      cmp "$HERE/../../content/skills/bzr-reference/SKILL.md" "$dest/bzr-reference/SKILL.md"
    else
      if [ "$expected" = install ]; then
        cat "$root/err" >&2
        exit 1
      fi
      grep -Fq "cannot verify private reservation '$dest/" "$root/err"
      grep -Fq 'select a destination supporting private user-owned directories' "$root/err"
      if [ "$CONTROL" = cleanup ]; then
        grep -Fq 'cannot remove empty reservation' "$root/err"
        for keep in "$dest"/.bzr-skill.*/keep; do
          [ "$(cat "$keep")" = fixture ]
        done
        [ ! -e "$dest/bzr-reference" ]
      else
        [ -z "$(ls -A "$dest")" ]
      fi
    fi
    echo "ok - $installer Linux $CONTROL reservation"
  done
done

#!/bin/sh
set -eu

SKILL_ROOT=$(CDPATH='' cd -- "$1" && pwd -P)
VALIDATOR=$SKILL_ROOT/scripts/validate-json.sh
work=$(mktemp -d "${TMPDIR:-/tmp}/weekly-exits.XXXXXXXX")
trap 'rm -r -- "$work"' EXIT
stage=$work/.staging/run
mkdir -p "$stage" "$work/bin"
snapshot=$stage/snapshot.json
printf '%s\n' '{}' >"$snapshot"
printf '%s\n' '{"bugs":{"7":{"comments":[]}}}' >"$work/prohibited.json"

sed -n '/^validate_snapshot_file() {$/,/^}$/p' "$SKILL_ROOT/SKILL.md" >"$work/recipe.sh"
# shellcheck source=/dev/null
. "$work/recipe.sh"

failures=0
check_exit() {
  expected=$1
  shift
  actual=0
  "$@" || actual=$?
  if [ "$actual" -ne "$expected" ]; then
    printf '%s: expected %s, got %s\n' "$*" "$expected" "$actual" >&2
    failures=1
  fi
}

check_exit 0 validate_snapshot_file "$snapshot"
check_exit 2 validate_snapshot_file "$work/prohibited.json"
check_exit 3 validate_snapshot_file "$work/missing.json"

# Link the interpreter itself so Python launchers need no tools from the original PATH.
python=$(python3 -I -S -c 'import sys; print(sys.executable)')
ln -s "$python" "$work/bin/python3"
for tool in sh mkdir dirname find grep; do
  tool_path=$(command -v "$tool")
  case "$tool_path" in
  /*) ;;
  *) tool_path=$PWD/$tool_path ;;
  esac
  ln -s "$tool_path" "$work/bin/$tool"
done
env PATH="$work/bin" sh "$VALIDATOR" "$snapshot"
for scenario in absent failing; do
  if [ "$scenario" = failing ]; then
    printf '%s\n' '#!/bin/sh' 'exit 9' >"$work/bin/jq"
    chmod +x "$work/bin/jq"
  fi
  check_exit 4 env PATH="$work/bin" sh "$SKILL_ROOT/scripts/publish-run.sh" "$work" run "$stage" \
    2>"$work/publish.err"
  grep -Fxq 'publish-run: validation unavailable' "$work/publish.err" || {
    cat "$work/publish.err" >&2
    failures=1
  }
  [ -f "$snapshot" ] && [ ! -e "$work/runs/run" ] || exit 1
done

# Called by the function extracted from SKILL.md.
# shellcheck disable=SC2329
jq() {
  if [ "$1" = --stream ]; then return "$stream_exit"; fi
  command jq "$@"
}
for stream_exit in 2 3 4 5 127; do
  case "$stream_exit" in
  2) check_exit 3 validate_snapshot_file "$snapshot" ;;
  4 | 5) check_exit 2 validate_snapshot_file "$snapshot" ;;
  *) check_exit 4 validate_snapshot_file "$snapshot" ;;
  esac
done
exit "$failures"

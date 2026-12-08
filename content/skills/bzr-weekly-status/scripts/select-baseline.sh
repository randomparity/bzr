#!/bin/sh
set -eu

trap 'exit 3' PIPE
dimensions=
report_skipped() {
  [ -n "$dimensions" ] || return 0
  printf 'select-baseline: incompatible-history: %s\n' "$dimensions" >&2 || exit 3
  dimensions=
}

fail() {
  code=$1
  category=$2
  reason=$3
  report_skipped
  printf 'select-baseline: %s: %s\n' "$category" "$reason" >&2 || exit 3
  exit "$code"
}

[ "$#" -eq 3 ] || fail 2 invalid-input arguments
[ -n "$1" ] && [ -n "$2" ] || fail 2 invalid-input paths
current=$1
runs=$2
case "$current" in /*) ;; *) current=./$current ;; esac
case "$runs" in /*) ;; *) runs=./$runs ;; esac
while [ "$runs" != / ] && [ "$runs" != // ] && [ "${runs%/}" != "$runs" ]; do
  runs=${runs%/}
done
required_fields=$3
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P) ||
  fail 4 validation-unavailable script-directory
validator=$script_dir/validate-json.sh
[ -f "$validator" ] && [ -r "$validator" ] || fail 4 validation-unavailable validator
command -v jq >/dev/null 2>&1 || fail 4 validation-unavailable jq
# Pin owned includes to this directory so a caller's working directory cannot supply them.
contract="include \"report-contract\" {search: $(jq -n --arg dir "$script_dir" '$dir')};" ||
  fail 4 validation-unavailable module
jq -n "$contract true" >/dev/null 2>&1 || fail 4 validation-unavailable module

jq -en --argjson required "$required_fields" "$contract"'
  $required | field_set
' >/dev/null 2>&1 || fail 2 invalid-input required-fields

validate_bytes() {
  status=0
  sh "$validator" "$1" >/dev/null 2>&1 || status=$?
  case "$status" in
  0) ;;
  2) fail 2 invalid-input "$2" ;;
  3) fail 3 io-error "$2" ;;
  *) fail 4 validation-unavailable "$2" ;;
  esac
  status=0
  jq --stream -en "$contract"'
    reduce inputs as $event (true; . and ($event | permitted_stream_keys))
  ' -- "$1" >/dev/null 2>&1 || status=$?
  case "$status" in
  0) ;;
  2) fail 3 io-error "$2" ;;
  1 | 4 | 5) fail 2 invalid-input "$2" ;;
  *) fail 4 validation-unavailable "$2" ;;
  esac
}

# The byte gate precedes every structured reader; native jq errors retain their mapping.
validate_current() {
  status=0
  validate_bytes "$current" current
  jq -se --argjson required "$required_fields" "$contract"'
    one_document(.) | require_snapshot(.) | require_fields(.; $required) | true
  ' -- "$current" >/dev/null 2>&1 || status=$?
  case "$status" in
  0) ;;
  2) fail 3 io-error current-read ;;
  4 | 5) fail 2 invalid-input current-or-required ;;
  *) fail 4 validation-unavailable current ;;
  esac
}

# Preserve errno before applying the existing missing-entry and dangling-link policy.
lookup_path() {
  python3 -I -S - "$1" "$2" >/dev/null 2>&1 <<'PYTHON' || return $?
import os
import stat
import sys

try:
    metadata = os.stat(sys.argv[1])
except FileNotFoundError:
    status = 11
except NotADirectoryError:
    status = 12
except OSError:
    status = 13
else:
    expected = stat.S_ISDIR if sys.argv[2] == "directory" else stat.S_ISREG
    status = 0 if expected(metadata.st_mode) else 12
sys.exit(status)
PYTHON
}

lookup_status=0
lookup_path "$current" file || lookup_status=$?
case "$lookup_status" in
0 | 11) ;;
12) fail 2 invalid-input current-file ;;
13) fail 3 io-error current-lookup ;;
*) fail 4 validation-unavailable current-lookup ;;
esac

ancestor=$(dirname -- "$current")
while [ ! -e "$ancestor" ]; do
  [ ! -L "$ancestor" ] || fail 3 io-error current-parent
  ancestor=$(dirname -- "$ancestor")
done
[ -d "$ancestor" ] && [ -x "$ancestor" ] || fail 3 io-error current-parent
if [ ! -f "$current" ]; then
  [ ! -L "$current" ] || [ -e "$current" ] || fail 3 io-error current-target
  fail 2 invalid-input current-file
fi
[ -r "$current" ] || fail 3 io-error current-read
validate_current

lookup_status=0
lookup_path "$runs" directory || lookup_status=$?
case "$lookup_status" in
0 | 11) ;;
12) fail 2 invalid-input runs-directory ;;
13) fail 3 io-error runs-lookup ;;
*) fail 4 validation-unavailable runs-lookup ;;
esac

# A missing root is absence only when all existing ancestors are searchable.
ancestor=$runs
while [ ! -e "$ancestor" ]; do
  [ ! -L "$ancestor" ] || fail 3 io-error runs-link
  parent=$(dirname -- "$ancestor")
  [ "$parent" != "$ancestor" ] || fail 3 io-error runs-parent
  ancestor=$parent
done
[ -d "$ancestor" ] || fail 2 invalid-input runs-directory
[ -x "$ancestor" ] || fail 3 io-error runs-search
[ -e "$runs" ] || exit 1
[ -r "$runs" ] || fail 3 io-error runs-read
ls -A -- "$runs" >/dev/null 2>&1 || fail 3 io-error runs-read

best_path=
best_key=
skipped='[]'
for directory in "$runs"/* "$runs"/.[!.]* "$runs"/..?*; do
  lookup_status=0
  lookup_path "$directory" directory || lookup_status=$?
  case "$lookup_status" in
  0) ;;
  11)
    [ ! -L "$directory" ] || fail 3 io-error run-target
    continue
    ;;
  12) continue ;;
  13) fail 3 io-error run-lookup ;;
  *) fail 4 validation-unavailable run-lookup ;;
  esac
  [ -x "$directory" ] || fail 3 io-error run-search
  candidate=$directory/snapshot.json
  lookup_status=0
  lookup_path "$candidate" file || lookup_status=$?
  case "$lookup_status" in
  0) ;;
  11)
    [ ! -L "$candidate" ] || fail 3 io-error snapshot-target
    fail 2 invalid-input missing-snapshot
    ;;
  12) fail 2 invalid-input missing-snapshot ;;
  13) fail 3 io-error snapshot-lookup ;;
  *) fail 4 validation-unavailable snapshot-lookup ;;
  esac
  [ "$candidate" -ef "$current" ] && continue
  [ -r "$candidate" ] || fail 3 io-error snapshot-read
  validate_bytes "$candidate" snapshot
  status=0
  result=$(jq -cs --slurpfile current "$current" \
    --argjson required "$required_fields" "$contract"'
      one_document(.) |
      (if unsupported_version then . else require_snapshot(.) end) as $old |
      {bad:incompatibilities($old; $current[0]; $required), created_at:$old.created_at}
    ' -- "$candidate" 2>/dev/null) || status=$?
  case "$status" in
  0) ;;
  2) fail 3 io-error snapshot-read ;;
  4 | 5) fail 2 invalid-input snapshot ;;
  *) fail 4 validation-unavailable snapshot ;;
  esac
  bad=$(printf '%s\n' "$result" | jq -c '.bad') || fail 4 validation-unavailable result
  if [ "$bad" != '[]' ]; then
    updated=$(jq -nc --argjson old "$skipped" --argjson new "$bad" \
      '$old + $new | unique | sort') || fail 4 validation-unavailable result
    joined=$(printf '%s\n' "$updated" | jq -r 'join(",")') ||
      fail 4 validation-unavailable result
    skipped=$updated
    dimensions=$joined
    continue
  fi
  created_at=$(printf '%s\n' "$result" | jq -r '.created_at') ||
    fail 4 validation-unavailable result
  key=$created_at/${directory##*/}
  newer=$(jq -nr --arg candidate "$key" --arg current "$best_key" '$candidate > $current') ||
    fail 4 validation-unavailable order
  if [ -z "$best_key" ] || [ "$newer" = true ]; then
    best_key=$key
    best_path=$candidate
  fi
done
report_skipped
[ -n "$best_path" ] || exit 1
printf '%s\n' "$best_path" || fail 3 io-error selected-write

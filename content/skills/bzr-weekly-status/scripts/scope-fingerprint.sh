#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P) || exit 4
validator=$script_dir/validate-json.sh
[ -f "$validator" ] && [ -r "$validator" ] || exit 4
umask 077
work=$(mktemp -d "${TMPDIR:-/tmp}/bzr-scope.XXXXXX") || exit 3
trap 'rm -r -- "$work"' EXIT
trap 'exit 3' HUP INT TERM PIPE
cat >"$work/input.json" || exit 3
sh "$validator" "$work/input.json" || exit $?
jq -scSj '
  if length == 1 and (.[0] | type) == "object" then .[0]
  else error("query must contain exactly one definition object") end |
  del(.name, .source_url, .created_at, .updated_at) |
  ["product", "component", "status", "assignee", "creator", "priority", "severity",
   "whiteboard", "target_milestone", "version", "op_sys", "platform", "resolution",
   "qa_contact", "url"] as $sets |
  reduce $sets[] as $key (.; if (.[$key] | type) == "array" then .[$key] |= sort else . end) |
  if (.raw_params | type) == "array" then .raw_params |= sort_by(.[0], .[1]) else . end
' -- "$work/input.json" >"$work/canonical.json" || exit $?
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum <"$work/canonical.json" >"$work/hash" || exit $?
elif command -v shasum >/dev/null 2>&1; then
  shasum -a 256 <"$work/canonical.json" >"$work/hash" || exit $?
else
  exit 4
fi
read -r digest _suffix <"$work/hash" || exit 4
case "$digest" in
'' | *[!0123456789abcdef]*) exit 4 ;;
esac
[ "${#digest}" -eq 64 ] || exit 4
printf '%s\n' "$digest" || exit 3

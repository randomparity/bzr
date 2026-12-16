#!/bin/sh
set -eu

root=$1
run_id=$2
staging=$3

case "$run_id" in
'' | *[!A-Za-z0-9._-]*)
  echo "publish-run: invalid run id" >&2
  exit 2
  ;;
esac
mkdir -p "$root/.staging" "$root/runs"
root=$(CDPATH='' cd -- "$root" && pwd -P)
[ -d "$staging" ] || {
  echo "publish-run: staging directory not found" >&2
  exit 2
}
staging=$(CDPATH='' cd -- "$staging" && pwd -P)
[ "$(dirname "$staging")" = "$root/.staging" ] || {
  echo "publish-run: staging must be below $root/.staging" >&2
  exit 2
}
[ -f "$staging/snapshot.json" ] || {
  echo "publish-run: snapshot.json not found" >&2
  exit 2
}
if find "$staging" -type l -print -quit | grep -q .; then
  echo "publish-run: staging directory must not contain symlinks" >&2
  exit 2
fi
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
validator=$script_dir/validate-json.sh
[ -f "$validator" ] && [ -r "$validator" ] || exit 4
sh "$validator" "$staging/snapshot.json" || exit $?
# Pin owned includes to this directory so a caller's working directory cannot supply them.
if ! command -v jq >/dev/null 2>&1 ||
  ! contract="include \"report-contract\" {search: $(jq -n --arg dir "$script_dir" '$dir')};" ||
  ! jq -n "$contract true" >/dev/null 2>&1; then
  echo "publish-run: validation unavailable" >&2
  exit 4
fi
if ! jq --stream -en "$contract"'
  reduce inputs as $event (true; . and ($event | permitted_stream_keys))
' -- "$staging/snapshot.json" >/dev/null; then
  printf 'publish-run: snapshot.json contains prohibited keys\n' >&2
  exit 2
fi
if ! jq -se "$contract"' one_document(.) | require_snapshot(.)' \
  "$staging/snapshot.json" >/dev/null; then
  echo "publish-run: snapshot.json does not match snapshot-v1.schema.json" >&2
  exit 2
fi

final="$root/runs/$run_id"
[ ! -e "$final" ] || {
  echo "publish-run: run already exists: $run_id" >&2
  exit 2
}
chmod -R go-rwx "$staging"
mv "$staging" "$final"

tmp_link="$root/.latest.$run_id.$$"
trap 'rm -f "$tmp_link"' EXIT HUP INT TERM
[ ! -d "$root/latest" ] || [ -L "$root/latest" ] || {
  echo "publish-run: latest is a directory; new run retained: $final" >&2
  exit 2
}

if ! ln -s "runs/$run_id" "$tmp_link" ||
  ! { mv -fh "$tmp_link" "$root/latest" 2>/dev/null ||
    mv -fT "$tmp_link" "$root/latest"; } ||
  [ ! -L "$root/latest" ] ||
  [ "$(readlink "$root/latest")" != "runs/$run_id" ]; then
  if [ -d "$root/latest" ] && [ ! -L "$root/latest" ]; then
    rm -f "$root/latest/${tmp_link##*/}"
  fi
  echo "publish-run: could not update latest; new run retained: $final" >&2
  exit 2
fi
trap - EXIT HUP INT TERM
printf '%s\n' "$final"

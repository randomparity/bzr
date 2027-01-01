#!/usr/bin/env bash
# Run the bug update recipes from the skills and the CLI guide against a stub bzr that lets
# another person edit a bug between the reads. A recipe must never write a decision made
# before that edit.
# Usage: collision-recipe-test.sh [ROOT]   (ROOT holds content/skills and docs/bzr-cli.md)
# Env: RECIPE_SHELL selects the shell that runs the recipes (default: bash).
set -euo pipefail
umask 022

HERE=$(cd -- "$(dirname -- "$0")" && pwd -P)
ROOT=$(cd -- "${1:-$HERE/../..}" && pwd -P)
RECIPE_SHELL=${RECIPE_SHELL:-bash}
TRIAGE=$ROOT/content/skills/bzr-triage-bug/SKILL.md
BULK=$ROOT/content/skills/bzr-bulk-triage/SKILL.md
RELEASE=$ROOT/content/skills/bzr-release-tracking/SKILL.md
GUIDE=$ROOT/docs/bzr-cli.md
WORK=$(mktemp -d "${TMPDIR:-/tmp}/collision-recipes.XXXXXXXX")
trap 'rm -r -- "$WORK"' EXIT
mkdir "$WORK/bin"

# Files in $STUB steer the stub: ids, edit-<id> (edit after the next read), unreadable-<id>,
# refuse-<id>, moved-<id> (left the product and milestone after the list), status-<id>. It records
# dry runs in "previews", applied writes in "writes" (IDs) and "applied" (arguments), and writes
# without a guard in "unguarded".
cat >"$WORK/bin/bzr" <<'SH'
#!/bin/sh
set -eu
[ "$1" != --json ] || shift
command="$1 ${2-}"
id=${3-}
args="$*"
version_of() { cat "$STUB/version-$1" 2>/dev/null || echo 1; }
time_of() { printf '2026-12-25T00:00:%02dZ' "$(version_of "$1")"; }
change() {
  echo $(($(version_of "$1") + 1)) >"$STUB/new-version"
  mv "$STUB/new-version" "$STUB/version-$1"
  echo "$2" >"$STUB/status-$1"
}
fail() {
  jq -n --argjson code "$1" --arg type "$2" --arg time "$(time_of "$id")" \
    '{error: {type: $type, exit_code: $code, last_change_time: $time}}' >&2
  exit "$1"
}
edit() {
  if [ -e "$STUB/edit-$1" ]; then
    rm "$STUB/edit-$1"
    change "$1" IN_PROGRESS
  fi
}
case "$command" in
"bug list" | "bug my" | "query run")
  case "$args" in
  *ndjson*) jq -c '{id: ., status: "NEW"}' "$STUB/ids" ;;
  esac
  ;;
"bug view")
  [ ! -e "$STUB/unreadable-$id" ] || fail 4 api
  product=Foo milestone=9.0
  [ ! -e "$STUB/moved-$id" ] || product=Bar milestone=9.1
  jq -n --argjson id "$id" --arg time "$(time_of "$id")" \
    --arg status "$(cat "$STUB/status-$id" 2>/dev/null || echo NEW)" \
    --arg product "$product" --arg milestone "$milestone" \
    '{data: {id: $id, status: $status, assigned_to: "a", summary: "s", last_change_time: $time,
      product: $product, target_milestone: $milestone}}'
  edit "$id"
  ;;
"bug history" | "bug links" | "comment list") edit "$id" ;;
"bug update" | "bug resolve" | "bug close" | "bug reopen" | "bug dup")
  guard=absent
  while [ $# -gt 0 ]; do
    case "$1" in
    --dry-run)
      echo "$id" >>"$STUB/previews"
      [ ! -e "$STUB/fail-preview-$id" ] || fail 7 input
      exit 0
      ;;
    bogus) fail 7 input ;;
    --expect-unchanged-since) guard=$2 ;;
    esac
    shift
  done
  if [ -d sweep ]; then
    echo "$id" >>"$STUB/attempts"
    if [ -f "sweep/bug-$id.json" ]; then echo "$id" >>"$STUB/pending"; fi
    case " $args " in
    *" --json "*) ;;
    *) echo "$id" >>"$STUB/no-json" ;;
    esac
  fi
  case "$guard" in
  absent) echo "$args" >>"$STUB/unguarded" ;;
  2026-*Z) [ "$guard" = "$(time_of "$id")" ] || fail 14 collision ;;
  *) fail 7 input ;;
  esac
  [ ! -e "$STUB/refuse-$id" ] || fail 4 api
  change "$id" CHANGED
  echo "$id" >>"$STUB/writes"
  echo "$args" >>"$STUB/applied"
  if [ -d sweep ]; then
    reply=$(cat "$STUB/reply-$id" 2>/dev/null || echo confirmed)
    record='{"id":1,"outcome":"confirmed","receipt":null}'
    case "$reply" in
    interrupted) kill -TERM "$$" ;;
    missing) exit 0 ;;
    malformed) echo '{"data":'; exit 0 ;;
    error | refused | conflict)
      outcome=unknown
      [ "$reply" != refused ] || outcome=failed
      jq -n --arg outcome "$outcome" \
        '{error:{updates:[{id:1,outcome:$outcome,receipt:null}],message:"bulk-private-marker"}}' >&2
      [ "$reply" = conflict ] || exit 5
      ;;
    warning) echo 'warning: bulk-private-marker' >&2 ;;
    esac
    jq -n --argjson id "$id" --arg reply "$reply" --argjson record "$record" '
      {data:{id:$id,updates:[$record + {id:$id}]}} |
      if $reply == "unknown" then .data.updates[0].outcome="unknown"
      elif $reply == "wrong" then .data.updates[0].id=2
      elif $reply == "outer" then .data.id=2
      elif $reply == "duplicate" then .data.updates += [$record]
      elif $reply == "documents" then ., .
      elif $reply == "absent" then del(.data.updates)
      elif $reply == "no-receipt" then del(.data.updates[0].receipt)
      elif $reply == "details" then .data.updates[0].receipt={
        last_change_time:"2026-12-25T00:00:02Z",
        changes:{summary:{added:"$(touch bulk-private-marker)",removed:"old"}}}
      else . end'
  fi
  ls -ld "bug-$id.json" sweep 2>/dev/null | cut -c1-10 >>"$STUB/modes"
  ;;
esac
SH
chmod +x "$WORK/bin/bzr"

failures=0
count=0
# scenario NAME: start with untouched bugs and an empty working directory.
scenario() {
  name=$1
  count=$((count + 1))
  export STUB="$WORK/stub-$count"
  CWD=$WORK/cwd-$count
  mkdir "$STUB" "$CWD"
  printf '1\n2\n3\n4\n5\n' >"$STUB/ids"
  : >"$STUB/attempts"
  : >"$STUB/no-json"
  : >"$STUB/pending"
  : >"$STUB/writes"
  : >"$STUB/unguarded"
  : >"$STUB/previews"
  : >"$STUB/applied"
  : >"$STUB/modes"
  : >"$WORK/output"
}
# expect WHAT ACTUAL EXPECTED
expect() {
  [ "$2" = "$3" ] || {
    printf 'collision-recipe: %s: %s: expected [%s], got [%s]\n' "$name" "$1" "$3" "$2" >&2
    failures=1
  }
}
writes() { tr '\n' ' ' <"$STUB/writes"; }
modes() { sort -u "$STUB/modes"; } # of the saved response or its directory at each write

# blocks FILE REGEX NAME: save the shell blocks that match REGEX, with the bug ID filled in.
blocks() {
  awk -v regex="$2" '
    /^```/ && inside { if (keep && block ~ regex) printf "%s", block; inside = 0; next }
    /^```/ { inside = 1; keep = ($0 ~ /^```(ba|z)?sh$|^```$/); block = ""; next }
    inside { block = block $0 "\n" }
  ' "$1" | sed 's/<[a-z-]*id>/7/g' >"$WORK/$3.sh"
  [ -s "$WORK/$3.sh" ] || {
    printf 'collision-recipe: no block matches [%s] in %s\n' "$2" "$1" >&2
    exit 1
  }
}
# recipe NAME: run saved blocks in a new shell that stops at the first unhandled failure.
# The old bulk recipe took its bug ID from an earlier block; id=2 lets it run and fail here.
recipe() {
  (cd "$CWD" && id=2 PATH="$WORK/bin:$PATH" "$RECIPE_SHELL" -e "$WORK/$1.sh") \
    >"$WORK/output" 2>&1 </dev/null || true
}

blocks "$TRIAGE" 'bzr bug history' triage-read
blocks "$TRIAGE" --expect-unchanged-since triage-write
blocks "$BULK" 'bzr bug view' bulk-read
blocks "$BULK" '"[$]id".*--dry-run' bulk-preview
blocks "$BULK" --expect-unchanged-since bulk-write
blocks "$RELEASE" 'bug view 12345|bug update 12345 --assignee' release-assign
blocks "$GUIDE" 'bug-123|mid-air collision' guide

scenario 'single bug without another edit'
recipe triage-read
recipe triage-write
expect writes "$(writes)" '7 '
expect mode "$(modes)" '-rw-------'
expect 'saved response' "$(find "$CWD" -name 'bug-7.json')" ''

scenario 'single bug with a private comment in the same write'
# Take the replacement as an agent reads it from the file, line breaks included.
change='--status RESOLVED --resolution FIXED'
text=$(cat "$TRIAGE")
write=$(cat "$WORK/triage-write.sh")
span=${text#*"- \`$change --comment"}
[ "$span" != "$text" ] || span='`'
printf '%s\n' "${write%%"$change"*}$change --comment${span%%\`*}${write#*"$change"}" \
  >"$WORK/private-write.sh"
recipe triage-read
recipe private-write
expect 'private guarded writes' \
  "$(grep -c -e '--comment-private .*--expect-unchanged-since 2026-' "$STUB/applied")" 1
expect 'unguarded writes' "$(cat "$STUB/unguarded")" ''

scenario 'single bug edited after the first read'
touch "$STUB/edit-7"
recipe triage-read
recipe triage-write
expect writes "$(writes)" ''
expect message "$(grep -c 'nothing written' "$WORK/output")" 1
expect 'private collision output on disk' "$(find "$CWD" -type f)" ''
expect 'saved response' "$(find "$CWD" -name 'bug-7.json')" ''
recipe triage-write
expect 'writes on a second run' "$(writes)" ''
recipe triage-read
recipe triage-write
expect 'writes after a new read' "$(writes)" '7 '

scenario 'single bug edited after the first read, one shell'
touch "$STUB/edit-7"
cat "$WORK/triage-read.sh" "$WORK/triage-write.sh" "$WORK/triage-write.sh" >"$WORK/one-shell.sh"
recipe one-shell
expect writes "$(writes)" ''

scenario 'bulk'
printf '6\n8\n' >>"$STUB/ids"
touch "$STUB/edit-2" "$STUB/unreadable-3" "$STUB/refuse-4" "$STUB/moved-6"
echo IN_PROGRESS >"$STUB/status-8"
recipe bulk-read
expect 'unread bugs' "$(grep '^unread ' "$WORK/output")" 'unread 3'
recipe bulk-preview
expect previews "$(tr '\n' ' ' <"$STUB/previews")" '1 2 4 5 '
recipe bulk-write
expect writes "$(writes)" '1 5 '
expect mode "$(modes)" 'drwx------'
expect reports "$(grep -E '^(recheck|inspect) ' "$WORK/output" | tr '\n' ' ')" \
  'recheck 2 inspect 4 (exit 4) '
expect 'saved response' "$(find "$CWD" -name 'bug-2.json')" ''
recipe bulk-preview
recipe bulk-write
expect 'collision and refusal held' "$(tr '\n' ' ' <"$STUB/attempts")" '1 2 4 5 '
echo NEW >"$STUB/status-2"
mkdir -p "$CWD/sweep"
"$WORK/bin/bzr" bug view 2 --json >"$CWD/sweep/bug-2.json"
recipe bulk-write
expect 'writes after a new read' "$(writes)" '1 5 2 '
expect 'false reports' "$(grep -c '^recheck ' "$WORK/output")" 0

scenario 'a failed preview stops the whole sweep before writes'
touch "$STUB/fail-preview-2"
recipe bulk-read
cat "$WORK/bulk-preview.sh" "$WORK/bulk-write.sh" >"$WORK/combined.sh"
recipe combined
expect 'stopped at preview error' "$(tr '\n' ' ' <"$STUB/previews")" '1 2 '
expect 'nothing attempted' "$(cat "$STUB/attempts")" ''

scenario 'a selector error stops the whole sweep before writes'
recipe bulk-read
echo '{' >"$CWD/sweep/bug-2.json"
recipe combined
expect 'stopped at selector error' "$(cat "$STUB/previews")" 1
expect 'nothing attempted' "$(cat "$STUB/attempts")" ''

scenario 'each bulk result belongs to its own attempt'
touch "$STUB/edit-2"
echo details >"$STUB/reply-1"
echo missing >"$STUB/reply-5"
recipe bulk-read
recipe bulk-write
expect 'only a collision and missing result retained' \
  "$(find "$CWD/sweep" -name decision.json | wc -l | tr -d ' ')" 2
expect 'private report' "$(grep -c bulk-private-marker "$WORK/output")" 0
expect 'inert text' "$(find "$CWD" -name bulk-private-marker)" ''
expect 'input at invocation' "$(cat "$STUB/pending")" ''
expect 'JSON requested' "$(cat "$STUB/no-json")" ''
recipe bulk-preview
recipe bulk-write
expect 'no repeat attempts' "$(tr '\n' ' ' <"$STUB/attempts")" '1 2 3 4 5 '
expect 'no repeat previews' "$(cat "$STUB/previews")" ''

for reply in confirmed details unknown error refused conflict warning wrong outer duplicate \
  documents missing absent malformed no-receipt interrupted; do
  scenario "bulk $reply"
  echo 1 >"$STUB/ids"
  echo "$reply" >"$STUB/reply-1"
  recipe bulk-read
  cp "$CWD/sweep/bug-1.json" "$STUB/original"
  recipe bulk-preview
  recipe bulk-write
  expect 'no private output' "$(grep -c bulk-private-marker "$WORK/output")" 0
  expect 'input at invocation' "$(cat "$STUB/pending")" ''
  expect 'JSON requested' "$(cat "$STUB/no-json")" ''
  case "$reply" in
  confirmed | details)
    expect 'confirmed cleanup' "$(find "$CWD/sweep" -type f)" ''
    ;;
  *)
    attempts=("$CWD"/sweep/check-1.*)
    attempt=${attempts[0]}
    expect 'retained snapshot' "$(cmp -s "$STUB/original" "$attempt/decision.json" && echo yes)" yes
    expect "private directory" "$(find "$CWD/sweep" -type d -name "check-1.*" -perm 700)" "$attempt"
    case "$reply" in
    error | refused | conflict)
      expect 'error retained' "$(jq -r '.error.message' "$attempt/err")" bulk-private-marker
      ;;
    unknown) expect 'unknown retained' \
      "$(jq -r '.data.updates[0].outcome' "$attempt/out")" unknown ;;
    esac
    ;;
  esac
  recipe bulk-preview
  recipe bulk-write
  expect 'previewed once' "$(cat "$STUB/previews")" 1
  expect 'attempted once' "$(cat "$STUB/attempts")" 1
done

scenario 'wrong saved ID and missing guard'
echo 1 >"$STUB/ids"
recipe bulk-read
mv "$CWD/sweep/bug-1.json" "$CWD/sweep/bug-2.json"
recipe bulk-preview
recipe bulk-write
expect 'wrong view' "$(cat "$STUB/attempts")" ''
expect 'wrong preview' "$(cat "$STUB/previews")" ''
jq 'del(.data.last_change_time)' "$CWD/sweep/bug-2.json" >"$CWD/sweep/bug-1.json"
recipe bulk-write
expect 'missing guard' "$(cat "$STUB/attempts")" ''

scenario 'release close-out'
blocks "$RELEASE" 'target_milestone == ' close-filter
bulk=$(cat "$WORK/bulk-write.sh")
filter=$(cat "$WORK/close-filter.sh")
# The skill replaces the jq program of the bulk loop, which is the first quoted text.
program=${bulk#*\'}
program=${program%%\'*}
printf '%s\n' "${bulk%%\'*}'$filter'${bulk#*"$program"\'}" >"$WORK/close-write.sh"
touch "$STUB/moved-1" "$STUB/edit-2"
echo CLOSED >"$STUB/status-3"
recipe bulk-read
recipe close-write
expect writes "$(writes)" '4 5 '

scenario 'bulk read while an old sweep exists'
mkdir "$CWD/sweep"
recipe bulk-read
expect 'files' "$(find "$CWD/sweep" -type f | wc -l | tr -d ' ')" 0

for source in release-assign:12345 guide:123; do
  scenario "${source%:*} without another edit"
  recipe "${source%:*}"
  expect writes "$(writes)" "${source#*:} "
  expect mode "$(modes)" '-rw-------'
  expect 'saved response' "$(find "$CWD" -name 'bug-*.json')" ''
  scenario "${source%:*} with another edit"
  touch "$STUB/edit-${source#*:}"
  recipe "${source%:*}"
  expect writes "$(writes)" ''
done

for skill in "$TRIAGE" "$BULK" "$RELEASE"; do
  scenario "each block of $(basename "$(dirname "$skill")")"
  blocks "$skill" 'bzr ' every
  # Without -e, so one failing example does not hide the next.
  (cd "$CWD" && PATH="$WORK/bin:$PATH" "$RECIPE_SHELL" "$WORK/every.sh") \
    >"$WORK/output" 2>&1 </dev/null || true
  expect 'unguarded writes' "$(cat "$STUB/unguarded")" ''
done

[ "$failures" -eq 0 ] || exit 1
printf 'collision-recipe: recipes keep the guard tied to the decision read\n'

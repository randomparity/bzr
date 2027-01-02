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

if [ -n "${BZR_BIN:-}" ]; then
  "$BZR_BIN" skills install --agent standard --project "$WORK" >"$WORK/install.json"
  installed="$WORK/.agents/skills/bzr-bulk-triage/SKILL.md"
  cmp "$BULK" "$installed"
  BULK=$installed
fi

# Files in $STUB steer the stub: ids, edit-<id> (edit after the next read), unreadable-<id>,
# refuse-<id>, moved-<id> (left the product and milestone after the list), status-<id>. It records
# dry runs in "previews", applied writes in "writes" (IDs) and "applied" (arguments), and writes
# without a guard in "unguarded".
cat >"$WORK/bin/bzr" <<'SH'
#!/bin/sh
set -eu
[ "$1" != --json ] || shift
if [ -f "$STUB/calls" ]; then echo request >>"$STUB/calls"; fi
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
  *ndjson*)
    [ ! -f "$STUB/fail-list" ] || exit 1
    jq -c '{id: ., status: "NEW"}' "$STUB/ids" ;;
  esac
  ;;
"bug view")
  [ ! -e "$STUB/unreadable-$id" ] || fail 4 api
  if [ -f "$STUB/no-stamp" ]; then
    echo '{"data":{"id":1,"product":"Foo","status":"NEW"}}'
    exit 0
  fi
  product=Foo milestone=9.0
  [ ! -e "$STUB/moved-$id" ] || product=Bar milestone=9.1
  jq -n --argjson id "$id" --arg time "$(time_of "$id")" \
    --arg status "$(cat "$STUB/status-$id" 2>/dev/null || echo NEW)" \
    --arg product "$product" --arg milestone "$milestone" \
    '{data: {id: $id, status: $status, assigned_to: "private-assignee",
      summary: "private-summary", last_change_time: $time,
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
  bulk_read="" bulk_preview=""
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

# Execute preparing blocks in fresh shells. Only their successful stdout can
# supply the next stage. Keep terminal output separate from the handoff.
bulk() {
  local stage=$1
  case $stage in
  read) bulk_read="" bulk_preview="" ;;
  preview | close-preview) bulk_preview= ;;
  esac
  result=0
  (cd "$CWD" && export bulk_read bulk_preview &&
    PATH="$WORK/bin:$PATH" "$RECIPE_SHELL" -euo pipefail "$WORK/bulk-$stage.sh") \
    >"$WORK/value" 2>"$WORK/output" </dev/null || result=$?
  case $stage in
  read) if [ "$result" = 0 ]; then bulk_read=$(cat "$WORK/value"); fi ;;
  preview | close-preview) if [ "$result" = 0 ]; then bulk_preview=$(cat "$WORK/value"); fi ;;
  all) ;;
  *) cat "$WORK/value" >>"$WORK/output" ;;
  esac
}

# Fail a single tool only during preparation of an actual update.
for tool in mktemp mv jq; do
  real=$(command -v "$tool")
  cat >"$WORK/bin/$tool" <<SH
#!/bin/sh
case "\$*" in
*select*Foo*)
  if [ -f "\$STUB/calls" ]; then echo select >>"\$STUB/calls"; fi
  [ ! -f "\$STUB/fail-selector" ] || exit 1 ;;
*sweep/check-*) [ ! -f "\$STUB/fail-$tool" ] || exit 1 ;;
esac
exec "$real" "\$@"
SH
  chmod +x "$WORK/bin/$tool"
done

cat "$WORK/bulk-read.sh" "$WORK/bulk-preview.sh" "$WORK/bulk-write.sh" >"$WORK/bulk-all.sh"

for mode in read all; do
  scenario "$mode private read progress"
  printf '1\n2\n' >"$STUB/ids"
  echo IN_PROGRESS >"$STUB/status-1"
  bulk "$mode"
  expect success "$result" 0
  expect 'read progress' "$(cat "$WORK/output")" $'Read #1\nRead #2'
  read_dir=$(cat "$CWD/.bzr-bulk-read")
  expect 'read directory' "$(find "$CWD/sweep" -type d -name 'read.*')" "$CWD/$read_dir"
  expected=$read_dir
  if [ "$mode" = all ]; then
    preview=$(find "$CWD/$read_dir" -type d -name 'preview.*')
    expected+=$'\n'"${preview#"$CWD/"}"
    expect previews "$(cat "$STUB/previews")" 2
    expect writes "$(writes)" '2 '
  fi
  expect handoff "$(cat "$WORK/value")" "$expected"
  jq -e '.data | .id == 1 and .assigned_to == "private-assignee" and
    .summary == "private-summary" and .status == "IN_PROGRESS" and
    .last_change_time == "2026-12-25T00:00:01Z"' "$CWD/sweep/bug-1.json" >/dev/null
  cmp "$CWD/sweep/bug-1.json" "$CWD/$read_dir/1.json"
done

scenario 'view ID differs from list ID'
echo 2 >"$STUB/ids"
touch "$STUB/no-stamp"
bulk read
expect 'read refused' "$((result != 0))" 1
expect 'no handoff' "$(cat "$WORK/value")" ''
expect 'no progress' "$(cat "$WORK/output")" ''

blocks "$BULK" 'bash -euo pipefail read.sh' bulk-scripts
for mode in all separate scripts; do
  for failure in none existing list view selector preview mktemp mv; do
    scenario "$mode sweep with $failure"
    echo 1 >"$STUB/ids"
    case $failure in
    existing)
      bulk read
      bulk preview
      expect 'seed preview' "$(cat "$STUB/previews")" 1
      : >"$STUB/previews"
      ;;
    list) touch "$STUB/fail-list" ;;
    view) touch "$STUB/unreadable-1" ;;
    selector) touch "$STUB/fail-selector" ;;
    preview) touch "$STUB/fail-preview-1" ;;
    mktemp | mv) touch "$STUB/fail-$failure" ;;
    esac
    if [ "$mode" = scripts ]; then
      for stage in read preview write; do
        cp "$WORK/bulk-$stage.sh" "$CWD/$stage.sh"
      done
      bulk scripts
    elif [ "$mode" = all ]; then
      bulk all
    else
      bulk read
      case $failure in existing | list | view) expect 'read failed' "$((result != 0))" 1 ;; esac
      bulk preview
      case $failure in
      existing | list | view | selector | preview) expect 'preview failed' "$((result != 0))" 1 ;;
      esac
      bulk write
    fi
    if [ "$failure" = none ]; then
      expect success "$result" 0
      expect 'fresh write' "$(writes)" '1 '
    else
      expect 'failure status' "$((result != 0))" 1
      expect 'nothing attempted' "$(cat "$STUB/attempts")" ''
      expect 'no write' "$(writes)" ''
      case $failure in
      existing | list | view | selector) expect 'no preview' "$(cat "$STUB/previews")" '' ;;
      mktemp | mv) expect 'input retained' "$(test -s "$CWD/sweep/bug-1.json" && echo yes)" yes ;;
      esac
    fi
  done
done

# Insert a change between installed stages. Count only calls made after it.
cat >"$WORK/change.sh" <<'SH'
input=sweep/bug-$row.json
case "$damage" in
unchanged) ;;
truncated) : >"$input" ;;
other-id) bzr bug view 9 --json >"$input" ;;
closed) echo CLOSED >"$STUB/status-$row"; bzr bug view "$row" --json >"$input" ;;
missing) mv "$input" sweep/saved ;;
renamed)
  mv "$input" sweep/saved
  mv sweep/saved "sweep/bug-$row.JSON"
  ;;
alias)
  alias_name="sweep/bug-$row.JSON"
  # On a case-insensitive volume this name already denotes the original file.
  [ ! -e "$alias_name" ] || alias_name=sweep/bug-9.JSON
  cp "$input" "$alias_name"
  ;;
extra) bzr bug view 9 --json >sweep/bug-9.json ;;
link) mv "$input" sweep/saved; ln -s saved "$input" ;;
esac
: >"$STUB/calls"
SH

check_stage() {
  local mode=$1 stage=$2
  local script="$WORK/bulk-changed.sh"
  scenario "$mode $stage with $damage at row $row"
  if [ "$row" = 1 ]; then echo 1; else printf '1\n2\n'; fi >"$STUB/ids"
  if [ "$mode" = combined ]; then
    cat "$WORK/bulk-read.sh" >"$script"
    if [ "$stage" = write ]; then cat "$WORK/bulk-preview.sh" >>"$script"; fi
  else
    bulk read
    if [ "$stage" = write ]; then bulk preview; fi
    : >"$script"
  fi
  cat "$WORK/change.sh" "$WORK/bulk-$stage.sh" >>"$script"
  bulk changed
  expect 'reached changed stage' "$(test -f "$STUB/calls" && echo yes)" yes
  if [ "$damage" = unchanged ]; then
    expect 'unchanged succeeds' "$result" 0
    expect 'selected' "$(grep -c '^select$' "$STUB/calls")" "$row"
    expect 'requests' "$(grep -c '^request$' "$STUB/calls")" "$row"
  else
    expect 'stage rejected' "$((result != 0))" 1
    expect 'no selection or request' "$(cat "$STUB/calls")" ''
    expect 'no write' "$(writes)" ''
  fi
}

export row damage
for row in 1 2; do
  for damage in unchanged truncated other-id closed missing extra link renamed alias; do
    for stage in preview write; do
      check_stage combined "$stage"
      check_stage separate "$stage"
    done
  done
done
unset row damage

scenario 'old stage results after a failed restart'
echo 1 >"$STUB/ids"
bulk read
prior_read=$bulk_read
bulk preview
prior_preview=$bulk_preview
bulk read
expect 'restart failed' "$((result != 0))" 1
bulk_read=$prior_read bulk_preview=$prior_preview
bulk write
expect 'stale pair refused' "$((result != 0))" 1
bulk preview
expect 'stale read refused' "$((result != 0))" 1
expect 'nothing attempted' "$(cat "$STUB/attempts")" ''

scenario 'a later preview failure blocks earlier eligible rows'
touch "$STUB/fail-preview-2"
bulk read
bulk preview
expect 'preview stopped' "$(tr '\n' ' ' <"$STUB/previews")" '1 2 '
bulk write
expect 'nothing attempted' "$(cat "$STUB/attempts")" ''

for failure in missing superseded changed inserted after-preview failed-preview mismatched; do
  scenario "invalid handoff: $failure"
  echo 1 >"$STUB/ids"
  bulk read
  case $failure in
  changed) echo ' ' >>"$CWD/sweep/bug-1.json" ;;
  inserted) "$WORK/bin/bzr" bug view 2 --json >"$CWD/sweep/bug-2.json" ;;
  esac
  if [ "$failure" != missing ]; then bulk preview; fi
  case $failure in
  changed | inserted) expect 'preview rejected' "$((result != 0))" 1 ;;
  after-preview) echo ' ' >>"$CWD/sweep/bug-1.json" ;;
  failed-preview | superseded)
    prior=$bulk_preview
    if [ "$failure" = failed-preview ]; then touch "$STUB/fail-preview-1"; fi
    bulk preview
    bulk_preview=$prior
    ;;
  mismatched) bulk_read=sweep ;;
  esac
  bulk write
  expect 'refused' "$((result != 0))" 1
  expect 'nothing attempted' "$(cat "$STUB/attempts")" ''
done

scenario 'bulk'
printf '6\n8\n' >>"$STUB/ids"
touch "$STUB/edit-2" "$STUB/moved-3" "$STUB/refuse-4" "$STUB/moved-6"
echo IN_PROGRESS >"$STUB/status-8"
bulk read
bulk preview
expect previews "$(tr '\n' ' ' <"$STUB/previews")" '1 2 4 5 '
bulk write
expect writes "$(writes)" '1 5 '
expect mode "$(modes)" 'drwx------'
expect reports "$(grep -E '^(recheck|inspect) ' "$WORK/output" | tr '\n' ' ')" \
  'recheck 2 inspect 4 (exit 4) '
expect 'saved response' "$(find "$CWD" -name 'bug-2.json')" ''
bulk preview
bulk write
expect 'collision and refusal held' "$(tr '\n' ' ' <"$STUB/attempts")" '1 2 4 5 '
echo NEW >"$STUB/status-2"
mv "$CWD/sweep" "$CWD/inspected"
echo 2 >"$STUB/ids"
bulk read
bulk preview
bulk write
expect 'writes after a new read' "$(writes)" '1 5 2 '
expect 'false reports' "$(grep -c '^recheck ' "$WORK/output")" 0

scenario 'each bulk result belongs to its own attempt'
touch "$STUB/edit-2"
echo details >"$STUB/reply-1"
echo missing >"$STUB/reply-5"
bulk read
bulk preview
bulk write
expect 'only a collision and missing result retained' \
  "$(find "$CWD/sweep" -name decision.json | wc -l | tr -d ' ')" 2
expect 'private report' "$(grep -c bulk-private-marker "$WORK/output")" 0
expect 'inert text' "$(find "$CWD" -name bulk-private-marker)" ''
expect 'input at invocation' "$(cat "$STUB/pending")" ''
expect 'JSON requested' "$(cat "$STUB/no-json")" ''
bulk preview
bulk write
expect 'no repeat attempts' "$(tr '\n' ' ' <"$STUB/attempts")" '1 2 3 4 5 '
expect 'no repeat previews' "$(tr '\n' ' ' <"$STUB/previews")" '1 2 3 4 5 '

for reply in confirmed details unknown error refused conflict warning wrong outer duplicate \
  documents missing absent malformed no-receipt interrupted; do
  scenario "bulk $reply"
  echo 1 >"$STUB/ids"
  echo "$reply" >"$STUB/reply-1"
  bulk read
  cp "$CWD/sweep/bug-1.json" "$STUB/original"
  bulk preview
  bulk write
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
      expect 'error retained' "$(jq -r '.error.message == "bulk-private-marker"' "$attempt/err")" true
      if [ "$reply" = conflict ]; then
        expect 'both streams retained' "$(jq -r '.data.updates[0] |
          .id == 1 and .outcome == "confirmed"' "$attempt/out")" true
      fi
      ;;
    unknown) expect 'unknown retained' \
      "$(jq -r '.data.updates[0].outcome' "$attempt/out")" unknown ;;
    esac
    ;;
  esac
  bulk write
  expect 'consumed preview' "$((result != 0))" 1
  bulk preview
  bulk write
  expect 'previewed once' "$(cat "$STUB/previews")" 1
  expect 'attempted once' "$(cat "$STUB/attempts")" 1
done

scenario 'wrong saved ID'
echo 1 >"$STUB/ids"
bulk read
mv "$CWD/sweep/bug-1.json" "$CWD/sweep/bug-2.json"
bulk preview
bulk write
expect 'wrong view' "$(cat "$STUB/attempts")" ''
expect 'wrong preview' "$(cat "$STUB/previews")" ''

scenario 'missing guard'
echo 1 >"$STUB/ids"
touch "$STUB/no-stamp"
bulk read
bulk preview
expect 'preview before missing guard' "$(cat "$STUB/previews")" 1
bulk write
expect 'guard failure' "$((result != 0))" 1
expect 'missing guard' "$(cat "$STUB/attempts")" ''

scenario 'release close-out'
blocks "$RELEASE" 'target_milestone == ' close-filter
for step in preview write; do
  bulk=$(cat "$WORK/bulk-$step.sh")
  filter=$(cat "$WORK/close-filter.sh")
  # The skill replaces the jq program of the bulk loop, which is the first quoted text.
  program=${bulk#*\'}
  program=${program%%\'*}
  printf '%s\n' "${bulk%%\'*}'$filter'${bulk#*"$program"\'}" >"$WORK/bulk-close-$step.sh"
done
touch "$STUB/moved-1" "$STUB/edit-2"
echo CLOSED >"$STUB/status-3"
bulk read
bulk close-preview
bulk close-write
expect writes "$(writes)" '4 5 '

scenario 'unreadable after an eligible view'
touch "$STUB/unreadable-2"
bulk read
expect 'incomplete read' "$((result != 0))" 1
bulk preview
bulk write
expect 'no partial sweep' "$(cat "$STUB/attempts")" ''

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

#!/usr/bin/env bash
set -euo pipefail

HERE=$(cd -- "$(dirname -- "$0")" && pwd -P)
SCRIPTS=${1:-"$HERE/../../content/skills/bzr-weekly-status/scripts"}
WORK=$(mktemp -d)
trap 'chmod -R u+rwx "$WORK"; rm -r "$WORK"' EXIT

expect_status() {
  local expected=$1 actual=0
  shift
  "$@" >"$WORK/stdout" 2>"$WORK/stderr" || actual=$?
  if [[ "$expected" == nonzero ]]; then
    [[ "$actual" -ne 0 ]] || {
      echo 'expected failure' >&2
      exit 1
    }
  elif [[ "$actual" -ne "$expected" ]]; then
    printf 'expected status %s, got %s: %s\n' "$expected" "$actual" "$*" >&2
    cat "$WORK/stderr" >&2
    exit 1
  fi
}

compare() {
  local input
  for input in "$1" "$2"; do
    sh "$SCRIPTS/validate-json.sh" "$input" || return $?
    jq --stream -en -L "$SCRIPTS" '
      include "report-contract";
      reduce inputs as $event (true; . and ($event | permitted_stream_keys))
    ' -- "$input" >/dev/null || return $?
  done
  jq -ne --slurpfile current "$1" --slurpfile previous "$2" \
    --argjson required_fields '["id"]' -f "$SCRIPTS/compare-snapshots.jq"
}

build() {
  local input=$1
  case "$input" in /*) ;; *) input=./$input ;; esac
  [[ -f "$SCRIPTS/validate-json.sh" && -r "$SCRIPTS/validate-json.sh" ]] || return 4
  sh "$SCRIPTS/validate-json.sh" "$input" || return $?
  jq -e --arg created_at 2026-08-28T12:00:00Z --arg server primary --arg scope_label weekly \
    --arg scope_fingerprint aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \
    --argjson fields '["id","priority"]' --argjson rules '{}' \
    -f "$SCRIPTS/build-snapshot.jq" -- "$input"
}

jq -n '{data:[{id:1}]}' >"$WORK/missing-field.json"
expect_status nonzero build "$WORK/missing-field.json"
jq -n '{data:[{id:1,priority:null,summary:"extra"}]}' >"$WORK/extra-field.json"
expect_status nonzero build "$WORK/extra-field.json"
: >"$WORK/no-output.json"
build_nonempty() {
  build "$1" >"$WORK/built.json" || return $?
  [[ -s "$WORK/built.json" ]]
}
expect_status nonzero build_nonempty "$WORK/no-output.json"
jq -n '{data:[{id:1,priority:null},{id:1,priority:"P1"}]}' >"$WORK/duplicate-rows.json"
expect_status nonzero build "$WORK/duplicate-rows.json"
jq -n '{data:[{id:1,priority:"\u0000"}]}' >"$WORK/escaped-nul-rows.json"
build "$WORK/escaped-nul-rows.json" >"$WORK/escaped-nul-snapshot.json"
compare "$WORK/escaped-nul-snapshot.json" "$WORK/escaped-nul-snapshot.json" >/dev/null
jq -n '{data:[{id:1,priority:null}]}' >"$WORK/rows.json"
build "$WORK/rows.json" >"$WORK/current.json"
{
  cat "$WORK/rows.json"
  printf '\0truncated envelope'
} >"$WORK/rows-nul.json"
expect_status nonzero build "$WORK/rows-nul.json"
[[ ! -s "$WORK/stdout" ]]
printf '{"data":[]}' >"$WORK/empty-envelope.json"
build "$WORK/empty-envelope.json" >"$WORK/empty-bugs.json"
expect_status nonzero jq -e --arg created_at 2026-08-28T12:00:00Z --arg server primary \
  --arg scope_label weekly \
  --arg scope_fingerprint aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \
  --argjson fields '["summary"]' \
  --argjson rules '{}' -f "$SCRIPTS/build-snapshot.jq" "$WORK/empty-envelope.json"
jq -e '.bugs == {}' "$WORK/empty-bugs.json" >/dev/null
jq -ne --slurpfile current "$WORK/current.json" --argjson previous null \
  --argjson required_fields '["id"]' -f "$SCRIPTS/compare-snapshots.jq" >"$WORK/baseline.json"
jq -e '.baseline' "$WORK/baseline.json" >/dev/null

jq '.fields=["summary"]' "$WORK/empty-bugs.json" >"$WORK/empty-projection.json"
jq -ne --slurpfile current "$WORK/empty-projection.json" \
  --slurpfile previous "$WORK/empty-projection.json" --argjson required_fields '[]' \
  -f "$SCRIPTS/compare-snapshots.jq" >/dev/null

for optional in null typed absent; do
  case "$optional" in
  null) jq '.bzr_schema_version=null | .limitations=[{id:null,reason:"unknown"}]' \
    "$WORK/current.json" >"$WORK/optional.json" ;;
  typed) jq '.bzr_schema_version="3.0.10" | .limitations=[{id:1,reason:"unknown"}]' \
    "$WORK/current.json" >"$WORK/optional.json" ;;
  absent) jq 'del(.bzr_schema_version) | .limitations=[{reason:"unknown"}]' \
    "$WORK/current.json" >"$WORK/optional.json" ;;
  esac
  compare "$WORK/optional.json" "$WORK/optional.json" >/dev/null
done

fingerprint_capture() {
  local input=$1
  case "$input" in /*) ;; *) input=./$input ;; esac
  [[ -f "$SCRIPTS/validate-json.sh" && -r "$SCRIPTS/validate-json.sh" ]] || return 4
  sh "$SCRIPTS/validate-json.sh" "$input" || return $?
  jq -se 'if length == 1 and (.[0] | type == "object") and
      (.[0].data | type == "object") then .[0].data
    else error("query show must contain exactly one definition object") end' \
    -- "$input" >"$WORK/definition.json" || return $?
  sh "$SCRIPTS/scope-fingerprint.sh" <"$WORK/definition.json"
}
printf '{"data":{"kind":"list","name":"weekly"}}\n' >"$WORK/query.json"
expect_status 0 fingerprint_capture "$WORK/query.json"
[[ $(cat "$WORK/stdout") =~ ^[a-f0-9]{64}$ ]]
for capture in empty whitespace multiple null wrong-type nul; do
  case "$capture" in
  empty) : >"$WORK/capture.json" ;;
  whitespace) printf ' \n' >"$WORK/capture.json" ;;
  multiple) cat "$WORK/query.json" "$WORK/query.json" >"$WORK/capture.json" ;;
  null) printf 'null\n' >"$WORK/capture.json" ;;
  nul) {
    cat "$WORK/query.json"
    printf '\0truncated envelope'
  } >"$WORK/capture.json" ;;
  wrong-type) printf '{"data":[]}\n' >"$WORK/capture.json" ;;
  esac
  expect_status nonzero fingerprint_capture "$WORK/capture.json"
  [[ ! -s "$WORK/stdout" ]]
done

mkdir -p "$WORK/root/.staging" "$WORK/runs/old"
cp "$WORK/current.json" "$WORK/runs/old/snapshot.json"
{
  printf '{"kind":"list"}'
  printf '\0truncated definition'
} >"$WORK/definition-nul.json"
expect_status nonzero sh "$SCRIPTS/scope-fingerprint.sh" <"$WORK/definition-nul.json"
[[ ! -s "$WORK/stdout" ]]

for kind in empty whitespace null malformed multiple shape fields extra duplicate date \
  rule null-status null-stale nul nul-incompatible \
  false-version false-id newline-fingerprint newline-field; do
  input="$WORK/$kind.json"
  case "$kind" in
  empty) : >"$input" ;;
  whitespace) printf ' \n' >"$input" ;;
  null) printf 'null\n' >"$input" ;;
  malformed) printf '{' >"$input" ;;
  multiple) cat "$WORK/current.json" "$WORK/current.json" >"$input" ;;
  shape) printf '{}\n' >"$input" ;;
  fields) jq '.fields += ["summary"]' "$WORK/current.json" >"$input" ;;
  extra) jq ' .bugs[].summary="extra"' "$WORK/current.json" >"$input" ;;
  duplicate) jq '.rules.terminal_statuses=["NEW","NEW"] | .fields += ["status"] | .bugs[].status="NEW"' \
    "$WORK/current.json" >"$input" ;;
  date) jq '.created_at="2026-02-30T00:00:00Z"' "$WORK/current.json" >"$input" ;;
  nul) {
    cat "$WORK/current.json"
    printf '\0truncated second record'
  } >"$input" ;;
  nul-incompatible)
    {
      jq '.scope_fingerprint=
      "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"' \
        "$WORK/current.json"
      printf '\0truncated second record'
    } >"$input"
    ;;
  false-version) jq '.bzr_schema_version=false' "$WORK/current.json" >"$input" ;;
  false-id) jq '.limitations=[{id:false,reason:"unknown"}]' "$WORK/current.json" >"$input" ;;
  newline-fingerprint) jq '.scope_fingerprint += "\n"' "$WORK/current.json" >"$input" ;;
  newline-field) jq '.fields += ["cf_bad\n"] | .bugs[]["cf_bad\n"]=null' \
    "$WORK/current.json" >"$input" ;;
  null-status) jq '.rules.terminal_statuses=null' "$WORK/current.json" >"$input" ;;
  null-stale) jq '.rules.stale_after_days=null' "$WORK/current.json" >"$input" ;;
  rule) jq '.rules.stale_after_days=10' "$WORK/current.json" >"$input" ;;
  esac
  expect_status nonzero compare "$WORK/current.json" "$input"
  expect_status nonzero compare "$input" "$WORK/current.json"
  expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$input" "$WORK/runs" '["id"]'
  mkdir -p "$WORK/runs/.broken"
  cp "$input" "$WORK/runs/.broken/snapshot.json"
  expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
  [[ ! -s "$WORK/stdout" ]]
  grep -q '^select-baseline: invalid-input' "$WORK/stderr"
  mv "$WORK/runs/.broken" "$WORK/broken-$kind"
  mkdir "$WORK/root/.staging/$kind"
  cp "$input" "$WORK/root/.staging/$kind/snapshot.json"
  expect_status 2 sh "$SCRIPTS/publish-run.sh" "$WORK/root" "$kind" "$WORK/root/.staging/$kind"
  [[ ! -e "$WORK/root/runs/$kind" && ! -e "$WORK/root/latest" ]]
done

expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["summary"]'
expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '{}'
expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/absent" '["id"]'
mkdir "$WORK/empty"
expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/empty" '["id"]'
expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/runs/old/snapshot.json" "$WORK/runs" \
  '["id"]'
ln "$WORK/runs/old/snapshot.json" "$WORK/same-current.json"
expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/same-current.json" "$WORK/runs" '["id"]'

jq '.scope_fingerprint=
      "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"' \
  "$WORK/current.json" >"$WORK/runs/old/snapshot.json"
expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
grep -q 'scope' "$WORK/stderr"
mkdir "$WORK/runs/.weekly"
cp "$WORK/current.json" "$WORK/runs/.weekly/snapshot.json"
expect_status 0 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
[[ $(cat "$WORK/stdout") == "$WORK/runs/.weekly/snapshot.json" ]]
grep -q 'scope' "$WORK/stderr"
jq '.format_version=2' "$WORK/current.json" >"$WORK/runs/old/snapshot.json"
expect_status 0 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
grep -q 'format_version' "$WORK/stderr"

jq '.bugs["1"].priority="P1"' "$WORK/current.json" >"$WORK/before.json"
jq '.fields=["id"] | .bugs["1"] |= {id}' "$WORK/current.json" >"$WORK/dropped.json"
compare "$WORK/dropped.json" "$WORK/before.json" >"$WORK/drop-result.json"
jq -e '.transitions == []' "$WORK/drop-result.json" >/dev/null
compare "$WORK/before.json" "$WORK/dropped.json" >"$WORK/add-result.json"
jq -e '.transitions == []' "$WORK/add-result.json" >/dev/null
compare "$WORK/current.json" "$WORK/before.json" >"$WORK/null-result.json"
jq -e '.transitions == [{id:"1",field:"priority",before:"P1",after:null}]' \
  "$WORK/null-result.json" >/dev/null
jq '.created_at="2024-02-29T00:00:00Z"' "$WORK/current.json" >"$WORK/leap.json"
compare "$WORK/leap.json" "$WORK/current.json" >/dev/null

jq '.rules={stale_after_days:1} | .fields += ["last_change_time"] |
  .bugs[].last_change_time="2026-08-01T00:00:00Z"' "$WORK/before.json" >"$WORK/attention-old.json"
jq '.fields -= ["priority"] | del(.bugs[].priority)' \
  "$WORK/attention-old.json" >"$WORK/attention-new.json"
compare "$WORK/attention-new.json" "$WORK/attention-old.json" >"$WORK/attention-result.json"
jq -e '.attention_unchanged == ["1"]' "$WORK/attention-result.json" >/dev/null
expect_status nonzero jq -ne --slurpfile current "$WORK/dropped.json" --argjson previous null \
  --argjson required_fields '["priority"]' -f "$SCRIPTS/compare-snapshots.jq"
expect_status nonzero jq -ne --slurpfile current "$WORK/dropped.json" \
  --slurpfile previous "$WORK/before.json" --argjson required_fields '["priority"]' \
  -f "$SCRIPTS/compare-snapshots.jq"
mkdir "$WORK/runs/z-tie"
cp "$WORK/current.json" "$WORK/runs/z-tie/snapshot.json"
expect_status 0 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
[[ $(cat "$WORK/stdout") == "$WORK/runs/z-tie/snapshot.json" ]]
mv "$WORK/runs/z-tie" "$WORK/tie-removed"
expect_status nonzero sh "$SCRIPTS/publish-run.sh" /dev/null native "$WORK/root/.staging/shape"

mkdir -p "$WORK/diagnostics/a" "$WORK/diagnostics/z"
jq '.scope_fingerprint=
      "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"' \
  "$WORK/current.json" >"$WORK/diagnostics/a/snapshot.json"
printf '{' >"$WORK/diagnostics/z/snapshot.json"
expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/diagnostics" '["id"]'
grep -q 'incompatible-history: scope' "$WORK/stderr"
grep -q 'invalid-input' "$WORK/stderr"
select_closed_stderr() {
  sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/diagnostics" '["id"]' 2>&-
}
expect_status 3 select_closed_stderr

mkdir "$WORK/no-list"
printf '#!/bin/sh\nexit 1\n' >"$WORK/no-list/ls"
chmod +x "$WORK/no-list/ls"
expect_status 3 env PATH="$WORK/no-list:$PATH" sh "$SCRIPTS/select-baseline.sh" \
  "$WORK/current.json" "$WORK/runs" '["id"]'
select_closed_stdout() {
  sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]' 1>&-
}
expect_status 3 select_closed_stdout

if [[ $(id -u) -ne 0 ]]; then
  mkdir -p "$WORK/root-private/history/run"
  cp "$WORK/current.json" "$WORK/root-private/history/run/snapshot.json"
  ln -s "$WORK/root-private/history" "$WORK/history-root"
  ln -s "$WORK/root-private/history/run/snapshot.json" "$WORK/current-link"
  expect_status 0 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/history-root/" \
    '["id"]'
  expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/current-link" "$WORK/empty" '["id"]'
  chmod 0600 "$WORK/root-private"
  for history_root in "$WORK/history-root" "$WORK/history-root/"; do
    expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$history_root" '["id"]'
    [[ ! -s "$WORK/stdout" ]]
  done
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current-link" "$WORK/empty" '["id"]'
  chmod 0700 "$WORK/root-private"
  expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/absent/" '["id"]'
  mkdir -p "$WORK/linked-history" "$WORK/blocked-target/run"
  cp "$WORK/current.json" "$WORK/blocked-target/run/snapshot.json"
  ln -s "$WORK/blocked-target/run" "$WORK/linked-history/linked"
  expect_status 0 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/linked-history" \
    '["id"]'
  chmod 0600 "$WORK/blocked-target"
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/linked-history" \
    '["id"]'
  mkdir "$WORK/linked-history/older"
  cp "$WORK/current.json" "$WORK/linked-history/older/snapshot.json"
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/linked-history" \
    '["id"]'
  chmod 0700 "$WORK/blocked-target"
  mv "$WORK/linked-history/linked" "$WORK/linked-run-removed"
  ln -s "$WORK/blocked-target/run/snapshot.json" "$WORK/linked-history/older/snapshot-link"
  mv "$WORK/linked-history/older/snapshot.json" "$WORK/original-snapshot"
  mv "$WORK/linked-history/older/snapshot-link" "$WORK/linked-history/older/snapshot.json"
  chmod 0600 "$WORK/blocked-target"
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/linked-history" \
    '["id"]'
  chmod 0700 "$WORK/blocked-target"
  chmod 0300 "$WORK/runs"
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
  chmod 0700 "$WORK/runs"
  chmod 0600 "$WORK/runs/.weekly"
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
  chmod 0700 "$WORK/runs/.weekly"
  chmod 0000 "$WORK/runs/.weekly/snapshot.json"
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
  chmod 0600 "$WORK/runs/.weekly/snapshot.json"
  chmod 0100 "$WORK/runs/.weekly"
  expect_status 0 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
  chmod 0700 "$WORK/runs/.weekly"
else
  echo 'contract-test: root skips effective permission denial cases' >&2
fi
mv "$WORK/runs/.weekly/snapshot.json" "$WORK/missing-snapshot.json"
expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
mkdir "$WORK/no-module"
cp "$SCRIPTS/select-baseline.sh" "$WORK/no-module/"
expect_status 4 sh "$WORK/no-module/select-baseline.sh" "$WORK/current.json" "$WORK/runs" '["id"]'
printf 'report-contract: strict readers, projections, statuses and access passed\n'

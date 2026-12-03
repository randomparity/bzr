#!/usr/bin/env bash
# Prove runtime delivery without a checkout, installed test fixtures, or a Bugzilla service.
set -euo pipefail

BZR_BIN=${BZR_BIN:?installed runtime test requires an absolute BZR_BIN}
WORK=$(mktemp -d /tmp/bzr-installed-runtime.XXXXXX)
trap 'rm -r "$WORK"' EXIT
umask 077
export RUST_LOG=off
cp "$BZR_BIN" "$WORK/bzr"
mkdir "$WORK/report project"
cd "$WORK/report project"
"$WORK/bzr" skills install --agent standard --project "$PWD" >"$WORK/install.json"
dependency="$PWD/.agents/skills/bzr-dependency-analysis/scripts"
weekly="$PWD/.agents/skills/bzr-weekly-status/scripts"

# The boundary fixture rejects unexpected calls; the installed collector owns traversal.
cat >"$WORK/fixture-bzr" <<'SH'
#!/bin/sh
set -eu
fields=id,summary,status,resolution,assigned_to,last_change_time,blocks,depends_on
preflight="--server primary --json bug list --id 1 --limit 1 --offset 0"
case "$*" in
"$preflight --fields id --sort bug_id --order asc")
  printf '{"schema_version":"3.0.10","data":[{"id":1}]}\n'
  ;;
"--server primary --json bug view 1 --fields $fields")
  cat <<'JSON'
{"schema_version":"3.0.10","data":{"id":1,"summary":"Installed <runtime>",
"status":"NEW","resolution":"","assigned_to":"owner@example.test",
"last_change_time":"2026-08-27T12:00:00Z","blocks":[],"depends_on":[]}}
JSON
  ;;
*) printf 'unexpected fixture command: %s\n' "$*" >&2; exit 1 ;;
esac
SH
chmod u+x "$WORK/fixture-bzr"
jq -n --arg bzr "$WORK/fixture-bzr" '{
  bounds:{max_depth:1,max_nodes:1,max_relationships:1}, bzr:$bzr, direction:"both",
  resolved_mode:"include-no-traverse", resolved_statuses:["RESOLVED"], restriction:null,
  scopes:[{ids:[1],kind:"bug-ids",server:"primary"}], servers:["primary"],
  stale_after_days:14, unassigned_assignees:{}
}' >"$WORK/policy.json"
python3 "$dependency/collect.py" --policy "$WORK/policy.json" \
  --output "$WORK/collection.json" --analysis-timestamp 2026-08-28T12:00:00Z
jq -e '.status == "complete" and (.nodes | length) == 1 and .nodes[0].state == "known"' \
  "$WORK/collection.json" >/dev/null
python3 "$dependency/analyze.py" --input "$WORK/collection.json" --output "$WORK/analysis.json"
jq -e '.schema == "bzr-dependency-analysis/v1" and (.components | length) == 1' \
  "$WORK/analysis.json" >/dev/null
python3 "$dependency/render.py" --input "$WORK/analysis.json" \
  --format markdown --output "$WORK/report.md"
python3 "$dependency/render.py" --input "$WORK/analysis.json" \
  --format mermaid --output "$WORK/graph.mmd"
grep -F '```text' "$WORK/report.md" >/dev/null
grep -F 'Installed &lt;runtime&gt;' "$WORK/graph.mmd" >/dev/null

# Local real CLI output exercises the envelope boundary without contacting Bugzilla.
for name in before after; do
  "$WORK/bzr" --config "$WORK/config.toml" query save "$name" \
    --product Example --status NEW >"$WORK/save-$name.json"
  "$WORK/bzr" --config "$WORK/config.toml" query show "$name" --json >"$WORK/query.json"
  jq -e '.data' "$WORK/query.json" >"$WORK/definition.json"
  sh "$weekly/scope-fingerprint.sh" <"$WORK/definition.json" >"$WORK/fingerprint-$name"
done
cmp "$WORK/fingerprint-before" "$WORK/fingerprint-after"
fingerprint=$(cat "$WORK/fingerprint-before")
snapshot_root="$PWD/snapshots"
mkdir -p "$snapshot_root/.staging"
required_fields='["id","summary","status","resolution"]'

snapshot() {
  local stage="$snapshot_root/.staging/$1"
  mkdir "$stage"
  jq -n --arg status "$3" --arg resolution "$4" '{schema_version:"3.0.10",data:[{
    id:1,summary:"=formula",status:$status,resolution:$resolution
  }]}' >"$WORK/bugs.json"
  jq --arg created_at "$2" --arg server primary --arg scope_label weekly \
    --arg scope_fingerprint "$fingerprint" \
    --argjson fields "$required_fields" \
    --argjson rules '{"terminal_statuses":["RESOLVED"]}' \
    -f "$weekly/build-snapshot.jq" "$WORK/bugs.json" >"$stage/snapshot.json"
  jq -e '.fields == (.bugs["1"] | keys | sort)' "$stage/snapshot.json" >/dev/null
  printf '# Weekly report\n' >"$stage/report.md"
}

compare_snapshot() {
  local current=$1 output=$2 previous=/dev/null selected selection_exit=0
  local diagnostics="${current%/*}/.baseline-errors"
  selected=$(sh "$weekly/select-baseline.sh" "$current" "$snapshot_root/runs" \
    "$required_fields" 2>"$diagnostics") || selection_exit=$?
  if [[ -s "$diagnostics" ]]; then
    return 1
  fi
  [[ "$selection_exit" -le 1 ]] || return "$selection_exit"
  [[ "$selection_exit" -ne 0 ]] || previous=$selected
  rm -- "$diagnostics"
  jq -n --slurpfile previous "$previous" --slurpfile current "$current" \
    --argjson required_fields "$required_fields" \
    -f "$weekly/compare-snapshots.jq" >"$output"
}

snapshot before 2026-08-21T12:00:00Z NEW ''
compare_snapshot "$snapshot_root/.staging/before/snapshot.json" "$WORK/baseline.json"
jq -e '.baseline == true' "$WORK/baseline.json" >/dev/null
sh "$weekly/publish-run.sh" "$snapshot_root" before "$snapshot_root/.staging/before"
snapshot after 2026-08-28T12:00:00Z RESOLVED FIXED
current="$snapshot_root/.staging/after/snapshot.json"
compare_snapshot "$current" "$WORK/comparison.json"
jq -e '.baseline == false and .newly_resolved == ["1"]' "$WORK/comparison.json" >/dev/null

mkdir "$snapshot_root/runs/broken"
printf '{"truncated":' >"$snapshot_root/runs/broken/snapshot.json"
for history in readable-and-malformed malformed-only; do
  if [[ "$history" == malformed-only ]]; then
    mv "$snapshot_root/runs/before" "$WORK/readable-baseline"
  fi
  if compare_snapshot "$current" "$WORK/invalid-comparison.json"; then
    printf 'malformed history allowed publication\n' >&2
    exit 1
  else
    [[ $? -eq 1 ]]
  fi
  [[ -s "${current%/*}/.baseline-errors" ]]
  [[ ! -e "$WORK/invalid-comparison.json" ]]
  [[ ! -e "$snapshot_root/runs/after" ]]
  [[ $(readlink "$snapshot_root/latest") == runs/before ]]
done
mv "$WORK/readable-baseline" "$snapshot_root/runs/before"
mv "$snapshot_root/runs/broken" "$WORK/malformed-baseline"
compare_snapshot "$current" "$WORK/comparison.json"
sh "$weekly/publish-run.sh" "$snapshot_root" after "$snapshot_root/.staging/after"
[[ $(readlink "$snapshot_root/latest") == runs/after ]]
[[ -f "$snapshot_root/latest/report.md" ]]
[[ $(printf '=formula' | jq -Rrs -L "$weekly" \
  'include "safe-output"; spreadsheet_text') == "'=formula" ]]
text=$'line one\n=two'
[[ $(printf '%s' "$text" | jq -Rrs -L "$weekly" \
  'include "safe-output"; spreadsheet_text') == "$text" ]]
text=$'\n=value'
[[ $(printf '%s' "$text" | jq -Rrs -L "$weekly" \
  'include "safe-output"; spreadsheet_text') == "'$text" ]]
[[ $(printf '<b>&' | jq -Rrs -L "$weekly" \
  'include "safe-output"; html_text') == '&lt;b&gt;&amp;' ]]
printf 'installed-runtime: dependency pipeline and six weekly helpers passed outside checkout\n'

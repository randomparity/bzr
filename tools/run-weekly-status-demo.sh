#!/usr/bin/env bash
# Two-run weekly-status demonstration driven by tools/record-demo.sh --weekly-status.
# Follows the installed bzr-weekly-status helper contract (ADR 0145); callers and the
# decision that keeps this script are listed in docs/dev/demo-recordings.md.
# Usage: run-weekly-status-demo.sh BUG_ID DEMO_ROOT SKILL_ROOT
set -euo pipefail

bug_id=$1
demo_root=$2
skill_root=$3
scripts="$skill_root/scripts"
validator="$scripts/validate-json.sh"
fields='["id","summary","status","resolution","assigned_to","priority","severity","target_milestone","deadline","last_change_time","whiteboard","blocks","depends_on"]'
required_fields='["id","status","whiteboard"]'
rules='{"terminal_statuses":["RESOLVED","CLOSED"],"stale_after_days":10}'
snapshot_root="$demo_root/snapshots"
mkdir -p "$snapshot_root/.staging"

# fingerprint_definition QUERY_JSON DEFINITION — prints the scope fingerprint of the
# saved query's extracted definition, refusing a retained paging offset.
fingerprint_definition() {
  sh "$validator" "$1" || return $?
  jq -se 'if length == 1 and (.[0] | type == "object") and
      (.[0].data | type == "object") then .[0].data
    else error("query show must contain exactly one definition object") end |
    if any(.raw_params[]?; .[0] == "offset" and (.[1] | test("^0+$") | not))
    then error("saved query retains a paging offset") else . end' \
    -- "$1" >"$2" || return $?
  sh "$scripts/scope-fingerprint.sh" <"$2" || return $?
}

# publish_weekly_run RUN_ID CREATED_AT — one complete collect/build/compare/publish run.
publish_weekly_run() {
  local run_id=$1 created_at=$2 stage fingerprint selected status=0
  local -a previous
  bzr query show core-weekly --json >"$demo_root/query.json" || return $?
  fingerprint=$(fingerprint_definition "$demo_root/query.json" "$demo_root/definition.json") ||
    return $?
  bzr query run core-weekly --fields "$(jq -r 'join(",")' <<<"$fields")" --exclude-fields "" \
    --limit 100 --paginate --json >"$demo_root/bugs.json" || return $?
  sh "$validator" "$demo_root/bugs.json" || return $?
  stage="$snapshot_root/.staging/$run_id"
  mkdir -m 700 "$stage" || return $?
  jq -e --arg created_at "$created_at" --arg server demo --arg scope_label core-weekly \
    --arg scope_fingerprint "$fingerprint" --argjson fields "$fields" --argjson rules "$rules" \
    -f "$scripts/build-snapshot.jq" -- "$demo_root/bugs.json" >"$stage/snapshot.json" ||
    return $?
  [[ -s "$stage/snapshot.json" ]] || {
    echo "ERROR: snapshot builder produced no snapshot" >&2
    return 2
  }
  sh "$validator" "$stage/snapshot.json" || return $?
  selected=$(sh "$scripts/select-baseline.sh" "$stage/snapshot.json" "$snapshot_root/runs" \
    "$required_fields") || status=$?
  case $status in
  0) previous=(--slurpfile previous "$selected") ;;
  1) previous=(--argjson previous null) ;;
  *) return "$status" ;;
  esac
  jq -ne "${previous[@]}" --slurpfile current "$stage/snapshot.json" \
    --argjson required_fields "$required_fields" \
    -f "$scripts/compare-snapshots.jq" >"$stage/comparison.json" || return $?
  if ((status == 1)); then
    printf '# Core Platform weekly status\n\nNo compatible prior snapshot exists; this report establishes the baseline.\n' \
      >"$stage/report.md" || return $?
  else
    jq -r '"# Core Platform weekly status\n\n## Facts\n\n- Status transitions: \(.transitions | length)\n- Newly resolved: \(.newly_resolved | length)\n\n## Interpretation\n\n- Review changed blockers with the project owner.\n"' \
      "$stage/comparison.json" >"$stage/report.md" || return $?
  fi
  sh "$scripts/publish-run.sh" "$snapshot_root" "$run_id" "$stage" >/dev/null || return $?
}

publish_weekly_run baseline 2026-08-21T12:00:00Z
printf '%s\n' 'Baseline published.'
bzr bug update "$bug_id" --status IN_PROGRESS --whiteboard 'blocked: parser owner needed' >/dev/null
publish_weekly_run comparison 2026-08-28T12:00:00Z
jq '{newly_resolved, transitions, stale_crossed, attention_unchanged}' \
  "$snapshot_root/latest/comparison.json"

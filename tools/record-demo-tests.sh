#!/usr/bin/env bash
# Offline checks for tools/record-demo.sh publication and the weekly-status demo
# driver. Recording, rendering, and Bugzilla are stubbed; the weekly driver runs the
# repository's real bzr-weekly-status helpers, copied without execute bits.
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
trap 'rm -r "$work"' EXIT
failures=0

fail() {
  printf 'FAIL: %s\n' "$1" >&2
  failures=$((failures + 1))
}

sandbox="$work/repo"
assets="$sandbox/docs/assets"
stub_bin="$work/bin"
mkdir -p "$sandbox/tools" "$assets" "$stub_bin"
cp "$repo_root/tools/record-demo.sh" "$repo_root/tools/run-weekly-status-demo.sh" \
  "$sandbox/tools/"

# Stub bzr: answers the recorder's seeding and dependency discovery, and the weekly
# driver's query/update commands. Bug 1's status lives in $FAKE_STATE.
cat >"$stub_bin/bzr" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
row() {
  local status=CONFIRMED whiteboard=''
  if [[ -f $FAKE_STATE ]]; then
    status=IN_PROGRESS
    whiteboard='blocked: parser owner needed'
  fi
  printf '{"id":1,"summary":"Crash","status":"%s","resolution":"","assigned_to":"a@b.example","priority":"High","severity":"major","target_milestone":"---","deadline":null,"last_change_time":"2026-08-20T00:00:00Z","whiteboard":"%s","blocks":[],"depends_on":[]}' \
    "$status" "$whiteboard"
}
args=" $* "
case $args in
*' --rep-platform '*) exit 2 ;;
*' skills install '*)
  project=${args##* --project }
  project=${project%% *}
  mkdir -p "$project/.agents/skills/bzr-dependency-analysis/scripts"
  touch "$project/.agents/skills/bzr-dependency-analysis/scripts/"{collect,analyze,render}.py
  ;;
*' query show '*) printf '{"data":{"name":"core-weekly","product":["Nimbus"]}}\n' ;;
*' query run '*) printf '{"data":[%s]}\n' "$(row)" ;;
*' bug create '*) printf '{"data":{"id":1}}\n' ;;
*' bug update '*) touch "$FAKE_STATE" ;;
*' bug list '*) printf '{"data":[{"id":7,"whiteboard":"bzr-dependency-analysis-demo-v1"}]}\n' ;;
*' bug view '*) printf '{"data":{"assigned_to":"owner@b.example"}}\n' ;;
esac
EOF

# Stub asciinema: like the real recorder, it reports the child's failure only
# when --return is given. It never runs the driver.
cat >"$stub_bin/asciinema" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
output=${*: -1}
printf '%s\n' "${FAKE_CAST:-recorded-cast}" >"$output"
if [[ ${FAKE_CHILD_EXIT:-0} -ne 0 && " $* " == *' --return '* ]]; then
  exit "$FAKE_CHILD_EXIT"
fi
EOF

# Stub agg: writes a partial file before failing, as an interrupted render would.
cat >"$stub_bin/agg" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
output=${*: -1}
if [[ ${FAKE_AGG_FAIL:-0} -eq 1 ]]; then
  printf 'partial' >"$output"
  exit 1
fi
printf 'rendered-gif\n' >"$output"
EOF
printf '#!/bin/sh\nexit 0\n' >"$stub_bin/curl"
chmod +x "$stub_bin/bzr" "$stub_bin/asciinema" "$stub_bin/agg" "$stub_bin/curl"

published=(bzr-demo.gif bzr-weekly-status-demo.gif bzr-dependency-analysis-demo.gif
  bzr-dependency-analysis-demo.cast)
reset_assets() {
  local name
  find "$assets" -mindepth 1 -delete
  for name in "${published[@]}"; do
    printf 'published %s\n' "$name" >"$assets/$name"
  done
}

record() {
  env PATH="$stub_bin:$PATH" BZ_URL=http://bugzilla.invalid BZR_BIN="$stub_bin/bzr" \
    FAKE_STATE="$work/state" "$@" bash "$sandbox/tools/record-demo.sh" ${mode:+"$mode"} \
    >"$work/out.log" 2>&1
}

assert_published_unchanged() {
  local name
  for name in "${published[@]}"; do
    grep -Fxq "published $name" "$assets/$name" || fail "$1: $name was replaced"
  done
  [[ -z $(find "$assets" -name '.bzr-*') ]] || fail "$1: temporary left in docs/assets"
}

assert_failure_keeps_assets() {
  reset_assets
  if record "$@"; then
    fail "$label: recorder succeeded despite $*"
  fi
  assert_published_unchanged "$label with $*"
}

for mode in '' --weekly-status dependency-analysis; do
  label="mode '${mode:-default}'"
  case $mode in
  '') gif=bzr-demo.gif ;;
  --weekly-status) gif=bzr-weekly-status-demo.gif ;;
  *) gif=bzr-dependency-analysis-demo.gif ;;
  esac
  assert_failure_keeps_assets FAKE_CHILD_EXIT=7
  assert_failure_keeps_assets FAKE_AGG_FAIL=1
  assert_failure_keeps_assets FAKE_CAST="leaked http://bugzilla.invalid"
  assert_failure_keeps_assets FAKE_CAST="leaked BZR_API_KEY"
  reset_assets
  record || fail "$label: recorder failed on the success path: $(cat "$work/out.log")"
  [[ -z $(find "$assets" -name '.bzr-*') ]] || fail "$label: temporary left after success"
  grep -Fxq 'rendered-gif' "$assets/$gif" || fail "$label: $gif not published"
  for name in "${published[@]}"; do
    [[ $name == "$gif" || ($mode == dependency-analysis && $name == *.cast) ]] ||
      grep -Fxq "published $name" "$assets/$name" || fail "$label: replaced $name"
  done
done
grep -Fxq 'recorded-cast' "$assets/bzr-dependency-analysis-demo.cast" ||
  fail "dependency-analysis: cast not published"

# Weekly driver against the real helpers, extracted without execute bits.
skill="$work/skill"
mkdir -p "$skill"
cp -R "$repo_root/content/skills/bzr-weekly-status/scripts" "$skill/scripts"
chmod 0644 "$skill"/scripts/*
drive_weekly() {
  rm -f "$work/state"
  env PATH="$stub_bin:$PATH" FAKE_STATE="$work/state" \
    bash "$sandbox/tools/run-weekly-status-demo.sh" 1 "$1" "$skill" >"$work/driver.log" 2>&1
}
if drive_weekly "$work/demo"; then
  jq -e '[.transitions[].field] == ["status", "whiteboard"]' \
    "$work/demo/snapshots/latest/comparison.json" >/dev/null ||
    fail "weekly driver: comparison does not show the seeded update"
  [[ -f $work/demo/snapshots/runs/baseline/snapshot.json ]] ||
    fail "weekly driver: baseline run not published"
  grep -Fq 'establishes the baseline' "$work/demo/snapshots/runs/baseline/report.md" ||
    fail "weekly driver: baseline report lacks the first-run statement"
else
  fail "weekly driver failed: $(cat "$work/driver.log")"
fi
printf '#!/bin/sh\nexit 3\n' >"$skill/scripts/select-baseline.sh"
status=0
drive_weekly "$work/demo-io" || status=$?
[[ $status -eq 3 ]] || fail "weekly driver: selector status 3 became $status"
[[ ! -e $work/demo-io/snapshots/runs ]] || fail "weekly driver: published after selector failure"

if ((failures > 0)); then
  printf 'record-demo tests: %d failure(s)\n' "$failures" >&2
  exit 1
fi
printf 'record-demo tests: ok\n'

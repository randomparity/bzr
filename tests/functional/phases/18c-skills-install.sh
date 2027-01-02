# 18c-skills-install
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble. Exercises bundled inventory and offline installation.
# shellcheck shell=bash

echo "── Phase 18c: Bundled skill installation ────────────────"

# Every fixture root in this phase lives under FUNC_CONFIG_DIR, which the
# orchestrator registered with its EXIT cleanup before sourcing this file.
SKILLS_PROJECT="$FUNC_CONFIG_DIR/skills-project"
mkdir "$SKILLS_PROJECT"
SKILLS_PROJECT_CANONICAL=$(cd "$SKILLS_PROJECT" && pwd -P)

# The installer replaces every skill in the embedded payload, so this list must
# track content/skills/ exactly (build.rs embeds it sorted by relative path,
# which is also the emitted order of `.destinations[*].installed`; that order
# equals plain lexical name order only while no skill name is a hyphen-prefix
# of another). Drift trips src/skills/embedded_tests.rs
# (embeds_all_current_skills_in_lexical_order) under make test-fast first,
# then fails here on count or fixture mismatch — update all three lists
# together.
SKILLS_EXPECTED=(
  bzr-bulk-triage
  bzr-dependency-analysis
  bzr-dry-run-confirm
  bzr-file-bug
  bzr-find-related
  bzr-project-manager-reporting
  bzr-reference
  bzr-release-readiness
  bzr-release-tracking
  bzr-search-report
  bzr-setup
  bzr-triage-bug
  bzr-weekly-status
)

# The inventory path is credentialless and has no installation scope.
_SK_LIST_ROOT="$FUNC_CONFIG_DIR/skills-list-offline"
_SK_LIST_CONFIG="$_SK_LIST_ROOT/config.toml"
_SK_LIST_EXPECTED="$FUNC_CONFIG_DIR/skills-list-expected.json"
mkdir "$_SK_LIST_ROOT"
printf 'not = [valid toml\n' >"$_SK_LIST_CONFIG"
cp "$_SK_LIST_CONFIG" "$FUNC_CONFIG_DIR/skills-list-config-before"

test_begin "skills-list-offline-json-matches-embedded-payload" "skills list hashes bundled bytes"
HOME="$_SK_LIST_ROOT/missing-home" XDG_CONFIG_HOME="$_SK_LIST_ROOT/missing-home" BZR_API_KEY='' \
  run_bzr --config "$_SK_LIST_CONFIG" --server-url http://127.0.0.1:9 skills list
if assert_success && assert_stderr_empty &&
  assert_raw_json '.schema_version' "4.0.27" &&
  python3 -I - "$REPO_ROOT/content/skills" "$BZR_STDOUT" <<'INVENTORY'
import hashlib
import json
from pathlib import Path
import struct
import sys

root = Path(sys.argv[1])
records = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
names = sorted(path.name for path in root.iterdir() if (path / "SKILL.md").is_file())
assert [record["name"] for record in records] == names
for record in records:
    assert set(record) == {"name", "description", "source_version", "source_commit", "sha256", "installations"}
    assert record["installations"] == []
    framed = bytearray()
    paths = sorted((root / record["name"]).rglob("*"),
                   key=lambda path: path.relative_to(root).as_posix())
    for path in paths:
        relative = path.relative_to(root)
        parts = relative.parts
        if (not path.is_file() or "__pycache__" in parts[:-1]
                or (len(parts) > 2 and parts[1] == "tests") or path.name.endswith(".pyc")):
            continue
        for value in (relative.as_posix().encode("utf-8"), path.read_bytes()):
            framed.extend(struct.pack(">Q", len(value)))
            framed.extend(value)
    assert record["sha256"] == hashlib.sha256(framed).hexdigest(), record["name"]
    frontmatter = (root / record["name"] / "SKILL.md").read_text(encoding="utf-8").split("\n")
    assert frontmatter[0] == "---"
    end = frontmatter.index("---", 1)
    descriptions = [line[len("description: "):] for line in frontmatter[1:end]
                    if line.startswith("description: ")]
    assert descriptions == [record["description"]]
INVENTORY
then
  cp "$BZR_STDOUT" "$_SK_LIST_EXPECTED"
  test_pass
else
  test_fail "bundled inventory differs from the independently framed payload"
fi

test_begin "skills-list-ndjson-preserves-records" "skills list NDJSON emits bare inventory records"
HOME="$_SK_LIST_ROOT/missing-home" BZR_API_KEY='' \
  run_bzr_raw --output ndjson --config "$_SK_LIST_CONFIG" skills list
if assert_success && assert_stderr_empty &&
  jq -se --slurpfile expected "$_SK_LIST_EXPECTED" '. == $expected[0]' "$BZR_STDOUT_RAW"; then
  test_pass
else
  test_fail "NDJSON differs from the bundled JSON inventory"
fi

test_begin "skills-list-table-preserves-offline-roots" "skills list preserves offline roots"
HOME="$_SK_LIST_ROOT/missing-home" BZR_API_KEY='' \
  run_bzr_raw --output table --config "$_SK_LIST_CONFIG" skills list
if assert_success && assert_stderr_empty &&
  grep -q 'SHA-256' "$BZR_STDOUT" && grep -q 'bzr-reference' "$BZR_STDOUT" &&
  cmp "$_SK_LIST_CONFIG" "$FUNC_CONFIG_DIR/skills-list-config-before" &&
  [[ $(find "$_SK_LIST_ROOT" -mindepth 1 | wc -l) -eq 1 ]]; then
  test_pass
else
  test_fail "listing changed an isolated root or omitted table fields"
fi

test_begin "skills-list-schema-published-credentialless" "skills list publishes schema"
run_bzr_raw --config "$_SK_LIST_CONFIG" schema skills-list
if assert_success && assert_stderr_empty &&
  cmp "$BZR_STDOUT_RAW" "$REPO_ROOT/schemas/skills-list.json"; then
  test_pass
else
  test_fail "published bundled-skill schema differs from its document"
fi
unset _SK_LIST_ROOT _SK_LIST_CONFIG _SK_LIST_EXPECTED

_SK_INSPECT="$FUNC_CONFIG_DIR/skills-inspect"
mkdir "$_SK_INSPECT"
_SK_INSPECT=$(cd "$_SK_INSPECT" && pwd -P)
run_bzr skills install --agent all --project "$_SK_INSPECT"
if ! assert_success; then
  test_fail "prepare isolated installed-skill inspection fixtures"
fi

_SK_MATCHED="$FUNC_CONFIG_DIR/skills-inspect-matched.json"
test_begin "skills-list-scoped-matching-content" "scoped list compares installed content"
BZR_API_KEY='' run_bzr --config "$FUNC_CONFIG_DIR/no-such-config" \
  skills list --agent all --project "$_SK_INSPECT"
if assert_success && assert_stderr_empty &&
  jq -e 'length > 0 and all(.[]; (.installations | length) == 2 and
    all(.installations[]; .status == "installed"))' "$BZR_STDOUT"; then
  cp "$BZR_STDOUT" "$_SK_MATCHED"
  test_pass
else
  test_fail "scoped list did not identify matching fixture payloads"
fi

printf 'foreign\n' >"$_SK_INSPECT/.agents/skills/bzr-bulk-triage/.bzr-skill-managed"
printf 'changed\n' >"$_SK_INSPECT/.agents/skills/bzr-dependency-analysis/SKILL.md"
python3 -I - "$_SK_INSPECT/.agents/skills/bzr-dry-run-confirm" <<'SKREMOVE'
from pathlib import Path
import shutil
import sys
shutil.rmtree(Path(sys.argv[1]))
SKREMOVE

_sk_inspection_snapshot() {
  python3 -I - "$_SK_INSPECT" "$1" <<'SKSNAP'
import hashlib
import json
from pathlib import Path
import sys
root = Path(sys.argv[1])
result = []
for path in sorted(root.rglob("*")):
    item = [path.relative_to(root).as_posix(), path.stat().st_mtime_ns]
    if path.is_file():
        item.append(hashlib.sha256(path.read_bytes()).hexdigest())
    result.append(item)
Path(sys.argv[2]).write_text(json.dumps(result), encoding="utf-8")
SKSNAP
}
_sk_inspection_snapshot "$FUNC_CONFIG_DIR/skills-inspect-before.json"

test_begin "skills-list-scoped-four-statuses-no-writes" "scoped list reports foreign and drift"
BZR_API_KEY='' run_bzr --config "$FUNC_CONFIG_DIR/no-such-config" \
  skills list --agent all --project "$_SK_INSPECT"
_sk_inspection_snapshot "$FUNC_CONFIG_DIR/skills-inspect-after.json"
if assert_success && assert_stderr_empty &&
  jq -e '[.[] | .installations[].status] | unique ==
    ["foreign","installed","missing","outdated"]' "$BZR_STDOUT" &&
  cmp "$FUNC_CONFIG_DIR/skills-inspect-before.json" "$FUNC_CONFIG_DIR/skills-inspect-after.json"; then
  cp "$BZR_STDOUT" "$FUNC_CONFIG_DIR/skills-inspect-observed.json"
  test_pass
else
  test_fail "scoped list omitted a status or changed its fixture roots"
fi

test_begin "skills-list-scoped-ndjson-and-table" "scoped list preserves output formats"
run_bzr_raw --output ndjson skills list --agent all --project "$_SK_INSPECT"
if assert_success && assert_stderr_empty &&
  jq -se --slurpfile expected "$FUNC_CONFIG_DIR/skills-inspect-observed.json" \
    '. == $expected[0]' "$BZR_STDOUT_RAW"; then
  run_bzr_raw --output table skills list --agent all --project "$_SK_INSPECT"
  if assert_success && assert_stderr_empty && grep -q 'foreign' "$BZR_STDOUT" &&
    grep -q 'outdated' "$BZR_STDOUT" && grep -q 'Destination' "$BZR_STDOUT"; then
    test_pass
  else
    test_fail "scoped table omitted installation observations"
  fi
else
  test_fail "scoped NDJSON differs from JSON records"
fi

test_begin "skills-list-scoped-global-missing-and-selector-errors" "scoped list preserves missing roots"
HOME="$_SK_INSPECT" BZR_API_KEY='' run_bzr skills list --agent claude --global
if assert_success && assert_stderr_empty &&
  jq -e 'all(.[]; .installations[0].layout == "claude" and
    .installations[0].status == "installed")' "$BZR_STDOUT"; then
  run_bzr skills list --agent all --project "$_SK_INSPECT/missing-root"
  if assert_success && [[ ! -e "$_SK_INSPECT/missing-root" ]] &&
    jq -e 'all(.[]; all(.installations[]; .status == "missing"))' "$BZR_STDOUT"; then
    run_bzr_raw skills list --agent all
    if assert_exit_code 2; then
      test_pass
    else test_fail "incomplete selectors were accepted"; fi
  else test_fail "missing inspection root was created or misreported"; fi
else test_fail "global inspection did not use the isolated HOME"; fi

test_begin "skills-list-linked-roots" "scoped list resolves a linked home or project only"
_SK_LINKED="$FUNC_CONFIG_DIR/skills-linked"
mkdir -p "$_SK_LINKED/real"
ln -s "$_SK_LINKED/real" "$_SK_LINKED/link"
_SK_LINKED_OK=1
run_bzr skills install --agent claude --project "$_SK_LINKED/link"
assert_success || _SK_LINKED_OK=0
_sk_linked_status() {
  assert_success && assert_stderr_empty && jq -e --arg status "$1" \
    'length > 0 and all(.[]; .installations[0].status == $status)' "$BZR_STDOUT" || _SK_LINKED_OK=0
}
BZR_API_KEY='' run_bzr skills list --agent claude --project "$_SK_LINKED/link"
_sk_linked_status installed
HOME="$_SK_LINKED/link" BZR_API_KEY='' run_bzr skills list --agent claude --global
_sk_linked_status installed
mv "$_SK_LINKED/real/.claude" "$_SK_LINKED/moved"
ln -s "$_SK_LINKED/moved" "$_SK_LINKED/real/.claude"
BZR_API_KEY='' run_bzr skills list --agent claude --project "$_SK_LINKED/link"
_sk_linked_status foreign
if [[ $_SK_LINKED_OK -eq 1 ]]; then
  test_pass
else
  test_fail "linked roots were not resolved, or a link below the root was followed"
fi
unset _SK_LINKED _SK_LINKED_OK
unset -f _sk_linked_status

test_begin "skills-list-non-unicode-root-exits-seven" "scoped list rejects unrepresentable roots"
_SK_INVALID_ROOT="$_SK_INSPECT/"$'invalid-\xff'
BZR_API_KEY='' run_bzr_raw skills list --agent codex --project "$_SK_INVALID_ROOT"
if assert_exit_code 7 && assert_stderr_contains "Unicode" &&
  [[ ! -e "$_SK_INVALID_ROOT" ]]; then
  test_pass
else
  test_fail "non-Unicode inspection root was accepted or created"
fi
unset _SK_INVALID_ROOT
unset _SK_INSPECT _SK_MATCHED
unset -f _sk_inspection_snapshot

DEPENDENCY_ANALYSIS_PAYLOAD=(
  SKILL.md
  reference/cycle.collection.json
  reference/presentation-report.md
  scripts/analyze.py
  scripts/collect.py
  scripts/render.py
)

RELEASE_READINESS_PAYLOAD=(
  SKILL.md
  reference/eval-cases.md
  reference/report-template.md
)

PROJECT_MANAGER_REPORTING_PAYLOAD=(
  SKILL.md
  assets/demo-prompt.txt
  assets/demo-report.md
  reference/artifact-safety.md
  reference/report-template.md
)

test_begin "skills-install-populates-both-project-layouts" "skills install populates both project layouts"
run_bzr skills install --agent all --project "$SKILLS_PROJECT"
if assert_success &&
  assert_json '.resource' "skills" &&
  assert_json '.action' "install" &&
  assert_json '.agent' "all" &&
  assert_json '.scope' "project" &&
  assert_json '.project' "$SKILLS_PROJECT_CANONICAL" &&
  assert_json '.destinations | length' "2" &&
  assert_json '.destinations[0].layout' "agents" &&
  assert_json '.destinations[1].layout' "claude" &&
  [[ -f "$SKILLS_PROJECT/.agents/skills/bzr-reference/reference/commands.md" ]] &&
  [[ -f "$SKILLS_PROJECT/.claude/skills/bzr-reference/reference/commands.md" ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "nested bundled files were not installed"
fi

test_begin "skills-dry-run-guard" "installed dry-run recipe guards the decision"
_sk_dry_run() (
  local skill="$SKILLS_PROJECT/.agents/skills/bzr-dry-run-confirm/SKILL.md"
  local id rc
  cmp "$REPO_ROOT/content/skills/bzr-dry-run-confirm/SKILL.md" "$skill" || return 1
  id=$(make_bug --marker needs-review --product FuncTestProd --component Backend \
    --summary preview --description preview --op-sys All --platform All)
  [[ $id =~ ^[1-9][0-9]*$ ]] || return 1
  mkdir -m 700 "$FUNC_CONFIG_DIR/preview-$id" || return 1
  cd "$FUNC_CONFIG_DIR/preview-$id" || return 1
  cat >recipe <<'SH'
bzr() {
  [[ $1 == bug && $3 == "$fixture" ]] || return 9
  case "$2" in
    view)
      echo view >>calls
      case "$scenario" in
        denied) return 3 ;;
        missing) "$BZR_BIN" --no-input "$@" | jq 'del(.data.last_change_time)'; return ;;
        skipped) "$BZR_BIN" --no-input "$@" | jq '.data.whiteboard = "held"'; return ;;
      esac
      "$BZR_BIN" --no-input "$@" || return 1
      if [[ $scenario == stale ]]; then
        # Cross a full second so Bugzilla can distinguish the two timestamps.
        sleep 1.1
        "$BZR_BIN" --no-input bug update "$3" --whiteboard changed >/dev/null || return 1
      fi
      ;;
    update)
      if [[ " $* " == *" --dry-run "* ]]; then
        echo preview >>calls
        case "$scenario" in
          mismatch) "$BZR_BIN" --no-input "$@" | jq '.data.ids = []'; return ;;
          payload) "$BZR_BIN" --no-input "$@" | jq '.data.changes.whiteboard = "other"'; return ;;
        esac
      else
        echo write >>calls
      fi
      "$BZR_BIN" --no-input "$@"
      ;;
  esac
}
SH
  awk '/^## The round-trip/ { section=1 }
    section && /^```bash$/ { code=1; next }
    code && /^```/ { exit }
    code { print }' "$skill" | sed "s/^id=42$/id=$id/" >>recipe || return 1
  rc=0
  fixture="$id" scenario="$1" bash recipe >out 2>err || rc=$?
  if [[ $rc != "$2" || ! -f calls || $(cat calls) != "$3" ]]; then
    echo "dry-run case $1 failed (exit $rc, expected $2 or a different call sequence)" >&2
    return 1
  fi
  "$BZR_BIN" --server public bug view "$id" --json |
    jq -e --arg value "$4" '.data.whiteboard == $value'
)
if _sk_dry_run success 0 $'view\npreview\nwrite' reviewed &&
  _sk_dry_run stale 14 $'view\npreview\nwrite' changed &&
  _sk_dry_run mismatch 1 $'view\npreview' needs-review &&
  _sk_dry_run payload 1 $'view\npreview' needs-review &&
  _sk_dry_run denied 3 view needs-review &&
  _sk_dry_run missing 4 view needs-review &&
  _sk_dry_run skipped 4 view needs-review; then
  test_pass
else
  test_fail "installed dry-run recipe violated the guarded update sequence"
fi
unset -f _sk_dry_run

test_begin "skills-bulk-guarded-update" "installed bulk recipe clears a confirmed change once"
_sk_bulk_update() (
  local skill="$SKILLS_PROJECT/.agents/skills/bzr-bulk-triage/SKILL.md"
  local id
  cmp "$REPO_ROOT/content/skills/bzr-bulk-triage/SKILL.md" "$skill" || return 1
  id=$(make_bug --product FuncTestProd --component Backend --summary bulk \
    --description bulk --op-sys All --platform All)
  [[ $id =~ ^[1-9][0-9]*$ ]] || return 1
  mkdir -m 700 "$FUNC_CONFIG_DIR/bulk" || return 1
  cd "$FUNC_CONFIG_DIR/bulk" || return 1
  # Limit all three installed blocks to this bug and a portable field change.
  cat >loops <<'SH'
set -euo pipefail
bzr() {
  if [[ $2 == update ]]; then echo "$3" >>calls; fi
  "$BZR_BIN" --no-input "$@"
}
SH
  awk '/^## 2\./ { section=2 } /^## 3\./ { section=3 } /^### / { exit }
    section && /^```/ { code=!code; if (code) block++; next }
    code && (section == 3 || block == 1) { print }' "$skill" |
    sed -e "s/--product Foo --status NEW/--id $id/" \
      -e "s/\.product == .*\.status == \"NEW\"/.id == $id/" \
      -e 's/--status ASSIGNED/--whiteboard bulk/g' >>loops || return 1
  bash loops || return 1
  [[ $(cat calls) == "$id"$'\n'"$id" && -z $(find sweep -type f) ]] || return 1
  if bash loops 2>repeat-error; then return 1; fi
  [[ $(cat calls) == "$id"$'\n'"$id" ]] || return 1
  "$BZR_BIN" --server public bug view "$id" --json | jq -e '.data.whiteboard == "bulk"'
)
if _sk_bulk_update; then
  test_pass
else
  test_fail "installed bulk recipe did not complete a single guarded change"
fi
unset -f _sk_bulk_update

test_begin "skills-find-related-workflow" "discover and link reports with the installed skill"
_sk_find_related() {
  local layout active other closed stamp
  local topic="relatedbridge$$x${RANDOM}"
  local create=(--product FuncTestProd --component Backend --description related
    --op-sys All --platform All --summary "$topic")
  for layout in .agents .claude; do
    cmp "$REPO_ROOT/content/skills/bzr-find-related/SKILL.md" \
      "$SKILLS_PROJECT/$layout/skills/bzr-find-related/SKILL.md" || return 1
  done
  active=$(make_bug "${create[@]}")
  other=$(make_bug "${create[@]}")
  closed=$(make_bug "${create[@]}")
  [[ $active && $other && $closed ]] || return 1

  run_bzr --no-input bug view "$closed"
  assert_success || return 1
  stamp=$(jq -er '.last_change_time' "$BZR_STDOUT") || return 1
  local duplicate=(bug dup "$closed" "$other" --expect-unchanged-since "$stamp")
  run_bzr --no-input --dry-run "${duplicate[@]}"
  assert_success && assert_json '.changes.dupe_of' "$other" || return 1
  run_bzr --no-input "${duplicate[@]}"
  assert_success || return 1

  run_bzr --no-input --server public bug possible-duplicates --id "$active"
  assert_success && assert_json "any(.[]; .id == $other)" true || return 1
  run_bzr --no-input --server public bug list --summary="$topic" --limit 25 \
    --fields id,summary,status,resolution,dupe_of
  assert_success &&
    assert_json "any(.[]; .id == $other and .resolution == \"\")" true &&
    assert_json "any(.[]; .id == $closed and .dupe_of == $other
      and .resolution == \"DUPLICATE\")" true || return 1

  run_bzr --no-input bug view "$active"
  assert_success || return 1
  stamp=$(jq -er '.last_change_time' "$BZR_STDOUT") || return 1
  local link=(bug update "$active" --depends-on-add "$other" --expect-unchanged-since "$stamp")
  run_bzr --no-input --dry-run "${link[@]}"
  assert_success && assert_json '.changes.depends_on.add[0]' "$other" || return 1
  run_bzr --no-input "${link[@]}"
  assert_success || return 1
  run_bzr --no-input --server public bug links "$active"
  assert_success && assert_json "any(.[]; .id == $other and .relation == \"depends_on\")" true
}
if _sk_find_related; then
  test_pass
else
  test_fail "could not verify installed skill and related bug workflow"
fi
unset -f _sk_find_related

test_begin "skills-install-omits-python-caches" "installed skills contain no Python caches"
if _SKILL_CACHES=$(find "$SKILLS_PROJECT" \( -type d -name __pycache__ \) -o \
  \( -type f -name '*.pyc' \)) && [[ -z $_SKILL_CACHES ]]; then
  test_pass
else
  test_fail "could not verify cache-free skills in both project layouts"
fi
unset _SKILL_CACHES

test_begin "reporting-runtimes-outside-checkout" "installed Python validation and reporting workflows work offline"
if BZR_BIN="$BZR_BIN" bash "$REPO_ROOT/agent-skills/tests/installed-runtime-test.sh"; then
  test_pass
else
  test_fail "installed reporting runtime workflow failed"
fi

test_begin "weekly-installed-strict-live-capture" "installed weekly validation consumes credentialless live captures"
_WR_DRIVER="$FUNC_CONFIG_DIR/weekly-live.sh"
cat >"$_WR_DRIVER" <<'WEEKLY'
#!/usr/bin/env bash
set -euo pipefail
binary=$1
scripts=$2
work=$3
url=$4
mkdir -m 700 "$work"
config="$work/config.toml"
"$binary" --config "$config" config set-server weekly --url "$url" >"$work/setup"
"$binary" --config "$config" query save weekly --product FuncTestProd \
  --exclude-fields status >"$work/saved"
"$binary" --config "$config" --json query show weekly >"$work/query"
sh "$scripts/validate-json.sh" "$work/query"
jq -se '.[0].data' -- "$work/query" >"$work/definition"
fingerprint=$(sh "$scripts/scope-fingerprint.sh" <"$work/definition")
"$binary" --config "$config" --json query run weekly --fields id,summary,status,resolution \
  --exclude-fields "" --limit 100 --paginate >"$work/bugs"
sh "$scripts/validate-json.sh" "$work/bugs"
jq -e '.data | length > 0' "$work/bugs" >/dev/null
"$binary" --config "$config" --json query show weekly >"$work/query-after"
cmp "$work/query" "$work/query-after"
mkdir -p "$work/report/.staging/valid" "$work/report/.staging/invalid"
current="$work/report/.staging/valid/snapshot.json"
jq -e --arg created_at 2026-08-28T12:00:00Z --arg server weekly --arg scope_label weekly \
  --arg scope_fingerprint "$fingerprint" --argjson fields '["id","summary","status","resolution"]' \
  --argjson rules '{}' -f "$scripts/build-snapshot.jq" -- "$work/bugs" >"$current"
[[ -s "$current" ]]
selection=0
sh "$scripts/select-baseline.sh" "$current" "$work/report/runs" '["id"]' \
  >"$work/selected" || selection=$?
[[ "$selection" -eq 1 && ! -s "$work/selected" ]]
sh "$scripts/validate-json.sh" "$current"
jq -ne --argjson previous null --slurpfile current "$current" --argjson required_fields '["id"]' \
  -f "$scripts/compare-snapshots.jq" >"$work/comparison"
jq -e '.baseline == true' "$work/comparison" >/dev/null
cp "$current" "$work/report/.staging/invalid/snapshot.json"
printf '\0' >>"$work/report/.staging/invalid/snapshot.json"
sh "$scripts/publish-run.sh" "$work/report" valid "$work/report/.staging/valid"
rejected=0
sh "$scripts/publish-run.sh" "$work/report" invalid "$work/report/.staging/invalid" \
  >"$work/rejected.out" 2>"$work/rejected.err" || rejected=$?
[[ "$rejected" -eq 2 && ! -e "$work/report/runs/invalid" ]]
[[ $(readlink "$work/report/latest") == runs/valid ]]
WEEKLY
if bash "$_WR_DRIVER" "$BZR_BIN" "$SKILLS_PROJECT/.agents/skills/bzr-weekly-status/scripts" \
  "$FUNC_CONFIG_DIR/weekly-live" "$BZ_URL"; then
  test_pass
else
  test_fail "credentialless live data failed installed validation/publication proof"
fi
unset _WR_DRIVER

test_begin "dependency-analysis-installation-contains-the-complete-payload" "dependency-analysis installation contains the complete payload"
_DA_INSTALLED_ROOT="$SKILLS_PROJECT/.agents/skills/bzr-dependency-analysis"
_DA_INSTALLED_EXPECTED="$FUNC_CONFIG_DIR/dependency-analysis-installed-expected.txt"
printf '%s\n' "${DEPENDENCY_ANALYSIS_PAYLOAD[@]}" | LC_ALL=C sort \
  >"$_DA_INSTALLED_EXPECTED"
_DA_INSTALLED_OK=1
for _DA_LAYOUT in .agents .claude; do
  _DA_LAYOUT_ROOT="$SKILLS_PROJECT/$_DA_LAYOUT/skills/bzr-dependency-analysis"
  _DA_INSTALLED_PATHS="$FUNC_CONFIG_DIR/dependency-analysis-${_DA_LAYOUT#*.}-paths.txt"
  (
    cd "$_DA_LAYOUT_ROOT" || exit 1
    find . -type f ! -name .bzr-skill-managed -print |
      sed 's#^\./##' | LC_ALL=C sort
  ) >"$_DA_INSTALLED_PATHS"
  cmp -s "$_DA_INSTALLED_EXPECTED" "$_DA_INSTALLED_PATHS" || _DA_INSTALLED_OK=0
done
if [[ $_DA_INSTALLED_OK -eq 1 ]]; then
  test_pass
else
  test_fail "installed dependency-analysis payload did not match the embedded contract"
fi

test_begin "release-readiness-installation-contains-the-complete-payload" "release-readiness installation contains the complete payload"
_RR_INSTALLED_EXPECTED="$FUNC_CONFIG_DIR/release-readiness-installed-expected.txt"
printf '%s\n' "${RELEASE_READINESS_PAYLOAD[@]}" | LC_ALL=C sort \
  >"$_RR_INSTALLED_EXPECTED"
_RR_INSTALLED_OK=1
for _RR_LAYOUT in .agents .claude; do
  _RR_LAYOUT_ROOT="$SKILLS_PROJECT/$_RR_LAYOUT/skills/bzr-release-readiness"
  _RR_INSTALLED_PATHS="$FUNC_CONFIG_DIR/release-readiness-${_RR_LAYOUT#*.}-paths.txt"
  (
    cd "$_RR_LAYOUT_ROOT" || exit 1
    find . -type f ! -name .bzr-skill-managed -print |
      sed 's#^\./##' | LC_ALL=C sort
  ) >"$_RR_INSTALLED_PATHS"
  cmp -s "$_RR_INSTALLED_EXPECTED" "$_RR_INSTALLED_PATHS" || _RR_INSTALLED_OK=0
done
if [[ $_RR_INSTALLED_OK -eq 1 ]]; then
  test_pass
else
  test_fail "installed release-readiness payload did not match the embedded contract"
fi

test_begin "project-manager-reporting-installation-contains-the-complete-payload" "project-manager reporting installation contains the complete payload"
_PM_INSTALLED_EXPECTED="$FUNC_CONFIG_DIR/project-manager-reporting-installed-expected.txt"
printf '%s\n' "${PROJECT_MANAGER_REPORTING_PAYLOAD[@]}" | LC_ALL=C sort \
  >"$_PM_INSTALLED_EXPECTED"
_PM_INSTALLED_OK=1
for _PM_LAYOUT in .agents .claude; do
  _PM_LAYOUT_ROOT="$SKILLS_PROJECT/$_PM_LAYOUT/skills/bzr-project-manager-reporting"
  _PM_INSTALLED_PATHS="$FUNC_CONFIG_DIR/project-manager-reporting-${_PM_LAYOUT#*.}-paths.txt"
  (
    cd "$_PM_LAYOUT_ROOT" || exit 1
    find . -type f ! -name .bzr-skill-managed -print |
      sed 's#^\./##' | LC_ALL=C sort
  ) >"$_PM_INSTALLED_PATHS"
  cmp -s "$_PM_INSTALLED_EXPECTED" "$_PM_INSTALLED_PATHS" || _PM_INSTALLED_OK=0
done
if [[ $_PM_INSTALLED_OK -eq 1 ]]; then
  test_pass
else
  test_fail "installed project-manager reporting payload did not match the embedded contract"
fi

test_begin "skills-install-excludes-repository-test-directories" "skills install excludes repository test directories"
if _SKILLS_TEST_DIRS=$(find "$SKILLS_PROJECT/.agents/skills" "$SKILLS_PROJECT/.claude/skills" \
  -mindepth 2 -maxdepth 2 -type d -name tests -print) && [[ -z $_SKILLS_TEST_DIRS ]]; then
  test_pass
else
  test_fail "unexpected repository test directories: $_SKILLS_TEST_DIRS"
fi
unset _SKILLS_TEST_DIRS

test_begin "skills-standalone-matches-binary" "standalone installer delivers the binary's skill inventory"
_SA_ROOT="$FUNC_CONFIG_DIR/standalone-skills"
mkdir "$_SA_ROOT"
if BZR_SKILL_DEST_ROOT="$_SA_ROOT" sh "$REPO_ROOT/agent-skills/install.sh" --agent standard \
  >/dev/null 2>&1 </dev/null &&
  _SA_STANDALONE=$(cd "$_SA_ROOT/.agents/skills" &&
    find . -type d -name __pycache__ -prune -o \
      -type f ! -name "*.pyc" ! -name .bzr-skill-managed -print | LC_ALL=C sort) &&
  _SA_BINARY=$(cd "$SKILLS_PROJECT/.agents/skills" && find . -type f ! -name .bzr-skill-managed |
    LC_ALL=C sort) &&
  [[ -n $_SA_BINARY && $_SA_STANDALONE == "$_SA_BINARY" ]]; then
  test_pass
else
  _SA_DIFF=$(diff <(printf '%s\n' "${_SA_STANDALONE:-}") <(printf '%s\n' "${_SA_BINARY:-}"))
  test_fail "standalone skill files differ from binary skill files: ${_SA_DIFF:0:400}"
fi
unset _SA_ROOT _SA_STANDALONE _SA_BINARY _SA_DIFF

test_begin "skills-install-idempotently-replaces-an-owned-skill" "skills install idempotently replaces an owned skill"
printf '\nlocal stale marker\n' >>"$SKILLS_PROJECT/.agents/skills/bzr-reference/SKILL.md"
run_bzr skills install --agent all --project "$SKILLS_PROJECT"
if assert_success &&
  ! grep -q "local stale marker" \
    "$SKILLS_PROJECT/.agents/skills/bzr-reference/SKILL.md" &&
  [[ $(jq -r '.destinations[0].installed | length' "$BZR_STDOUT") == "${#SKILLS_EXPECTED[@]}" ]] &&
  [[ $(jq -r '.destinations[1].installed | length' "$BZR_STDOUT") == "${#SKILLS_EXPECTED[@]}" ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "owned skill was not replaced from embedded payload"
fi

# A mount-free nested tree is replaced and its backup removed without a warning;
# mounted storage needs privileges the harness lacks, so the boundary arms are
# covered by fault injection in agent-skills/tests and src/skills tests (ADR 0149).
test_begin "skills-install-removes-a-mount-free-nested-backup" "skills install removes a mount-free nested backup"
_SK_TARGET="$SKILLS_PROJECT/.agents/skills/bzr-reference"
mkdir -p "$_SK_TARGET/local/deeper"
printf 'local bytes\n' >"$_SK_TARGET/local/deeper/file"
run_bzr skills install --agent standard --project "$SKILLS_PROJECT"
_SK_RESIDUE=$(find "$SKILLS_PROJECT/.agents/skills" -maxdepth 1 -name '.bzr-skill.*' | wc -l)
if assert_success &&
  [[ -f "$_SK_TARGET/SKILL.md" ]] &&
  [[ ! -e "$_SK_TARGET/local" ]] &&
  [[ ! -s "$BZR_STDERR" ]] &&
  [[ $((_SK_RESIDUE)) -eq 0 ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "nested managed tree left a backup or warning"
fi
unset _SK_RESIDUE _SK_TARGET

SKILLS_HOME="$FUNC_CONFIG_DIR/skills-home"
mkdir "$SKILLS_HOME"
SKILLS_HOME_CANONICAL=$(cd "$SKILLS_HOME" && pwd -P)
ORIGINAL_HOME=$HOME
export HOME="$SKILLS_HOME"
test_begin "skills-install-populates-isolated-global-layouts" "skills install populates isolated global layouts"
run_bzr skills install --agent all --global
export HOME="$ORIGINAL_HOME"
if assert_success &&
  assert_json '.scope' "global" &&
  assert_json '.project == null' "true" &&
  assert_json '.destinations[0].path' "$SKILLS_HOME_CANONICAL/.agents/skills" &&
  assert_json '.destinations[1].path' "$SKILLS_HOME_CANONICAL/.claude/skills" &&
  [[ -f "$SKILLS_HOME/.agents/skills/bzr-reference/reference/commands.md" ]] &&
  [[ -f "$SKILLS_HOME/.claude/skills/bzr-reference/reference/commands.md" ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "global nested bundled files were not installed"
fi

SKILLS_NDJSON="$FUNC_CONFIG_DIR/skills-ndjson"
SKILLS_NDJSON_EXPECTED="$FUNC_CONFIG_DIR/skills-ndjson-expected.json"
mkdir "$SKILLS_NDJSON"
SKILLS_NDJSON_CANONICAL=$(cd "$SKILLS_NDJSON" && pwd -P)
jq -n --arg project "$SKILLS_NDJSON_CANONICAL" --args '
  {
    resource: "skills",
    action: "install",
    agent: "all",
    scope: "project",
    project: $project,
    destinations: [
      {
        layout: "agents",
        path: ($project + "/.agents/skills"),
        installed: $ARGS.positional
      },
      {
        layout: "claude",
        path: ($project + "/.claude/skills"),
        installed: $ARGS.positional
      }
    ]
  }
' "${SKILLS_EXPECTED[@]}" >"$SKILLS_NDJSON_EXPECTED"
test_begin "skills-install-emits-one-bare-complete-ndjson-object" "skills install emits one bare, complete NDJSON object"
run_bzr_raw --output ndjson skills install --agent all --project "$SKILLS_NDJSON"
if assert_success &&
  assert_ndjson_line_count 1 &&
  jq -e --slurpfile expected "$SKILLS_NDJSON_EXPECTED" \
    '. == $expected[0]' "$BZR_STDOUT" >/dev/null; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "NDJSON skill result did not match the contract"
fi

SKILLS_FOREIGN="$FUNC_CONFIG_DIR/skills-foreign"
SKILLS_FOREIGN_BEFORE="$FUNC_CONFIG_DIR/skills-foreign-before"
mkdir -p "$SKILLS_FOREIGN/.agents/skills/bzr-reference"
printf 'foreign bytes\n' >"$SKILLS_FOREIGN/.agents/skills/bzr-reference/keep.txt"
cat >"$SKILLS_FOREIGN/.agents/skills/bzr-reference/.bzr-skill-managed" <<'EOF'
managed-by: somebody-else
installed-skill: bzr-reference
source-version: foreign
source-commit: foreign
EOF
cp -R "$SKILLS_FOREIGN/.agents" "$SKILLS_FOREIGN_BEFORE"
test_begin "skills-install-refuses-and-preserves-a-foreign-skill" "skills install refuses and preserves a foreign skill"
run_bzr skills install --agent codex --project "$SKILLS_FOREIGN"
if assert_failure &&
  [[ ! -s "$BZR_STDOUT_RAW" ]] &&
  diff -r "$SKILLS_FOREIGN_BEFORE" "$SKILLS_FOREIGN/.agents" >/dev/null; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "foreign skill changed during refusal"
fi

# A preview reports the same decisions without a write, a lock or credentials.
_SK_PREVIEW="$FUNC_CONFIG_DIR/skills-preview"
mkdir "$_SK_PREVIEW"
_sk_preview_snapshot() {
  python3 -I - "$1" >"$2" <<'SKPREVIEW'
from pathlib import Path
import sys
root = Path(sys.argv[1])
for path in [root, *sorted(root.rglob("*"))]:
    state = path.lstat()
    print(path.relative_to(root), oct(state.st_mode), state.st_mtime_ns,
          path.read_bytes().hex() if path.is_file() else "")
SKPREVIEW
}
# _sk_preview <project> <format> <expected-exit>: the preview must change nothing.
_sk_preview() {
  _sk_preview_snapshot "$1" "$FUNC_CONFIG_DIR/skills-preview-before"
  BZR_API_KEY='' run_bzr_raw --output "$2" --config "$SKILLS_BAD_CONFIG" \
    skills install --agent all --project "$1" --dry-run
  _sk_preview_snapshot "$1" "$FUNC_CONFIG_DIR/skills-preview-after"
  assert_exit_code "$3" &&
    cmp "$FUNC_CONFIG_DIR/skills-preview-before" "$FUNC_CONFIG_DIR/skills-preview-after"
}
SKILLS_BAD_CONFIG="$FUNC_CONFIG_DIR/skills-malformed-config.toml"
printf 'not = [valid toml\n' >"$SKILLS_BAD_CONFIG"

test_begin "skills-install-preview-new-project" "skills install --dry-run plans creation and creates nothing"
if _sk_preview "$_SK_PREVIEW" json 0 && assert_stderr_empty &&
  jq -e '.action == "dry-run" and .refused == false and
    ([.destinations[].layout] == ["agents", "claude"]) and
    all(.destinations[]; .action == "create" and .reason == null and
      ([.unverified[].check] | index("write-access") != null) and
      all(.skills[]; .action == "create"))' "$BZR_STDOUT" >/dev/null &&
  [[ -z $(ls -A "$_SK_PREVIEW") ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "new-project preview was wrong or wrote below the project"
fi

test_begin "skills-install-preview-managed-copy" "skills install --dry-run plans replacement and keeps local edits"
run_bzr skills install --agent all --project "$_SK_PREVIEW"
printf 'local edit\n' >>"$_SK_PREVIEW/.agents/skills/bzr-reference/SKILL.md"
if assert_success && _sk_preview "$_SK_PREVIEW" ndjson 0 && assert_ndjson_line_count 1 &&
  jq -e --argjson skills "${#SKILLS_EXPECTED[@]}" \
    '.refused == false and all(.destinations[]; .action == "use" and
      (.skills | length) == $skills and all(.skills[]; .action == "replace"))' \
    "$BZR_STDOUT" >/dev/null; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "managed-copy preview was wrong or changed the copy"
fi

test_begin "skills-install-preview-foreign-skill" "skills install --dry-run reports a refusal and exits as the install"
if _sk_preview "$SKILLS_FOREIGN" json 10 && assert_stderr_contains "nothing was written" &&
  jq -e '.refused == true and .destinations[0].action == "use" and
    ([.destinations[].skills[] | select(.action == "refuse") | .name] == ["bzr-reference"]) and
    any(.destinations[0].skills[]; .reason != null and (.reason | contains("foreign")))' \
    "$BZR_STDOUT" >/dev/null &&
  _sk_preview "$SKILLS_FOREIGN" table 10 && grep -q 'refuse' "$BZR_STDOUT_RAW" &&
  grep -q 'would stop without installing' "$BZR_STDOUT_RAW"; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "foreign-skill preview was wrong or changed the tree"
fi

test_begin "skills-install-preview-schema-and-list" "preview schema is published and skills list has no preview"
run_bzr_raw schema skills-install-preview
if assert_success &&
  cmp "$BZR_STDOUT_RAW" "$REPO_ROOT/schemas/skills-install-preview.json"; then
  run_bzr skills list --dry-run
  if assert_exit_code 7 && [[ ! -s "$BZR_STDOUT_RAW" ]]; then test_pass; fi
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "published preview schema differs from its document"
fi
unset _SK_PREVIEW
unset -f _sk_preview _sk_preview_snapshot

SKILLS_FILE="$FUNC_CONFIG_DIR/skills-regular-file"
mkdir -p "$SKILLS_FILE/.agents/skills"
printf 'preserve me\n' >"$SKILLS_FILE/.agents/skills/bzr-reference"
test_begin "skills-install-preserves-regular-file-target" "skills install preserves a regular-file target"
run_bzr skills install --agent codex --project "$SKILLS_FILE"
if assert_failure &&
  [[ -f "$SKILLS_FILE/.agents/skills/bzr-reference" ]] &&
  [[ $(cat "$SKILLS_FILE/.agents/skills/bzr-reference") == "preserve me" ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "regular-file target changed during refusal"
fi

test_begin "skills-install-checks-inheritable-macos-acls" "skills install warns and completes on a shared macOS destination"
if [[ $(uname -s) != Darwin ]]; then
  test_skip "macOS extended ACLs only"
else
  SKILLS_ACL_PROJECT="$FUNC_CONFIG_DIR/skills-macos-acl"
  SKILLS_ACL_DEST="$SKILLS_ACL_PROJECT/.agents/skills"
  mkdir -p "$SKILLS_ACL_DEST"
  chmod +a 'everyone allow write,file_inherit,directory_inherit' "$SKILLS_ACL_DEST"
  run_bzr skills install --agent standard --project "$SKILLS_ACL_PROJECT" --dry-run
  _SK_PREVIEW_WARNINGS=$(grep -c 'warning: other principals can modify' "$BZR_STDERR" || true)
  run_bzr skills install --agent standard --project "$SKILLS_ACL_PROJECT"
  if assert_success && [[ $_SK_PREVIEW_WARNINGS == 1 ]] &&
    [[ $(grep -c 'warning: other principals can modify skills installed at' "$BZR_STDERR") == 1 ]] &&
    [[ -f "$SKILLS_ACL_DEST/bzr-reference/SKILL.md" ]] &&
    grep -Fq 'bzr-reference' "$BZR_STDOUT_RAW"; then
    test_pass
  else
    [[ $FAIL_COUNT -gt 0 ]] || test_fail "shared destination install did not complete with one warning"
  fi
  chmod -N "$SKILLS_ACL_DEST"
fi

SKILLS_SYMLINK="$FUNC_CONFIG_DIR/skills-symlink"
SKILLS_SYMLINK_TARGET="$FUNC_CONFIG_DIR/skills-symlink-target"
mkdir "$SKILLS_SYMLINK" "$SKILLS_SYMLINK_TARGET"
ln -s "$SKILLS_SYMLINK_TARGET" "$SKILLS_SYMLINK/.agents"
test_begin "skills-install-refuses-a-symlinked-destination-component" "skills install refuses a symlinked destination component"
run_bzr skills install --agent codex --project "$SKILLS_SYMLINK"
if assert_failure &&
  [[ ! -s "$BZR_STDOUT_RAW" ]] &&
  [[ -L "$SKILLS_SYMLINK/.agents" ]] &&
  [[ -z $(ls -A "$SKILLS_SYMLINK_TARGET") ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "symlink destination was followed or modified"
fi

SKILLS_NO_CONFIG="$FUNC_CONFIG_DIR/skills-no-config"
SKILLS_BAD_CONFIG_BEFORE="$FUNC_CONFIG_DIR/skills-malformed-config-before.toml"
mkdir "$SKILLS_NO_CONFIG"
cp "$SKILLS_BAD_CONFIG" "$SKILLS_BAD_CONFIG_BEFORE"
test_begin "skills-install-ignores-and-preserves-malformed-bugzilla-config" "skills install ignores and preserves malformed Bugzilla config"
run_bzr --config "$SKILLS_BAD_CONFIG" skills install \
  --agent standard --project "$SKILLS_NO_CONFIG"
if assert_success &&
  cmp -s "$SKILLS_BAD_CONFIG_BEFORE" "$SKILLS_BAD_CONFIG" &&
  [[ -f "$SKILLS_NO_CONFIG/.agents/skills/bzr-reference/SKILL.md" ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "local install consulted or changed Bugzilla config"
fi

test_begin "skills-install-refuses-an-omitted-scope-without-stdout" "skills install refuses an omitted scope without stdout"
run_bzr skills install --agent all
if assert_exit_code 7 && [[ ! -s "$BZR_STDOUT_RAW" ]]; then
  test_pass
else
  [[ $FAIL_COUNT -gt 0 ]] || test_fail "missing scope emitted stdout"
fi

test_begin "installed-cycle-fixture-analyzes-and-renders-deterministically" "installed cycle fixture analyzes and renders deterministically"
_DA_TEST_FIXTURES="$REPO_ROOT/content/skills/bzr-dependency-analysis/tests/fixtures"
_DA_CYCLE_COLLECTION="$_DA_INSTALLED_ROOT/reference/cycle.collection.json"
_DA_CYCLE_EXPECTED="$_DA_TEST_FIXTURES/cycle.analysis.json"
_DA_CYCLE_ANALYSIS="$FUNC_CONFIG_DIR/dependency-cycle.analysis.json"
_DA_CYCLE_REPORT="$FUNC_CONFIG_DIR/dependency-cycle.md"
_DA_CYCLE_DIAGRAM="$FUNC_CONFIG_DIR/dependency-cycle.mmd"
if python3 "$_DA_INSTALLED_ROOT/scripts/analyze.py" \
  --input "$_DA_CYCLE_COLLECTION" --allow-partial \
  --output "$_DA_CYCLE_ANALYSIS" &&
  cmp -s "$_DA_CYCLE_EXPECTED" "$_DA_CYCLE_ANALYSIS" &&
  python3 "$_DA_INSTALLED_ROOT/scripts/render.py" \
    --input "$_DA_CYCLE_ANALYSIS" --format markdown \
    --output "$_DA_CYCLE_REPORT" &&
  python3 "$_DA_INSTALLED_ROOT/scripts/render.py" \
    --input "$_DA_CYCLE_ANALYSIS" --format mermaid \
    --output "$_DA_CYCLE_DIAGRAM" &&
  jq -e '.components | any(.cyclic == true)' "$_DA_CYCLE_ANALYSIS" >/dev/null &&
  grep -q 'Cycle impediments: c0001' "$_DA_CYCLE_REPORT" &&
  grep -q 'cyclic=true' "$_DA_CYCLE_DIAGRAM"; then
  test_pass
else
  test_fail "installed cycle fixture pipeline did not preserve cycle evidence"
fi

test_begin "installed-collector-replay-feeds-installed-analyzer-and-renderers" "installed collector replay feeds installed analyzer and renderers"
_DA_REPLAY_POLICY="$_DA_TEST_FIXTURES/alias-collapse.policy.json"
_DA_REPLAY_EXPECTED="$_DA_TEST_FIXTURES/alias-collapse.expected.json"
_DA_REPLAY_RUNNER="$_DA_TEST_FIXTURES/recording_runner.py"
_DA_REPLAY_SCENARIO="$FUNC_CONFIG_DIR/dependency-replay.scenario.json"
_DA_REPLAY_LOG="$FUNC_CONFIG_DIR/dependency-replay.commands.ndjson"
_DA_REPLAY_COLLECTION="$FUNC_CONFIG_DIR/dependency-replay.collection.json"
_DA_REPLAY_ANALYSIS="$FUNC_CONFIG_DIR/dependency-replay.analysis.json"
_DA_REPLAY_REPORT="$FUNC_CONFIG_DIR/dependency-replay.md"
_DA_REPLAY_DIAGRAM="$FUNC_CONFIG_DIR/dependency-replay.mmd"
jq -n '{
  responses: [{
    argv: [
      "--server", "primary", "--json", "bug", "list",
      "--id", "10",
      "--limit", "1", "--offset", "0", "--fields", "id",
      "--sort", "bug_id", "--order", "asc"
    ],
    exit_code: 0,
    stdout: {schema_version: "4.0.0", data: []}
  }, {
    argv: [
      "--server", "primary", "--json", "bug", "view", "delivery",
      "--fields",
      "id,summary,status,resolution,assigned_to,last_change_time,blocks,depends_on"
    ],
    exit_code: 0,
    stdout: {
      schema_version: "4.0.0",
      data: {
        assigned_to: null,
        blocks: [],
        depends_on: [11],
        id: 10,
        last_change_time: "2026-08-27T12:00:00Z",
        resolution: null,
        status: "NEW",
        summary: "Delivery"
      }
    }
  }]
}' >"$_DA_REPLAY_SCENARIO"
_DA_REPLAY_OK=1
BZR_DEPENDENCY_RUNNER_SCENARIO="$_DA_REPLAY_SCENARIO" \
  BZR_DEPENDENCY_RUNNER_LOG="$_DA_REPLAY_LOG" \
  python3 "$_DA_INSTALLED_ROOT/scripts/collect.py" \
  --policy "$_DA_REPLAY_POLICY" --output "$_DA_REPLAY_COLLECTION" \
  --runner "$_DA_REPLAY_RUNNER" \
  --analysis-timestamp "2026-08-28T12:00:00Z" || _DA_REPLAY_OK=0
python3 "$_DA_INSTALLED_ROOT/scripts/analyze.py" \
  --input "$_DA_REPLAY_COLLECTION" --allow-partial \
  --output "$_DA_REPLAY_ANALYSIS" || _DA_REPLAY_OK=0
python3 "$_DA_INSTALLED_ROOT/scripts/render.py" \
  --input "$_DA_REPLAY_ANALYSIS" --format markdown \
  --output "$_DA_REPLAY_REPORT" || _DA_REPLAY_OK=0
python3 "$_DA_INSTALLED_ROOT/scripts/render.py" \
  --input "$_DA_REPLAY_ANALYSIS" --format mermaid \
  --output "$_DA_REPLAY_DIAGRAM" || _DA_REPLAY_OK=0
if [[ $_DA_REPLAY_OK -eq 1 ]] &&
  cmp -s "$_DA_REPLAY_EXPECTED" "$_DA_REPLAY_COLLECTION" &&
  jq -s -e 'length == 2 and .[0] == [
      "--server", "primary", "--json", "bug", "list",
      "--id", "10",
      "--limit", "1", "--offset", "0", "--fields", "id",
      "--sort", "bug_id", "--order", "asc"
    ] and .[1] == [
      "--server", "primary", "--json", "bug", "view", "delivery",
      "--fields",
      "id,summary,status,resolution,assigned_to,last_change_time,blocks,depends_on"
    ]' "$_DA_REPLAY_LOG" >/dev/null &&
  jq -e '
      .status == "partial" and .edges == [] and (.nodes | length) == 1 and
      .nodes[0].id == 10 and .nodes[0].server == "primary" and
      .nodes[0].requested_aliases == ["delivery"]
    ' "$_DA_REPLAY_ANALYSIS" >/dev/null &&
  grep -q 'primary#10' "$_DA_REPLAY_REPORT" &&
  grep -q 'primary&#35;10' "$_DA_REPLAY_DIAGRAM"; then
  test_pass
else
  test_fail "installed collect-to-render replay did not match its fixture oracle"
fi

unset DEPENDENCY_ANALYSIS_PAYLOAD _DA_CYCLE_ANALYSIS _DA_CYCLE_COLLECTION
unset _DA_CYCLE_DIAGRAM _DA_CYCLE_EXPECTED _DA_CYCLE_REPORT _DA_INSTALLED_EXPECTED
unset _DA_INSTALLED_OK _DA_INSTALLED_PATHS _DA_INSTALLED_ROOT _DA_LAYOUT _DA_LAYOUT_ROOT
unset _DA_REPLAY_ANALYSIS _DA_REPLAY_COLLECTION _DA_REPLAY_DIAGRAM
unset _DA_REPLAY_EXPECTED _DA_REPLAY_LOG _DA_REPLAY_OK _DA_REPLAY_POLICY
unset _DA_REPLAY_REPORT _DA_REPLAY_RUNNER _DA_REPLAY_SCENARIO _DA_TEST_FIXTURES
unset RELEASE_READINESS_PAYLOAD _RR_INSTALLED_EXPECTED _RR_INSTALLED_OK
unset _RR_INSTALLED_PATHS _RR_LAYOUT _RR_LAYOUT_ROOT

echo ""

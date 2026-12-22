#!/usr/bin/env bash
# Prove runtime delivery without a checkout, installed test fixtures, or a Bugzilla service.
set -euo pipefail

TEST_ROOT=$(cd -- "$(dirname -- "$0")" && pwd -P)
BZR_BIN=${BZR_BIN:?installed runtime test requires an absolute BZR_BIN}
WORK=$(mktemp -d /tmp/bzr-installed-runtime.XXXXXX)
trap 'chmod -R u+rwx "$WORK"; rm -r "$WORK"' EXIT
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
  printf '{"schema_version":"4.0.0","data":[{"id":1}]}\n'
  ;;
"--server primary --json bug view 1 --fields $fields")
  cat <<'JSON'
{"schema_version":"4.0.0","data":{"id":1,"summary":"Installed <runtime>",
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

# Exercise the copied CLI projection; only the HTTP boundary is mocked.
python3 - "$WORK/bzr" "$WORK/projection.toml" "$weekly" <<'PYTHON'
import json
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit


offsets = []


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/rest/version":
            data = {"version": "5.2"}
        elif path == "/rest/bug":
            offset = int(parse_qs(urlsplit(self.path).query).get("offset", ["0"])[0])
            offsets.append(offset)
            rows = [
                {
                    "id": bug_id,
                    "summary": "Projection",
                    "status": "NEW",
                    "resolution": "",
                    "cf_release": "1.0",
                }
                for bug_id in (1, 2, 3)
            ]
            data = {"bugs": rows[offset : offset + 1]}
        else:
            self.send_error(500, "unexpected fixture request")
            return
        payload = json.dumps(data).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, format: str, *args: object) -> None:
        pass


binary, config, scripts = sys.argv[1:]
server = HTTPServer(("127.0.0.1", 0), Handler)
thread = threading.Thread(target=server.serve_forever, daemon=True)
thread.start()
Path(config).write_text(
    f'default_server="fixture"\n[servers.fixture]\nurl="http://127.0.0.1:{server.server_port}"\n'
    'api_mode="rest"\nserver_version="5.2"\n',
    encoding="utf-8",
)


def cli(*args):
    result = subprocess.run(
        [binary, "--config", config, "--json", *args],
        check=True,
        capture_output=True,
        text=True,
        timeout=15,
    )
    return json.loads(result.stdout)["data"]


try:
    for index, (exclusion, omitted_keys) in enumerate(
        (("status", {"status"}), ("assignee,cf_release", {"assigned_to", "cf_release"}))
    ):
        name = f"excluded-{index}"
        subprocess.run(
            [
                binary,
                "--config",
                config,
                "query",
                "save",
                name,
                "--product",
                "Example",
                "--exclude-fields",
                exclusion,
            ],
            check=True,
            capture_output=True,
            timeout=15,
        )
        before = cli("query", "show", name)
        fields = "id,summary,status,resolution,assigned_to,cf_release"
        omitted = cli(
            "query", "run", name, "--fields", fields, "--limit", "100", "--paginate"
        )
        assert not omitted_keys.intersection(omitted[0]), omitted
        rows = cli(
            "query",
            "run",
            name,
            "--fields",
            fields,
            "--exclude-fields",
            "",
            "--limit",
            "100",
            "--paginate",
        )
        assert set(rows[0]) == set(fields.split(",")), rows
        assert [row["id"] for row in rows] == [1, 2, 3], rows
        assert offsets[-4:] == [0, 1, 2, 3], offsets
        capture = Path(config).with_suffix(".json")
        capture.write_text(json.dumps({"data": rows}), encoding="utf-8")
        subprocess.run(
            ["sh", str(Path(scripts) / "validate-json.sh"), str(capture)], check=True
        )
        built = subprocess.run(
            [
                "jq",
                "-e",
                "--arg",
                "created_at",
                "2026-08-28T12:00:00Z",
                "--arg",
                "server",
                "fixture",
                "--arg",
                "scope_label",
                "projection",
                "--arg",
                "scope_fingerprint",
                "a" * 64,
                "--argjson",
                "fields",
                json.dumps(fields.split(",")),
                "--argjson",
                "rules",
                "{}",
                "-f",
                str(Path(scripts) / "build-snapshot.jq"),
                str(capture),
            ],
            check=True,
            capture_output=True,
            text=True,
        )
        assert set(json.loads(built.stdout)["bugs"]) == {"1", "2", "3"}
        assert cli("query", "show", name) == before
finally:
    server.shutdown()
    thread.join()
    server.server_close()
PYTHON

fingerprint_capture() {
  local input=$1
  case "$input" in /*) ;; *) input=./$input ;; esac
  [[ -f "$weekly/validate-json.sh" && -r "$weekly/validate-json.sh" ]] || return 4
  sh "$weekly/validate-json.sh" "$input" || return $?
  jq -se 'if length == 1 and (.[0] | type == "object") and
      (.[0].data | type == "object") then .[0].data
    else error("query show must contain exactly one definition object") end' \
    -- "$input" >"$WORK/definition.json" || return $?
  sh "$weekly/scope-fingerprint.sh" <"$WORK/definition.json"
}

# Local real CLI output exercises the envelope boundary without contacting Bugzilla.
for name in before after; do
  "$WORK/bzr" --config "$WORK/config.toml" query save "$name" \
    --product Example --status NEW >"$WORK/save-$name.json"
  "$WORK/bzr" --config "$WORK/config.toml" query show "$name" --json >"$WORK/query.json"
  fingerprint_capture "$WORK/query.json" >"$WORK/fingerprint-$name"
done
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
  if fingerprint_capture "$WORK/capture.json" >"$WORK/rejected-fingerprint" \
    2>"$WORK/capture.err"; then
    printf 'invalid query capture became a scope identity: %s\n' "$capture" >&2
    exit 1
  fi
  [[ ! -s "$WORK/rejected-fingerprint" ]]
done
cmp "$WORK/fingerprint-before" "$WORK/fingerprint-after"
# The installed capture recipe refuses an imported paging offset before any collection.
printf '%s\n' 'default_server="imported"' '[servers.imported]' \
  'url="https://bugzilla.example.test"' 'api_mode="rest"' 'server_version="5.2"' \
  >"$WORK/import.toml"
"$WORK/bzr" --config "$WORK/import.toml" query save offset-import \
  --from-url 'https://bugzilla.example.test/buglist.cgi?product=Example&offset=2' >/dev/null
cp "$WORK/import.toml" "$WORK/import-saved.toml"
"$WORK/bzr" --config "$WORK/import.toml" query show offset-import --json >"$WORK/offset-query.json"
python3 - "$weekly/../SKILL.md" "$WORK/installed-capture.sh" <<'PYTHON'
import re
import sys
from pathlib import Path

text = Path(sys.argv[1]).read_text()
match = re.search(r"^fingerprint_capture\(\) \{\n.*?^\}", text, re.M | re.S)
assert match is not None
Path(sys.argv[2]).write_text(match.group(0) + "\n")
PYTHON
offset_exit=0
(
  export SKILL_ROOT=${weekly%/scripts} VALIDATOR="$weekly/validate-json.sh"
  export QUERY_DEFINITION="$WORK/offset-definition.json"
  # shellcheck source=/dev/null
  source "$WORK/installed-capture.sh"
  fingerprint_capture "$WORK/offset-query.json"
) >"$WORK/offset-fingerprint" 2>"$WORK/offset.err" || offset_exit=$?
[[ "$offset_exit" -ne 0 && ! -s "$WORK/offset-fingerprint" ]]
grep -q 'paging offset' "$WORK/offset.err"
cmp "$WORK/import.toml" "$WORK/import-saved.toml"
fingerprint=$(cat "$WORK/fingerprint-before")
snapshot_root="$PWD/snapshots"
mkdir -p "$snapshot_root/.staging"
required_fields='["id","summary","status","resolution"]'

build_snapshot() {
  local input=$1
  case "$input" in /*) ;; *) input=./$input ;; esac
  [[ -f "$weekly/validate-json.sh" && -r "$weekly/validate-json.sh" ]] || return 4
  sh "$weekly/validate-json.sh" "$input" || return $?
  jq -e --arg created_at "$2" --arg server primary --arg scope_label weekly \
    --arg scope_fingerprint "$fingerprint" \
    --argjson fields "$required_fields" \
    --argjson rules '{"terminal_statuses":["RESOLVED"]}' \
    -f "$weekly/build-snapshot.jq" -- "$input"
}

snapshot() {
  local stage="$snapshot_root/.staging/$1"
  mkdir "$stage"
  jq -n --arg status "$3" --arg resolution "$4" '{schema_version:"3.0.10",data:[{
    id:1,summary:"=formula",status:$status,resolution:$resolution
  }]}' >"$WORK/bugs.json"
  build_snapshot "$WORK/bugs.json" "$2" >"$stage/snapshot.json"
  [[ -s "$stage/snapshot.json" ]] || return 2
  jq -e '.fields == (.bugs["1"] | keys | sort)' "$stage/snapshot.json" >/dev/null
  printf '# Weekly report\n' >"$stage/report.md"
}

compare_snapshot() {
  local current=$1 output=$2 selected selection_exit=0
  [[ -f "$weekly/validate-json.sh" && -r "$weekly/validate-json.sh" ]] || return 4
  sh "$weekly/validate-json.sh" "$current" || return $?
  local diagnostics="${current%/*}/.baseline-errors"
  selected=$(sh "$weekly/select-baseline.sh" "$current" "$snapshot_root/runs" \
    "$required_fields" 2>"$diagnostics") || selection_exit=$?
  case "$selection_exit" in
  0)
    sh "$weekly/validate-json.sh" "$selected" || return $?
    set -- --slurpfile previous "$selected"
    ;;
  1) set -- --argjson previous null ;;
  *) return "$selection_exit" ;;
  esac
  rm -- "$diagnostics"
  jq -ne "$@" --slurpfile current "$current" \
    --argjson required_fields "$required_fields" \
    -f "$weekly/compare-snapshots.jq" >"$output"
}

cd /
snapshot .before 2026-08-21T12:00:00Z NEW ''
compare_snapshot "$snapshot_root/.staging/.before/snapshot.json" "$WORK/baseline.json"
jq -e '.baseline == true' "$WORK/baseline.json" >/dev/null
sh "$weekly/publish-run.sh" "$snapshot_root" .before "$snapshot_root/.staging/.before"
snapshot after 2026-08-28T12:00:00Z RESOLVED FIXED
current="$snapshot_root/.staging/after/snapshot.json"
compare_snapshot "$current" "$WORK/comparison.json"
jq -e '.baseline == false and .newly_resolved == ["1"]' "$WORK/comparison.json" >/dev/null

for kind in malformed empty whitespace null multiple fields duplicate date \
  rule nul nul-incompatible false-version false-id newline-fingerprint newline-field; do
  mkdir "$snapshot_root/runs/.broken"
  broken="$snapshot_root/runs/.broken/snapshot.json"
  case "$kind" in
  malformed) printf '{"truncated":' >"$broken" ;;
  empty) : >"$broken" ;;
  whitespace) printf ' \n' >"$broken" ;;
  null) printf 'null\n' >"$broken" ;;
  multiple) cat "$current" "$current" >"$broken" ;;
  fields) jq '.fields += ["priority"]' "$current" >"$broken" ;;
  duplicate) jq '.rules.terminal_statuses=["NEW","NEW"]' "$current" >"$broken" ;;
  date) jq '.created_at="2026-02-30T00:00:00Z"' "$current" >"$broken" ;;
  nul) {
    cat "$current"
    printf '\0truncated snapshot'
  } >"$broken" ;;
  nul-incompatible)
    {
      jq '.scope_fingerprint="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"' \
        "$current"
      printf '\0truncated snapshot'
    } >"$broken"
    ;;
  false-version) jq '.bzr_schema_version=false' "$current" >"$broken" ;;
  false-id) jq '.limitations=[{id:false,reason:"unknown"}]' "$current" >"$broken" ;;
  newline-fingerprint) jq '.scope_fingerprint += "\n"' "$current" >"$broken" ;;
  newline-field) jq '.fields += ["cf_bad\n"] | .bugs[]["cf_bad\n"]=null' "$current" >"$broken" ;;
  rule) jq '.rules.stale_after_days=10' "$current" >"$broken" ;;
  esac
  for history in mixed damaged-only; do
    [[ "$history" != damaged-only ]] || mv "$snapshot_root/runs/.before" "$WORK/readable-baseline"
    if compare_snapshot "$current" "$WORK/invalid-comparison.json"; then
      printf 'damaged history allowed publication: %s\n' "$kind" >&2
      exit 1
    else
      [[ $? -eq 2 ]]
    fi
    [[ -s "${current%/*}/.baseline-errors" ]]
    [[ ! -e "$WORK/invalid-comparison.json" && ! -e "$snapshot_root/runs/after" ]]
    [[ $(readlink "$snapshot_root/latest") == runs/.before ]]
  done
  mv "$WORK/readable-baseline" "$snapshot_root/runs/.before"
  mv "$snapshot_root/runs/.broken" "$WORK/damaged-$kind"
done
mkdir -p "$WORK/error-history/a" "$WORK/error-history/z"
jq '.scope_fingerprint="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"' \
  "$current" >"$WORK/error-history/a/snapshot.json"
printf '{' >"$WORK/error-history/z/snapshot.json"
selection_exit=0
sh "$weekly/select-baseline.sh" "$current" "$WORK/error-history" "$required_fields" \
  >"$WORK/early-error.out" 2>"$WORK/early-error.err" || selection_exit=$?
[[ "$selection_exit" -eq 2 && ! -s "$WORK/early-error.out" ]]
grep -q 'incompatible-history: scope' "$WORK/early-error.err"
selection_exit=0
sh "$weekly/select-baseline.sh" "$current" "$WORK/error-history" "$required_fields" \
  >"$WORK/closed-stderr.out" 2>&- || selection_exit=$?
[[ "$selection_exit" -eq 3 && ! -s "$WORK/closed-stderr.out" ]]
[[ $(readlink "$snapshot_root/latest") == runs/.before ]]

if [[ $(id -u) -ne 0 ]]; then
  mkdir -p "$WORK/root-private/history/run" "$WORK/empty-history"
  cp "$snapshot_root/runs/.before/snapshot.json" "$WORK/root-private/history/run/snapshot.json"
  ln -s "$WORK/root-private/history" "$WORK/history-root"
  ln -s "$WORK/root-private/history/run/snapshot.json" "$WORK/current-link"
  selection_exit=0
  sh "$weekly/select-baseline.sh" "$WORK/current-link" "$WORK/empty-history" "$required_fields" \
    >"$WORK/linked-root.out" 2>"$WORK/linked-root.err" || selection_exit=$?
  [[ "$selection_exit" -eq 1 ]]
  chmod 0600 "$WORK/root-private"
  for history_root in "$WORK/history-root" "$WORK/history-root/"; do
    selection_exit=0
    sh "$weekly/select-baseline.sh" "$current" "$history_root" "$required_fields" \
      >"$WORK/linked-root.out" 2>"$WORK/linked-root.err" || selection_exit=$?
    [[ "$selection_exit" -eq 3 && ! -s "$WORK/linked-root.out" ]]
    [[ $(readlink "$snapshot_root/latest") == runs/.before ]]
  done
  selection_exit=0
  sh "$weekly/select-baseline.sh" "$WORK/current-link" "$WORK/empty-history" "$required_fields" \
    >"$WORK/linked-current.out" 2>"$WORK/linked-current.err" || selection_exit=$?
  [[ "$selection_exit" -eq 3 && ! -s "$WORK/linked-current.out" ]]
  chmod 0700 "$WORK/root-private"
  mkdir -p "$WORK/blocked-target/run"
  cp "$snapshot_root/runs/.before/snapshot.json" "$WORK/blocked-target/run/snapshot.json"
  ln -s "$WORK/blocked-target/run" "$snapshot_root/runs/.linked"
  chmod 0600 "$WORK/blocked-target"
  for linked in mixed only; do
    [[ "$linked" != only ]] || mv "$snapshot_root/runs/.before" "$WORK/readable-baseline"
    selection_exit=0
    compare_snapshot "$current" "$WORK/invalid-comparison.json" || selection_exit=$?
    [[ "$selection_exit" -eq 3 && ! -e "$WORK/invalid-comparison.json" ]]
  done
  chmod 0700 "$WORK/blocked-target"
  compare_snapshot "$current" "$WORK/linked-comparison.json"
  mv "$WORK/readable-baseline" "$snapshot_root/runs/.before"
  mv "$snapshot_root/runs/.linked" "$WORK/linked-entry"
  for inaccessible in root child snapshot; do
    case "$inaccessible" in
    root) chmod 0300 "$snapshot_root/runs" ;;
    child) chmod 0600 "$snapshot_root/runs/.before" ;;
    snapshot) chmod 0000 "$snapshot_root/runs/.before/snapshot.json" ;;
    esac
    if compare_snapshot "$current" "$WORK/invalid-comparison.json"; then
      printf 'inaccessible history allowed comparison: %s\n' "$inaccessible" >&2
      exit 1
    else
      [[ $? -eq 3 ]]
    fi
    chmod 0700 "$snapshot_root/runs" "$snapshot_root/runs/.before"
    chmod 0600 "$snapshot_root/runs/.before/snapshot.json"
    [[ $(readlink "$snapshot_root/latest") == runs/.before ]]
  done
else
  printf 'installed-runtime: root skips effective permission denial cases\n' >&2
fi
mv "$weekly/report-contract.jq" "$WORK/report-contract.jq"
selection_exit=0
compare_snapshot "$current" "$WORK/invalid-comparison.json" || selection_exit=$?
[[ "$selection_exit" -eq 4 ]]
mv "$WORK/report-contract.jq" "$weekly/report-contract.jq"
compare_snapshot "$current" "$WORK/comparison.json"
jq '.data += [.data[0] | .status="NEW"]' "$WORK/bugs.json" >"$WORK/duplicate-rows.json"
if build_snapshot "$WORK/duplicate-rows.json" 2026-08-28T12:00:00Z \
  >"$WORK/duplicate-snapshot.json" 2>"$WORK/duplicate.err"; then
  printf 'conflicting duplicate rows became a snapshot\n' >&2
  exit 1
fi
[[ ! -s "$WORK/duplicate-snapshot.json" ]]
# The recipe validates complete captures before the structured builder consumes them.
{
  cat "$WORK/bugs.json"
  printf '\0truncated envelope'
} >"$WORK/producer-nul.json"
if build_snapshot "$WORK/producer-nul.json" 2026-08-28T12:00:00Z \
  >"$WORK/producer-nul-snapshot.json" 2>"$WORK/producer-nul.err"; then
  printf 'incomplete producer capture became a snapshot\n' >&2
  exit 1
fi
[[ ! -s "$WORK/producer-nul-snapshot.json" ]]
{
  printf '{"kind":"list"}'
  printf '\0truncated definition'
} >"$WORK/definition-nul.json"
fingerprint_exit=0
sh "$weekly/scope-fingerprint.sh" <"$WORK/definition-nul.json" \
  >"$WORK/invalid-fingerprint" 2>"$WORK/invalid-fingerprint.err" || fingerprint_exit=$?
[[ "$fingerprint_exit" -ne 0 && ! -s "$WORK/invalid-fingerprint" ]]
: >"$WORK/empty-producer.json"
build_exit=0
build_snapshot "$WORK/empty-producer.json" 2026-08-28T12:00:00Z \
  >"$WORK/empty-snapshot.json" 2>"$WORK/empty-producer.err" || build_exit=$?
[[ ! -s "$WORK/empty-snapshot.json" ]]
if jq -ne --argjson previous null --slurpfile current "$WORK/empty-snapshot.json" \
  --argjson required_fields "$required_fields" -f "$weekly/compare-snapshots.jq" \
  >"$WORK/empty-result.json" 2>"$WORK/empty-errors"; then
  printf 'empty producer output became a baseline\n' >&2
  exit 1
fi
mkdir "$snapshot_root/.staging/empty-output"
cp "$WORK/empty-snapshot.json" "$snapshot_root/.staging/empty-output/snapshot.json"
publication_exit=0
sh "$weekly/publish-run.sh" "$snapshot_root" empty-output "$snapshot_root/.staging/empty-output" \
  >"$WORK/empty-publish.out" 2>"$WORK/empty-publish.err" || publication_exit=$?
[[ "$publication_exit" -eq 2 && ! -e "$snapshot_root/runs/empty-output" ]]
[[ $(readlink "$snapshot_root/latest") == runs/.before ]]
mkdir "$snapshot_root/.staging/nul-output"
{
  cat "$current"
  printf '\0truncated snapshot'
} >"$snapshot_root/.staging/nul-output/snapshot.json"
publication_exit=0
sh "$weekly/publish-run.sh" "$snapshot_root" nul-output "$snapshot_root/.staging/nul-output" \
  >"$WORK/nul-publish.out" 2>"$WORK/nul-publish.err" || publication_exit=$?
[[ "$publication_exit" -eq 2 && ! -e "$snapshot_root/runs/nul-output" ]]
[[ $(readlink "$snapshot_root/latest") == runs/.before ]]
printf 'installed-runtime: empty capture status %s rejected before snapshot use\n' "$build_exit"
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
bash "$TEST_ROOT/reporting-input-test.sh" "$weekly"
bash "$TEST_ROOT/reporting-review-test.sh" "$weekly"
printf 'installed-runtime: dependency pipeline and weekly validation passed outside checkout\n'

# The installed helper must not borrow fixtures from the source checkout.
python3 -I - "$WORK/bzr" "$dependency" "$WORK" <<'PYTHON'
import json
import os
from pathlib import Path
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlsplit

binary, scripts, work = sys.argv[1:]
requests = []


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        requests.append((url.path, parse_qs(url.query)))
        if url.path == "/bz%20one/rest/version":
            data = {"version": "5.2"}
        elif url.path == "/bz%20one/rest/bug":
            offset = int(parse_qs(url.query).get("offset", ["0"])[0])
            data = {"bugs": [{"id": 1}] if offset == 0 else []}
        elif url.path == "/bz%20one/rest/bug/1":
            data = {
                "bugs": [
                    {
                        "id": 1,
                        "summary": "Installed search",
                        "status": "NEW",
                        "resolution": "",
                        "assigned_to": "owner@example.test",
                        "last_change_time": "2026-08-27T12:00:00Z",
                        "blocks": [],
                        "depends_on": [],
                    }
                ]
            }
        else:
            self.send_error(500, "unexpected fixture path")
            return
        payload = json.dumps(data).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, format, *args):
        pass


server = HTTPServer(("127.0.0.1", 0), Handler)
thread = threading.Thread(target=server.serve_forever, daemon=True)
thread.start()
try:
    config = Path(work) / "custom.toml"
    base = f"http://127.0.0.1:{server.server_port}/bz%20one"
    config.write_text(
        f'default_server="fixture"\n[servers.fixture]\nurl="{base}"\napi_mode="rest"\n',
        encoding="utf-8",
    )
    policy = json.loads((Path(work) / "policy.json").read_text(encoding="utf-8"))
    policy.update(
        bzr=binary,
        servers=["fixture"],
        scopes=[
            {
                "kind": "custom-search",
                "server": "fixture",
                "url": base + "/buglist.cgi?product=One%20Two",
                "parameter_names": ["product"],
            }
        ],
    )
    policy_path = Path(work) / "custom.policy.json"
    policy_path.write_text(json.dumps(policy), encoding="utf-8")
    output = Path(work) / "custom.collection.json"
    environment = os.environ.copy()
    environment["BZR_CONFIG"] = str(config)
    subprocess.run(
        [
            sys.executable,
            "-E",
            "-s",
            str(Path(scripts) / "collect.py"),
            "--policy",
            str(policy_path),
            "--output",
            str(output),
            "--analysis-timestamp",
            "2026-08-28T12:00:00Z",
        ],
        check=True,
        env=environment,
        timeout=60,
    )
    result = json.loads(output.read_text(encoding="utf-8"))
    assert result["status"] == "complete", result
    assert [(r["server"], r["id"]) for r in result["roots"]] == [("fixture", 1)]
    assert any(path == "/bz%20one/rest/bug/1" for path, _ in requests), requests
    search = [query for path, query in requests if path == "/bz%20one/rest/bug"]
    assert search and all(query.get("product") == ["One Two"] for query in search), (
        requests
    )
finally:
    server.shutdown()
    thread.join()
    server.server_close()
PYTHON

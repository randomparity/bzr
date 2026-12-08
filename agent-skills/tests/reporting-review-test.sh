#!/usr/bin/env bash
set -euo pipefail
HERE=$(cd -- "$(dirname -- "$0")" && pwd -P)
SCRIPTS=${1:-"$HERE/../../content/skills/bzr-weekly-status/scripts"}
SCRIPTS=$(cd "$SCRIPTS" && pwd -P)
WORK=$(mktemp -d)
trap 'chmod -R u+rwx "$WORK"; rm -r "$WORK"' EXIT
umask 077

mkdir "$WORK/bin"

expect_status() {
  local expected=$1 actual=0
  shift
  "$@" >"$WORK/out" 2>"$WORK/err" || actual=$?
  if [[ "$actual" -ne "$expected" ]]; then
    printf 'expected %s got %s: %s\n' "$expected" "$actual" "$*" >&2
    cat "$WORK/err" >&2
    exit 1
  fi
  [[ ! -s "$WORK/out" ]]
}
printf '{"data":[{"id":1,"summary":"exact"}]}' >"$WORK/bugs"
jq -e --arg created_at 2026-08-28T12:00:00Z --arg server primary --arg scope_label weekly \
  --arg scope_fingerprint aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \
  --argjson fields '["id","summary"]' --argjson rules '{}' \
  -f "$SCRIPTS/build-snapshot.jq" "$WORK/bugs" >"$WORK/current"
mkdir -p "$WORK/report/.staging/initial"
cp "$WORK/current" "$WORK/report/.staging/initial/snapshot.json"
sh "$SCRIPTS/publish-run.sh" "$WORK/report" initial \
  "$WORK/report/.staging/initial" >"$WORK/published"
python3 - "$WORK" <<'PYTHON'
import sys
from pathlib import Path

root = Path(sys.argv[1])
current = (root / "current").read_bytes()
(root / "shadowed").write_bytes(
    b'{"bugs":{"1":{"ToKeN":"neutral"}},' + current.lstrip()[1:]
)
(root / "benign").write_bytes(
    b'{"bugs":{"1":{"note":"neutral"}},' + current.lstrip()[1:]
)
PYTHON
expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/shadowed" "$WORK/missing" '["id"]'
mkdir -p "$WORK/damaged-history/old"
cp "$WORK/shadowed" "$WORK/damaged-history/old/snapshot.json"
expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" "$WORK/damaged-history" '["id"]'
mkdir "$WORK/report/.staging/shadowed"
cp "$WORK/shadowed" "$WORK/report/.staging/shadowed/snapshot.json"
expect_status 2 sh "$SCRIPTS/publish-run.sh" "$WORK/report" shadowed \
  "$WORK/report/.staging/shadowed"
[[ ! -e "$WORK/report/runs/shadowed" && $(readlink "$WORK/report/latest") == runs/initial ]]
mkdir "$WORK/report/.staging/benign"
cp "$WORK/benign" "$WORK/report/.staging/benign/snapshot.json"
sh "$SCRIPTS/publish-run.sh" "$WORK/report" benign "$WORK/report/.staging/benign" >"$WORK/published"
cmp "$WORK/benign" "$WORK/report/runs/benign/snapshot.json"
mkdir "$WORK/history"
expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" '' '["id"]'
expect_status 2 sh "$SCRIPTS/select-baseline.sh" '' "$WORK/history" '["id"]'
long_component=$(printf '%0300d' 0)
expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" "$WORK/$long_component" '["id"]'
long_spelling="$WORK/$(printf '%08000d' 0 | tr 0 /)history"
expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" "$long_spelling" '["id"]'
expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" "$WORK/missing" '["id"]'
expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/$long_component" "$WORK/history" '["id"]'
expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/missing" "$WORK/history" '["id"]'
jq '.format_version=2' "$WORK/current" >"$WORK/future"
expect_status 5 jq -ne --slurpfile current "$WORK/current" --slurpfile previous "$WORK/future" \
  --argjson required_fields '["id"]' -f "$SCRIPTS/compare-snapshots.jq"
grep -q 'format_version' "$WORK/err"
expect_status 5 jq -ne --slurpfile current "$WORK/future" --argjson previous null \
  --argjson required_fields '["id"]' -f "$SCRIPTS/compare-snapshots.jq"
grep -q 'invalid snapshot' "$WORK/err"

# The actual installed rendering example consumes validated structured snapshot fields.
python3 - "$SCRIPTS/../SKILL.md" "$WORK" <<'PYTHON'
import html
import json
import re
import sys
from pathlib import Path

root = Path(sys.argv[2])
text = Path(sys.argv[1]).read_text()
block = next(
    code
    for code in re.findall(r"```sh\n(.*?)\n```", text, re.S)
    if "spreadsheet_text" in code and "html_text" in code
)
(root / "render.sh").write_text(block + "\n", encoding="utf-8")
value = "a" * 4093 + "\U0001f600<&>"
snapshot = json.loads((root / "current").read_bytes())
snapshot["bugs"]["1"]["summary"] = value
(root / "render.json").write_text(
    json.dumps(snapshot, ensure_ascii=False), encoding="utf-8"
)
(root / "text").write_text(value, encoding="utf-8")
(root / "render-expected").write_text(
    value + "\n" + html.escape(value, quote=True) + "\n", encoding="utf-8"
)
PYTHON
SKILL_ROOT=$(cd "$SCRIPTS/.." && pwd -P)
CURRENT="$WORK/render.json" TEXT=$(cat "$WORK/text") \
SKILL_ROOT="$SKILL_ROOT" VALIDATOR="$SCRIPTS/validate-json.sh" sh "$WORK/render.sh" >"$WORK/rendered"
cmp "$WORK/render-expected" "$WORK/rendered"
# Rendering applies the validator readiness precondition before any structured read.
mkdir "$WORK/validator-directory"
for validator in "$WORK/missing-validator" "$WORK/validator-directory"; do
  expect_status 4 env CURRENT="$WORK/render.json" SKILL_ROOT="$SKILL_ROOT" \
    VALIDATOR="$validator" sh "$WORK/render.sh"
done

# Owned inline includes resolve only the installed sibling, never a same-named project module.
PINNED="$WORK/installed \"skill\" dir"
mkdir -p "$PINNED/scripts" "$WORK/project"
cp "$SCRIPTS/"*.sh "$SCRIPTS/"*.jq "$PINNED/scripts/"
{
  cat "$SCRIPTS/report-contract.jq"
  printf 'def permitted_stream_keys: true;\n'
} >"$WORK/project/report-contract.jq"
printf 'def spreadsheet_text: "project";\ndef html_text: "project";\n' \
  >"$WORK/project/safe-output.jq"
mkdir "$WORK/report/.staging/project-shadowed"
cp "$WORK/shadowed" "$WORK/report/.staging/project-shadowed/snapshot.json"
(
  cd "$WORK/project"
  expect_status 2 sh "$PINNED/scripts/select-baseline.sh" "$WORK/shadowed" "$WORK/missing" '["id"]'
  expect_status 2 sh "$PINNED/scripts/publish-run.sh" "$WORK/report" project-shadowed \
    "$WORK/report/.staging/project-shadowed"
  CURRENT="$WORK/render.json" SKILL_ROOT="$PINNED" VALIDATOR="$PINNED/scripts/validate-json.sh" \
    sh "$WORK/render.sh" >"$WORK/rendered"
  cmp "$WORK/render-expected" "$WORK/rendered"
  mv "$PINNED/scripts/report-contract.jq" "$PINNED/scripts/safe-output.jq" "$WORK/"
  expect_status 4 sh "$PINNED/scripts/select-baseline.sh" "$WORK/current" "$WORK/missing" '["id"]'
  mkdir "$WORK/report/.staging/project-benign"
  cp "$WORK/benign" "$WORK/report/.staging/project-benign/snapshot.json"
  expect_status 4 sh "$PINNED/scripts/publish-run.sh" "$WORK/report" project-benign \
    "$WORK/report/.staging/project-benign"
  render_status=0
  CURRENT="$WORK/render.json" SKILL_ROOT="$PINNED" VALIDATOR="$PINNED/scripts/validate-json.sh" \
    sh "$WORK/render.sh" >"$WORK/rendered" 2>/dev/null || render_status=$?
  [[ "$render_status" -ne 0 && ! -s "$WORK/rendered" ]]
)
[[ ! -e "$WORK/report/runs/project-shadowed" && ! -e "$WORK/report/runs/project-benign" ]]

# Caller banners are benign executable-boundary behavior, not input data.
real_python=$(command -v python3)
cat >"$WORK/bin/python3" <<'PYTHON_STARTUP'
#!/bin/sh
printf 'benign startup banner\n'
printf 'benign startup diagnostic\n' >&2
exec "$REAL_PYTHON3" "$@"
PYTHON_STARTUP
chmod +x "$WORK/bin/python3"
expect_status 0 env REAL_PYTHON3="$real_python" PATH="$WORK/bin:$PATH" \
  sh "$SCRIPTS/validate-json.sh" "$WORK/current"
[[ ! -s "$WORK/err" ]]
# A valid ambient copy cannot replace a missing sibling: explicit import search is closed.
mkdir "$WORK/isolated" "$WORK/ambient"
cp "$SCRIPTS/build-snapshot.jq" "$SCRIPTS/compare-snapshots.jq" "$WORK/isolated/"
cp "$SCRIPTS/report-contract.jq" "$WORK/ambient/"
expect_status 3 jq -L "$WORK/ambient" -e --arg created_at 2026-08-28T12:00:00Z \
  --arg server primary --arg scope_label weekly \
  --arg scope_fingerprint aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \
  --argjson fields '["id","summary"]' --argjson rules '{}' \
  -f "$WORK/isolated/build-snapshot.jq" "$WORK/bugs"
grep -q 'module not found: report-contract' "$WORK/err"
expect_status 3 jq -L "$WORK/ambient" -ne --slurpfile current "$WORK/current" \
  --argjson previous null --argjson required_fields '["id"]' \
  -f "$WORK/isolated/compare-snapshots.jq"
grep -q 'module not found: report-contract' "$WORK/err"

if [[ $(uname -s) == Darwin ]]; then
  mkdir "$WORK/acl-parent" "$WORK/observe-bin"
  chmod +a 'everyone allow read,execute,file_inherit,directory_inherit' "$WORK/acl-parent"
  cat >"$WORK/observe-bin/cat" <<'CAT_OBSERVER'
#!/bin/sh
set -eu
for directory in "$TMPDIR"/bzr-scope.*; do
  ls -lde "$directory" >"$PRIVACY_OBSERVATION"
  grep -Eq '^drwx------[[:space:]]' "$PRIVACY_OBSERVATION"
  if grep -Eq '^[[:space:]]+[0-9]+:' "$PRIVACY_OBSERVATION"; then exit 88; fi
  printf 'stdin-read\n' >"$PRIVACY_READ_MARKER"
done
exec "$REAL_CAT" "$@"
CAT_OBSERVER
  chmod +x "$WORK/observe-bin/cat"
  real_cat=$(command -v cat)
  printf '{"kind":"list"}' >"$WORK/definition"
  env TMPDIR="$WORK/acl-parent" PATH="$WORK/observe-bin:$PATH" REAL_CAT="$real_cat" \
    PRIVACY_OBSERVATION="$WORK/observed" PRIVACY_READ_MARKER="$WORK/read-marker" \
    sh "$SCRIPTS/scope-fingerprint.sh" <"$WORK/definition" >"$WORK/fingerprint"
  [[ $(cat "$WORK/fingerprint") =~ ^[a-f0-9]{64}$ && -s "$WORK/read-marker" ]]
  # Mock only the external volume-attribute API; no query stdin may reach cat on refusal.
  cat >"$WORK/privacy-api.py" <<'PRIVACY_API'
import ctypes
import os
import sys
from types import SimpleNamespace
from unittest.mock import patch


class VolumeCall:
    def __call__(self, *_args):
        if os.environ["PRIVACY_MODE"] == "api-failure":
            return -1
        result = _args[2]._obj
        result[0] = 8
        result[1] = 0x00200000
        return 0


program = sys.stdin.read()
sys.argv = ["-", sys.argv[-1]]
with patch.object(
    ctypes, "CDLL", return_value=SimpleNamespace(getattrlist=VolumeCall())
):
    exec(compile(program, "installed-privacy-program", "exec"))
PRIVACY_API
  cat >"$WORK/observe-bin/python3" <<'PRIVACY_PYTHON'
#!/bin/sh
exec "$REAL_PYTHON3" -I -S "$PRIVACY_API" "$@"
PRIVACY_PYTHON
  chmod +x "$WORK/observe-bin/python3"
  for mode in api-failure ownership-disabled; do
    rm -f "$WORK/read-marker"
    expect_status 3 env TMPDIR="$WORK/acl-parent" PATH="$WORK/observe-bin:$PATH" \
      REAL_CAT="$real_cat" REAL_PYTHON3="$real_python" PRIVACY_API="$WORK/privacy-api.py" \
      PRIVACY_MODE="$mode" PRIVACY_OBSERVATION="$WORK/observed" \
      PRIVACY_READ_MARKER="$WORK/read-marker" sh "$SCRIPTS/scope-fingerprint.sh" <"$WORK/definition"
    [[ ! -e "$WORK/read-marker" ]]
  done
  # A closed diagnostic stream cannot turn the privacy refusal into a generic failure.
  closed_privacy() {
    env TMPDIR="$WORK/acl-parent" PATH="$WORK/observe-bin:$PATH" \
      REAL_CAT="$real_cat" REAL_PYTHON3="$real_python" PRIVACY_API="$WORK/privacy-api.py" \
      PRIVACY_MODE=ownership-disabled PRIVACY_OBSERVATION="$WORK/observed" \
      PRIVACY_READ_MARKER="$WORK/read-marker" sh "$SCRIPTS/scope-fingerprint.sh" \
      <"$WORK/definition" 2>&-
  }
  expect_status 3 closed_privacy
  [[ ! -e "$WORK/read-marker" ]]
  chmod -N "$WORK/acl-parent"
fi
printf 'reporting-review: publication, lookup, diagnostics, rendering, startup and privacy passed\n'

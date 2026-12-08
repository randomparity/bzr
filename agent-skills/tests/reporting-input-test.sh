#!/usr/bin/env bash
set -euo pipefail
HERE=$(cd -- "$(dirname -- "$0")" && pwd -P)
SCRIPTS=${1:-"$HERE/../../content/skills/bzr-weekly-status/scripts"}
WORK=$(mktemp -d)
trap 'chmod -R u+rwx "$WORK"; rm -r "$WORK"' EXIT
umask 077

expect_status() {
  local expected=$1 actual=0
  shift
  "$@" >"$WORK/out" 2>"$WORK/err" || actual=$?
  if [[ "$actual" -ne "$expected" ]]; then
    printf 'expected %s, got %s: %s\n' "$expected" "$actual" "$*" >&2
    cat "$WORK/err" >&2
    exit 1
  fi
  [[ ! -s "$WORK/out" ]]
}

# Exact original bytes exercise syntax, encoding and scalar spelling independently of jq.
python3 - "$WORK" <<'PY'
import json
import sys
from pathlib import Path

root = Path(sys.argv[1])
valid = {
    "object": b"{}",
    "bom": b"\xef\xbb\xbf{}",
    "nul-escape": rb'{"x":"\u0000"}',
    "pair": rb'{"x":"\ud83d\ude00"}',
    "replacement": '{"x":"\ufffd"}'.encode(),
    "integer": ('{"x":' + "1" * 5000 + "}").encode(),
    "exponent": b'{"x":1e999999}',
}
invalid = {
    "empty": b"",
    "space": b" \n",
    "multiple": b"{}{}",
    "terminal-nul": b"{}\0",
    "nul-junk": b"{}\0junk",
    "bad-utf8": b'{"x":"\xff"}',
    "truncated-utf8": b'{"x":"\xf0\x9f"}',
    "leading-zero": b'{"x":01}',
    "nan": b'{"x":NaN}',
    "infinity": b'{"x":Infinity}',
    "high": rb'{"x":"\ud800"}',
    "low": rb'{"x":"\udc00"}',
    "shadowed": rb'{"x":"\udc00","x":"valid"}',
    "double-bom": b"\xef\xbb\xbf" * 2 + b"{}",
}
for group, values in (("valid", valid), ("invalid", invalid)):
    for name, data in values.items():
        (root / (group + "-" + name)).write_bytes(data)
for offset in range(4093, 4098):
    value = "a" * (offset - len(b'{"x":"')) + "\U0001f600"
    for form, escaped in (("literal", False), ("escaped", True)):
        (root / f"{form}-{offset}").write_text(
            json.dumps({"x": value}, ensure_ascii=escaped, separators=(",", ":")),
            encoding="utf-8",
        )
PY
for input in "$WORK"/valid-* "$WORK"/literal-* "$WORK"/escaped-*; do
  expect_status 0 sh "$SCRIPTS/validate-json.sh" "$input"
  [[ ! -s "$WORK/err" ]]
done
for input in "$WORK"/invalid-*; do
  expect_status 2 sh "$SCRIPTS/validate-json.sh" "$input"
  grep -qx 'validate-json: invalid-input' "$WORK/err"
done
expect_status 3 sh "$SCRIPTS/validate-json.sh" "$WORK/missing"
expect_status 2 sh "$SCRIPTS/validate-json.sh" "$WORK"
mkfifo "$WORK/pipe"
expect_status 2 sh "$SCRIPTS/validate-json.sh" "$WORK/pipe"
ln -s "$WORK/valid-object" "$WORK/link"
expect_status 0 sh "$SCRIPTS/validate-json.sh" "$WORK/link"
closed_diagnostic() { sh "$SCRIPTS/validate-json.sh" "$WORK/invalid-empty" 2>&-; }
expect_status 3 closed_diagnostic
mkdir "$WORK/bin"
expect_status 4 env PATH="$WORK/bin" /bin/sh "$SCRIPTS/validate-json.sh" "$WORK/valid-object"
printf '#!/bin/sh\nexit 4\n' >"$WORK/bin/python3"
chmod +x "$WORK/bin/python3"
expect_status 4 env PATH="$WORK/bin" /bin/sh "$SCRIPTS/validate-json.sh" "$WORK/valid-object"
# A real decoder resource limit is unavailable, never successful prefix validation.
python3 - "$WORK/deep" <<'PY'
import sys
from pathlib import Path

Path(sys.argv[1]).write_text("[" * 2000 + "0" + "]" * 2000)
PY
depth_status=0
python3 - "$WORK/deep" <<'PYTHON' || depth_status=$?
import json
import sys
from pathlib import Path

try:
    json.loads(Path(sys.argv[1]).read_bytes())
except (MemoryError, RecursionError):
    sys.exit(4)
PYTHON
expect_status "$depth_status" sh "$SCRIPTS/validate-json.sh" "$WORK/deep"
if [[ $(id -u) -ne 0 ]]; then
  chmod 0000 "$WORK/valid-object"
  expect_status 3 sh "$SCRIPTS/validate-json.sh" "$WORK/valid-object"
  chmod 0600 "$WORK/valid-object"
fi
for offset in 4093 4094 4095 4096 4097; do
  sh "$SCRIPTS/scope-fingerprint.sh" <"$WORK/literal-$offset" >"$WORK/hash-literal"
  sh "$SCRIPTS/scope-fingerprint.sh" <"$WORK/escaped-$offset" >"$WORK/hash-escaped"
  cmp "$WORK/hash-literal" "$WORK/hash-escaped"
  python3 - "$WORK/literal-$offset" "$WORK/hash-literal" <<'PYTHON'
import hashlib
import json
import sys
from pathlib import Path

value = json.loads(Path(sys.argv[1]).read_bytes())
canonical = json.dumps(
    value, ensure_ascii=False, separators=(",", ":"), sort_keys=True
).encode()
assert Path(sys.argv[2]).read_text().strip() == hashlib.sha256(canonical).hexdigest()
PYTHON
done
for input in "$WORK"/invalid-*; do
  expect_status 2 sh "$SCRIPTS/scope-fingerprint.sh" <"$input"
done
# Execute the installed documentation's actual capture function under conditional invocation.
python3 - "$SCRIPTS/../SKILL.md" "$WORK/capture-function.sh" <<'PYTHON'
import re
import sys
from pathlib import Path

text = Path(sys.argv[1]).read_text()
match = re.search(r"^fingerprint_capture\(\) \{\n.*?^\}", text, re.M | re.S)
assert match is not None
Path(sys.argv[2]).write_text(match.group(0) + "\n")
for name in ("build", "compare"):
    blocks = re.findall(r"```sh\n(.*?)\n```", text, re.S)
    block = next(
        code for code in blocks if f'-f "$SKILL_ROOT/scripts/{name}-snapshot' in code
    )
    Path(sys.argv[2]).with_name(name + "-recipe.sh").write_text(block + "\n")
PYTHON
SKILL_ROOT=$(cd "$SCRIPTS/.." && pwd -P)
export SKILL_ROOT
export VALIDATOR="$SCRIPTS/validate-json.sh"
export QUERY_DEFINITION="$WORK/query-definition.json"
# shellcheck source=/dev/null
source "$WORK/capture-function.sh"
printf '{"data":{"kind":"list"}}' >"$WORK/query.json"
fingerprint_capture "$WORK/query.json" >"$WORK/query-hash"
[[ $(cat "$WORK/query-hash") =~ ^[a-f0-9]{64}$ ]]
for input in "$WORK"/invalid-*; do
  expect_status 2 fingerprint_capture "$input"
done
python3 - "$WORK" <<'PYTHON'
import sys
from pathlib import Path

root = Path(sys.argv[1])
(root / "query-utf8").write_bytes(b'{"data":{"kind":"list","x":"\xff"}}')
(root / "query-number").write_bytes(b'{"data":{"kind":"list","x":01}}')
PYTHON
expect_status 2 fingerprint_capture "$WORK/query-utf8"
expect_status 2 fingerprint_capture "$WORK/query-number"
# A file literally named '-' must remain distinct from a different valid definition on stdin.
printf '{"data":{"kind":"list","product":["stdin"]}}' >"$WORK/stdin"
printf '{"data":{"kind":"list","product":["file"]}}' >"$WORK/-"
(
  cd "$WORK"
  fingerprint_capture - <"$WORK/stdin" >"$WORK/dash-hash"
)
python3 - "$WORK/dash-hash" <<'PYTHON'
import hashlib
import sys
from pathlib import Path

expected = hashlib.sha256(b'{"kind":"list","product":["file"]}').hexdigest()
assert Path(sys.argv[1]).read_text().strip() == expected
PYTHON
# A retained imported paging offset is refused before collection; zero offsets are page-independent.
for offset in 2 abc; do
  printf '{"data":{"kind":"url","product":["E"],"raw_params":[["offset","0"],["offset","%s"]]}}' \
    "$offset" >"$WORK/query-offset"
  cp "$WORK/query-offset" "$WORK/query-offset-saved"
  expect_status 5 fingerprint_capture "$WORK/query-offset"
  cmp "$WORK/query-offset" "$WORK/query-offset-saved"
done
printf '{"data":{"kind":"url","product":["E"],"raw_params":[["offset","00"],["x","1"]]}}' \
  >"$WORK/query-zero-offset"
fingerprint_capture "$WORK/query-zero-offset" >"$WORK/zero-offset-hash"
[[ $(cat "$WORK/zero-offset-hash") =~ ^[a-f0-9]{64}$ ]]

# A valid snapshot with a malformed byte/number is otherwise accepted by jq's domain reader.
printf '{"data":[{"id":1,"summary":"exact","status":"NEW","resolution":""}]}' >"$WORK/bugs"
sh "$VALIDATOR" "$WORK/bugs"
jq -e --arg created_at 2026-08-28T12:00:00Z --arg server primary --arg scope_label weekly \
  --arg scope_fingerprint aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \
  --argjson fields '["id","summary","status","resolution"]' --argjson rules '{}' \
  -f "$SCRIPTS/build-snapshot.jq" -- "$WORK/bugs" >"$WORK/current"
mkdir -p "$WORK/history/old" "$WORK/report/.staging" "$WORK/empty-history" "$WORK/recipe-stage"
export STAGING_DIR="$WORK/recipe-stage" SNAPSHOT_ROOT="$WORK/report"
export FINGERPRINT=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
python3 - "$WORK" <<'PYTHON'
import json
import sys
from pathlib import Path

root = Path(sys.argv[1])
prefix = b'{"data":[{"id":1,"summary":"'
for offset in range(4093, 4098):
    value = "a" * (offset - len(prefix)) + "\U0001f600"
    data = {"data": [{"id": 1, "summary": value, "status": "NEW", "resolution": ""}]}
    for form, escaped in (("literal", False), ("escaped", True)):
        raw = json.dumps(data, ensure_ascii=escaped, separators=(",", ":")).encode()
        if not escaped:
            assert raw.index("\U0001f600".encode()) == offset
        (root / f"producer-{form}-{offset}").write_bytes(raw)
PYTHON
for input in "$WORK"/producer-*; do
  cp "$input" "$WORK/unchanged"
  BUGS="$input" sh "$WORK/build-recipe.sh"
  cmp "$input" "$WORK/unchanged"
  python3 - "$input" "$STAGING_DIR/snapshot.json" <<'PYTHON'
import json
import sys
from pathlib import Path

original = json.loads(Path(sys.argv[1]).read_bytes())["data"][0]
assert json.loads(Path(sys.argv[2]).read_bytes())["bugs"]["1"] == original
PYTHON
done
BUGS="$WORK/bugs" sh "$WORK/build-recipe.sh"
sh "$WORK/compare-recipe.sh"
jq -e '.baseline == true' "$STAGING_DIR/comparison.json" >/dev/null
# The comparison precheck never compiles a same-named module from the working directory.
mkdir "$WORK/project"
printf 'def project_module_loaded\n' >"$WORK/project/report-contract.jq"
(cd "$WORK/project" && sh "$WORK/compare-recipe.sh")
python3 - "$WORK" <<'PYTHON'
import sys
from pathlib import Path

root = Path(sys.argv[1])
data = (root / "bugs").read_bytes()
for name, suffix in (("terminal-nul", b"\0"), ("nul-junk", b"\0junk")):
    (root / ("bugs-" + name)).write_bytes(data + suffix)
(root / "bugs-utf8").write_bytes(data.replace(b'"exact"', b'"\xff"'))
(root / "bugs-number").write_bytes(data.replace(b'"exact"', b"01"))
PYTHON
for input in "$WORK"/bugs-*; do
  rm -f "$STAGING_DIR/snapshot.json"
  expect_status 2 env BUGS="$input" sh "$WORK/build-recipe.sh"
  [[ ! -s "$STAGING_DIR/snapshot.json" ]]
done
cp "$WORK/current" "$WORK/history/old/snapshot.json"
python3 - "$WORK" <<'PYTHON'
import sys
from pathlib import Path

root = Path(sys.argv[1])
data = (root / "current").read_bytes()
for name, value in (("bad-utf8", b'"\xff"'), ("leading-zero", b"01"), ("nan", b"NaN")):
    (root / ("snapshot-" + name)).write_bytes(data.replace(b'"exact"', value))
(root / "snapshot-terminal-nul").write_bytes(data + b"\0")
PYTHON
for input in "$WORK"/snapshot-*; do
  cp "$input" "$STAGING_DIR/snapshot.json"
  rm -f "$STAGING_DIR/comparison.json"
  expect_status 2 sh "$WORK/compare-recipe.sh"
  [[ ! -s "$STAGING_DIR/comparison.json" ]]
  expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$input" "$WORK/history" '["id"]'
  mkdir "$WORK/history/broken"
  cp "$input" "$WORK/history/broken/snapshot.json"
  expect_status 2 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" "$WORK/history" '["id"]'
  mv "$WORK/history/broken" "$WORK/removed-${input##*/}"
  mkdir "$WORK/report/.staging/${input##*/}"
  cp "$input" "$WORK/report/.staging/${input##*/}/snapshot.json"
  expect_status 2 sh "$SCRIPTS/publish-run.sh" "$WORK/report" "${input##*/}" \
    "$WORK/report/.staging/${input##*/}"
  [[ ! -e "$WORK/report/latest" && ! -e "$WORK/report/runs/${input##*/}" ]]
done
expect_status 1 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" "$WORK/empty-history" '["id"]'
# A listed run whose own lookup fails is inaccessible history, never no-match or a fallback.
cp "$WORK/current" "$STAGING_DIR/snapshot.json"
unreachable=$(printf '%040d' 0 | tr 0 z)
mkdir -p "$WORK/long/report/runs/a" "$WORK/long/report/runs/$unreachable"
jq '.created_at="2026-08-21T12:00:00Z"' "$WORK/current" >"$WORK/long/report/runs/a/snapshot.json"
cp "$WORK/current" "$WORK/long/report/runs/$unreachable/snapshot.json"
runs_length=$(($(getconf PATH_MAX /) - 20))
runs_suffix=/long/report/runs
padding=$((runs_length - ${#WORK} - ${#runs_suffix}))
long_report="$WORK/long$(printf "%0${padding}d" 0 | tr 0 /)/report"
[[ ${#long_report} -eq $((runs_length - 5)) ]]
for history in mixed alone; do
  [[ "$history" != alone ]] || rm -r "$WORK/long/report/runs/a"
  rm -f "$STAGING_DIR/comparison.json"
  expect_status 3 sh "$SCRIPTS/select-baseline.sh" "$WORK/current" "$long_report/runs" '["id"]'
  expect_status 3 env SNAPSHOT_ROOT="$long_report" sh "$WORK/compare-recipe.sh"
  [[ ! -s "$STAGING_DIR/comparison.json" ]]
done

# Runtime and tool boundaries are mocked, never the byte/domain logic.
mkdir "$WORK/runtime"
cp "$SCRIPTS/"*.sh "$WORK/runtime/"
for name in dirname mktemp cat rm jq sh python3 mkdir find grep uname chmod; do
  ln -s "$(command -v "$name")" "$WORK/bin/$name.real"
  [[ "$name" == python3 ]] || ln -s "$(command -v "$name")" "$WORK/bin/$name"
done
expect_status 4 env PATH="$WORK/bin" /bin/sh "$SCRIPTS/select-baseline.sh" \
  "$WORK/current" "$WORK/history" '["id"]'
expect_status 4 env PATH="$WORK/bin" /bin/sh "$SCRIPTS/publish-run.sh" \
  "$WORK/report" unavailable "$WORK/report/.staging/snapshot-nan"
expect_status 4 env PATH="$WORK/bin" /bin/sh \
  "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
ln -sf "$WORK/bin/python3.real" "$WORK/bin/python3"
expect_status 4 env PATH="$WORK/bin" /bin/sh \
  "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
printf '#!/bin/sh\nexit 9\n' >"$WORK/bin/sha256sum"
chmod +x "$WORK/bin/sha256sum"
expect_status 9 env PATH="$WORK/bin" /bin/sh \
  "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
printf '#!/bin/sh\nexit 0\n' >"$WORK/bin/sha256sum"
expect_status 4 env PATH="$WORK/bin" /bin/sh \
  "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
expect_status 3 env TMPDIR="$WORK/missing" /bin/sh \
  "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
mkdir "$WORK/spools"
printf '#!/bin/sh\nexit 7\n' >"$WORK/bin/cat-failed"
chmod +x "$WORK/bin/cat-failed"
ln -sf "$WORK/bin/cat-failed" "$WORK/bin/cat"
expect_status 3 env PATH="$WORK/bin" TMPDIR="$WORK/spools" /bin/sh \
  "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
[[ -z $(ls -A "$WORK/spools") ]]
if [[ $(id -u) -ne 0 ]]; then
  chmod 0000 "$WORK/runtime/validate-json.sh"
  expect_status 4 sh "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
  expect_status 4 sh "$WORK/runtime/select-baseline.sh" "$WORK/current" "$WORK/history" '["id"]'
  expect_status 4 sh "$WORK/runtime/publish-run.sh" "$WORK/report" unreadable \
    "$WORK/report/.staging/snapshot-nan"
  chmod 0600 "$WORK/runtime/validate-json.sh"
fi
mv "$WORK/runtime/validate-json.sh" "$WORK/validator-saved"
expect_status 4 sh "$WORK/runtime/select-baseline.sh" "$WORK/current" "$WORK/history" '["id"]'
expect_status 4 sh "$WORK/runtime/publish-run.sh" "$WORK/report" missing \
  "$WORK/report/.staging/snapshot-nan"
expect_status 4 env VALIDATOR="$WORK/missing-validator" BUGS="$WORK/bugs" sh "$WORK/build-recipe.sh"
expect_status 4 sh "$WORK/runtime/scope-fingerprint.sh" <"$WORK/query.json"
printf 'reporting-input: strict syntax, owned file callers, failures and Unicode hashes passed\n'

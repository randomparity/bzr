# 18h-cli-diagnostics
# Sourced by the functional runner; bounded loopback fixtures only.
# shellcheck shell=bash
set -euo pipefail

_cli_diagnostic_case() (
  set -euo pipefail
  local api=$1 format=$2 directory pid='' port
  directory=$(mktemp -d /tmp/bzr-cli-diagnostic.XXXXXX) || return 1
  # shellcheck disable=SC2329 # invoked by EXIT trap
  _cli_diagnostic_cleanup() {
    local result=0
    if [[ -n $pid ]]; then stop_fixture_process "$pid" || result=1; fi
    rm -f "$directory/port" || result=1
    rmdir "$directory" || result=1
    return "$result"
  }
  trap '_cli_diagnostic_cleanup || exit 1' EXIT
  python3 - "$directory/port" <<'PY' &
import http.server
import pathlib
import sys
import threading

body = ("ordinary-functional-marker Bugzilla_api_key=fixture-functional-api "
        "Bugzilla_token=fixture-functional-token password=fixture-functional-password "
        "ordinary-functional-tail").encode()

class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(503)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        self.do_GET()

    def log_message(self, _format, *args):
        pass

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
threading.Timer(60, server.shutdown).start()
pathlib.Path(sys.argv[1]).write_text(str(server.server_address[1]))
server.serve_forever()
PY
  pid=$!
  for _attempt in {1..50}; do
    [[ ! -s $directory/port ]] || break
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
  done
  [[ -s $directory/port ]] || return 1
  port=$(<"$directory/port")
  NO_PROXY=127.0.0.1,localhost no_proxy=127.0.0.1,localhost \
    RUST_LOG=bzr=trace run_bzr_raw --no-color --output "$format" --api "$api" \
    --retry 1 --timeout 5 --server-url "http://127.0.0.1:$port" bug view 42
  [[ $BZR_EXIT == 5 ]] || return 1
  [[ ! -s $BZR_STDOUT_RAW ]] || return 1
  local marker
  for marker in ordinary-functional-marker ordinary-functional-tail '[REDACTED]' \
    'transient failure; retrying after backoff' 'HTTP 503'; do
    grep -Fq "$marker" "$BZR_STDERR" || return 1
  done
  for marker in fixture-functional-api fixture-functional-token fixture-functional-password; do
    if grep -Fq "$marker" "$BZR_STDERR"; then return 1; fi
  done
  if [[ $format == table ]]; then
    grep -Fq 'error: ' "$BZR_STDERR" || return 1
  else
    jq -e -R -s --arg format "$format" '
      split("\n") | map(fromjson? | select(.error?)) |
      length == 1 and (.[0] | .error.type == "http" and .error.exit_code == 5 and
        .error.status == 503 and (has("schema_version") == ($format == "json")))
    ' "$BZR_STDERR" >/dev/null || return 1
  fi
)

test_begin "cli-diagnostic-rest-table" "synthetic rest diagnostics in table (#1415)"
if _cli_diagnostic_case rest table; then
  test_pass
else
  test_fail "synthetic diagnostic redaction or preservation control failed"
fi
test_begin "cli-diagnostic-rest-json" "synthetic rest diagnostics in json (#1415)"
if _cli_diagnostic_case rest json; then
  test_pass
else
  test_fail "synthetic diagnostic redaction or preservation control failed"
fi
test_begin "cli-diagnostic-rest-ndjson" "synthetic rest diagnostics in ndjson (#1415)"
if _cli_diagnostic_case rest ndjson; then
  test_pass
else
  test_fail "synthetic diagnostic redaction or preservation control failed"
fi
test_begin "cli-diagnostic-xmlrpc-table" "synthetic xmlrpc diagnostics in table (#1415)"
if _cli_diagnostic_case xmlrpc table; then
  test_pass
else
  test_fail "synthetic diagnostic redaction or preservation control failed"
fi
test_begin "cli-diagnostic-xmlrpc-json" "synthetic xmlrpc diagnostics in json (#1415)"
if _cli_diagnostic_case xmlrpc json; then
  test_pass
else
  test_fail "synthetic diagnostic redaction or preservation control failed"
fi
test_begin "cli-diagnostic-xmlrpc-ndjson" "synthetic xmlrpc diagnostics in ndjson (#1415)"
if _cli_diagnostic_case xmlrpc ndjson; then
  test_pass
else
  test_fail "synthetic diagnostic redaction or preservation control failed"
fi
echo ""

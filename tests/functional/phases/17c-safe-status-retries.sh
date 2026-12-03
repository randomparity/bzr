# 17c-safe-status-retries
# Sourced by run-tests.sh. Each case isolates its process and EXIT trap in a
# subshell; test counters remain in the runner. No TLS or attachment fixtures.
# shellcheck shell=bash
set -euo pipefail

_retry_status_case() (
  set -euo pipefail
  local verb="$1" directory pid="" port marker
  directory=$(mktemp -d /tmp/bzr-retry-status.XXXXXX) || return 1
  # shellcheck disable=SC2329 # invoked by the subshell EXIT trap
  _retry_status_cleanup() {
    if [[ -n "$pid" ]]; then
      kill "$pid" 2>/dev/null || :
      wait "$pid" 2>/dev/null || :
    fi
    rm -f "$directory/port" "$directory/counts" "$directory/log"
    rmdir "$directory"
  }
  trap _retry_status_cleanup EXIT
  local resource="/rest/bug/$BUG1"
  [[ $verb != POST ]] || resource=/rest/bug
  python3 "$SCRIPT_DIR/retry-status-proxy.py" "$BZ_URL" "$verb" "$resource" \
    "$directory/port" "$directory/counts" >"$directory/log" 2>&1 &
  pid=$!
  for _attempt in {1..50}; do
    [[ ! -s "$directory/port" ]] || break
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
  done
  if [[ ! -s "$directory/port" ]]; then
    echo "retry status proxy did not publish its port" >&2
    cat "$directory/log" >&2
    return 1
  fi
  port=$(<"$directory/port")
  marker="retry-status-$verb-$$-$RANDOM"
  export BZR_RETRY_STATUS_KEY="$API_KEY"
  local options=(--server-url "http://127.0.0.1:$port"
    --server-email "$ADMIN_EMAIL" --api rest --retry 1)
  case $verb in
  POST)
    run_bzr "${options[@]}" --server-api-key-env BZR_RETRY_STATUS_KEY bug create \
      --product FuncTestProd --component Backend --op-sys Linux --platform PC \
      --summary "$marker" --description "retry regression"
    [[ $BZR_EXIT == 5 ]] && jq -e -R -s '
      split("\n") | map(fromjson? | .error? | select(.status == 429) |
        select(.message | contains("post-application rate limit"))) | length == 1
    ' "$BZR_STDERR" || return 1
    curl --max-time 30 -fsSG -H "X-BUGZILLA-API-KEY: $API_KEY" --data-urlencode "summary=$marker" \
      "$BZ_URL/rest/bug" | jq -e -s --arg marker "$marker" \
      'if length == 1 then [.[0].bugs[] | select(.summary == $marker)] | length == 1
       else false end' || return 1
    ;;
  PUT)
    run_bzr "${options[@]}" --server-api-key-env BZR_RETRY_STATUS_KEY \
      bug update "$BUG1" --comment "$marker"
    [[ $BZR_EXIT == 5 ]] && jq -e -R -s '
      split("\n") | map(fromjson? | .error? | select(.status == 429) |
        select(.message | contains("post-application rate limit"))) | length == 1
    ' "$BZR_STDERR" || return 1
    curl --max-time 30 -fsS -H "X-BUGZILLA-API-KEY: $API_KEY" "$BZ_URL/rest/bug/$BUG1/comment" |
      jq -e -s --arg marker "$marker" --arg id "$BUG1" \
        'if length == 1 then [.[0].bugs[$id].comments[] | select(.text == $marker)] | length == 1
         else false end' || return 1
    ;;
  GET)
    run_bzr "${options[@]}" bug view "$BUG1"
    [[ $BZR_EXIT == 0 ]] || return 1
    ;;
  esac
  local expected=1
  [[ $verb != GET ]] || expected=2
  jq -e -s --argjson expected "$expected" \
    'if length == 1 then .[0] | length == $expected and all(.[]; . >= 200 and . < 300)
     else false end' "$directory/counts"
)

test_begin "post-429-does-not-replay-applied-create" "POST 429 applies create once"
if _retry_status_case POST; then test_pass; else test_fail "POST retry regression"; fi

test_begin "put-429-does-not-replay-applied-comment" "PUT 429 applies comment once"
if _retry_status_case PUT; then test_pass; else test_fail "PUT retry regression"; fi

test_begin "credentialless-get-recovers-after-429" "GET retries 429 without credentials"
if _retry_status_case GET; then test_pass; else test_fail "GET retry regression"; fi
unset -f _retry_status_case

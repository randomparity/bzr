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
  local http_verb="$verb" resource="/rest/bug/$BUG1" xmlrpc=() api=rest
  case $verb in
  POST) resource=/rest/bug ;;
  XMLRPC_GET) xmlrpc=(Bug.get read) ;;
  XMLRPC_TAG) xmlrpc=(Bug.update_tags write) ;;
  esac
  if ((${#xmlrpc[@]})); then
    http_verb=POST resource=/xmlrpc.cgi api=xmlrpc
  fi
  python3 "$SCRIPT_DIR/retry-status-proxy.py" "$BZ_URL" "$http_verb" "$resource" \
    "$directory/port" "$directory/counts" ${xmlrpc[@]+"${xmlrpc[@]}"} >"$directory/log" 2>&1 &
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
  # Bugzilla stores personal tags lowercased; keep the marker comparable.
  marker="retry-status-$(tr "[:upper:]" "[:lower:]" <<<"$verb")-$$-$RANDOM"
  export BZR_RETRY_STATUS_KEY="$API_KEY"
  local options=(--server-url "http://127.0.0.1:$port"
    --server-email "$ADMIN_EMAIL" --api "$api" --retry 1)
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
    RUST_LOG=warn run_bzr "${options[@]}" bug view "$BUG1"
    [[ $BZR_EXIT == 0 ]] || return 1
    grep -Fq 'reason="HTTP 429"' "$BZR_STDERR" || return 1
    ;;
  XMLRPC_GET)
    run_bzr "${options[@]}" bug view "$BUG1"
    [[ $BZR_EXIT == 0 ]] || return 1
    ;;
  XMLRPC_TAG)
    run_bzr "${options[@]}" --server-api-key-env BZR_RETRY_STATUS_KEY \
      bug tag "$BUG1" --add "$marker"
    [[ $BZR_EXIT == 5 ]] && jq -e -R -s '
      split("\n") | map(fromjson? | .error? | select(.status == 429) |
        select(.message | contains("post-application rate limit"))) | length == 1
    ' "$BZR_STDERR" || return 1
    run_bzr --api xmlrpc bug view "$BUG1" --fields tags
    [[ $BZR_EXIT == 0 ]] &&
      jq -e --arg tag "$marker" '.tags | index($tag) != null' "$BZR_STDOUT" >/dev/null ||
      return 1
    run_bzr --api xmlrpc bug tag "$BUG1" --remove "$marker"
    [[ $BZR_EXIT == 0 ]] || return 1
    ;;
  esac
  local expected=1
  [[ $verb != GET && $verb != XMLRPC_GET ]] || expected=2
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
test_begin "credentialless-xmlrpc-get-recovers-after-429" "XML-RPC Bug.get retries 429 without credentials"
if _retry_status_case XMLRPC_GET; then test_pass; else test_fail "XML-RPC read retry regression"; fi

test_begin "xmlrpc-tag-429-does-not-replay" "XML-RPC Bug.update_tags 429 applies the tag once"
if _retry_status_case XMLRPC_TAG; then test_pass; else test_fail "XML-RPC write retry regression"; fi
unset -f _retry_status_case

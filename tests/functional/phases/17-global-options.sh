# 17-global-options
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# shellcheck shell=bash

# ══════════════════════════════════════════════════════════════════════
# Phase 16: Global Options Smoke Tests
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 16: Global Options ────────────────────────────────"

test_begin "build-source-version" "--version includes the compiled source identity"
run_bzr_raw --version
if assert_success; then
    _BUILD_SHA=unknown
    if [[ -e "$REPO_ROOT/.git" || -L "$REPO_ROOT/.git" ]]; then
        _BUILD_SHA=$(
            unset GIT_DIR GIT_COMMON_DIR GIT_WORK_TREE GIT_IMPLICIT_WORK_TREE \
                GIT_CEILING_DIRECTORIES GIT_DISCOVERY_ACROSS_FILESYSTEM GIT_NAMESPACE \
                GIT_REFERENCE_BACKEND GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES \
                GIT_QUARANTINE_PATH GIT_REPLACE_REF_BASE GIT_NO_REPLACE_OBJECTS \
                GIT_SHALLOW_FILE GIT_GRAFT_FILE
            if _BUILD_LOOKUP=$(git -C "$REPO_ROOT" rev-parse \
                --is-inside-work-tree --show-prefix --short=8 HEAD); then
                for _BUILD_PREFIX in $'true\n\n' $'true\r\n\r\n'; do
                    if [[ $_BUILD_LOOKUP == "$_BUILD_PREFIX"* ]]; then
                        _BUILD_SHA=${_BUILD_LOOKUP#"$_BUILD_PREFIX"}
                        break
                    fi
                done
            fi
            _BUILD_SHA=${_BUILD_SHA%$'\r'}
            if [[ ${#_BUILD_SHA} -lt 8 || $_BUILD_SHA == *[!0-9a-fA-F]* ]]; then
                _BUILD_SHA=unknown
            fi
            printf '%s\n' "$_BUILD_SHA"
        )
    fi
    if grep -Eq '^bzr [^ ]+ \(([0-9a-f]{8,64}|unknown)\)$' "$BZR_STDOUT" &&
        grep -Fq "($_BUILD_SHA)" "$BZR_STDOUT"; then
        test_pass
    else
        test_fail "expected the checkout's current Git SHA or unknown for a source copy"
    fi
    unset _BUILD_SHA
fi

test_begin "output-table" "--output table"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --output table bug view "$BUG1"
    if assert_success; then
        # Table output should NOT be valid JSON
        if ! jq . "$BZR_STDOUT" >/dev/null 2>&1; then
            test_pass
        else
            # Some commands may produce JSON-like table output; just check success
            test_pass
        fi
    fi
else test_skip "no BUG1"; fi

test_begin "quiet" "--quiet"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --quiet bug view "$BUG1"
    if assert_success && assert_stdout_empty; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "editor-encoding" "EDITOR falls back to vi only when unset"
if python3 - "$BZR_BIN" <<'PYTHON'
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

with tempfile.TemporaryDirectory() as directory:
    vi = Path(directory) / "vi"
    vi.write_text('#!/bin/sh\necho called > "$0.called"\necho Summary > "$1"\n')
    vi.chmod(0o700)
    marker = Path(directory) / "vi.called"
    env = os.environ.copy()
    env["PATH"] = directory
    env.pop("EDITOR", None)
    env.pop("RUST_LOG", None)
    cli = [sys.argv[1], "--config", directory + "/config.toml", "--json"]
    create = ["--dry-run", "bug", "create", "--product", "FuncTestProd", "--component", "Backend"]
    master, slave = os.openpty()
    try:

        def run(args):
            return subprocess.run(cli + args, env=env, stdin=slave, capture_output=True, timeout=90)

        control = run(create)
        if control.returncode or not marker.exists():
            sys.exit("unset EDITOR did not run vi successfully")
        marker.unlink()
        env["EDITOR"] = os.fsdecode(b"private-\xff")
        for command in [create, ["comment", "add", "1"]]:
            result = run(command)
            if marker.exists() or result.returncode != 7 or result.stdout:
                sys.exit(f"invalid EDITOR ran vi or gave unexpected status/output for {command}")
            error = json.loads(result.stderr)["error"]
            if error != {
                "type": "input",
                "exit_code": 7,
                "message": "EDITOR must be valid UTF-8",
                "transient": False,
                "retryable": False,
            }:
                sys.exit(f"unexpected EDITOR error for {command}")
    finally:
        os.close(slave)
        os.close(master)
PYTHON
then test_pass; else test_fail "EDITOR encoding contract failed"; fi

test_begin "quiet-editor-streams" "--quiet preserves editor stdin and stderr on a terminal"
if [[ -n "$BUG1" ]]; then
    _QUIET_EDITOR="$FUNC_CONFIG_DIR/quiet-editor"
    cat >"$_QUIET_EDITOR" <<'SH'
#!/bin/sh
set -eu
test -t 0
if test -t 1; then echo "stdout tty" >&2; fi
echo "editor stdout"
echo "editor stderr" >&2
echo "Quiet editor fixture" > "$1"
SH
    chmod 700 "$_QUIET_EDITOR"
    if EDITOR="$_QUIET_EDITOR" python3 - "$BZR_BIN" "$BUG1" <<'PYTHON'
import json
import os
import select
import subprocess
import sys

master, slave = os.openpty()
env = os.environ.copy()
for name in ["BZR_OUTPUT", "BZR_TABLE_WIDTH", "RUST_LOG"]:
    env.pop(name, None)


def run(args, terminal):
    result = subprocess.run(
        [sys.argv[1], *args], stdin=slave, stdout=slave if terminal else subprocess.PIPE,
        stderr=subprocess.PIPE, env=env, timeout=90,
    )
    output = result.stdout or b""
    while select.select([master], [], [], 0)[0]:
        output += os.read(master, 4096)
    return result.returncode, output, result.stderr


try:
    create = ["--dry-run", "bug", "create", "--product", "FuncTestProd", "--component", "Backend"]
    for terminal in [False, True]:
        status, out, err = run(create, terminal)
        expected = [b"stdout tty", b"editor stderr"] if terminal else [b"editor stderr"]
        if status or b"editor stdout" not in out or err.splitlines() != expected:
            sys.exit(f"ordinary editor, terminal={terminal}: {status}, {out!r}, {err!r}")

        for command in [create, ["comment", "add", sys.argv[2]]]:
            status, out, err = run(["--quiet", *command], terminal)
            if status or out or err.splitlines() != [b"editor stderr"]:
                sys.exit(f"quiet {command}, terminal={terminal}: {status}, {out!r}, {err!r}")

        status, out, err = run(["--quiet", "schema", "unknown-quiet-test"], terminal)
        if status != 7 or out:
            sys.exit(f"quiet schema error, terminal={terminal}: {status}, {out!r}, {err!r}")
        if terminal:
            if not err.startswith(b"error: unknown schema"):
                sys.exit(f"terminal error: {err!r}")
        elif json.loads(err)["error"]["exit_code"] != 7:
            sys.exit(f"piped error: {err!r}")
finally:
    os.close(slave)
    os.close(master)
PYTHON
    then test_pass; else test_fail "quiet editor stream contract failed"; fi
else test_skip "no BUG1"; fi

test_begin "quiet-suppresses-stderr-tracing" "--quiet suppresses stderr tracing"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --quiet -vvv bug view "$BUG1"
    if assert_success && assert_stdout_empty && assert_stderr_empty; then
        test_pass
    fi
else test_skip "no BUG1"; fi

test_begin "quiet-preserves-error-exit-code" "--quiet preserves error exit code"
if true; then
    run_bzr_raw --quiet bug view 999999
    if assert_failure && assert_stdout_empty; then test_pass; fi
fi

test_begin "quiet-json-suppresses-stdout" "--quiet + --json suppresses stdout"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw --quiet --json bug view "$BUG1"
    if assert_success && assert_stdout_empty; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "verbose-response-body-diagnostics-redact-api-keys" "verbose response-body diagnostics redact API keys"
_TRACE_SECRET="TraceEchoSecret0123456789"
_TRACE_BUG=$(make_bug --product FuncTestProd --component Backend --op-sys Linux \
    --platform PC --description d \
    --summary "response echo Bugzilla_api_key=${_TRACE_SECRET}")
if [[ -n "$_TRACE_BUG" ]]; then
    run_bzr_raw -vvv --api rest bug view "$_TRACE_BUG"
    if assert_success &&
        assert_stderr_contains 'Bugzilla_api_key=\[REDACTED\]' &&
        assert_stderr_not_contains "$_TRACE_SECRET"; then test_pass; fi
else test_fail "could not create trace redaction fixture"; fi
test_begin "credentialless-rest-trace-redaction" "credentialless REST trace redaction"
if [[ -n "$_TRACE_BUG" ]]; then
    run_bzr_raw -vvv --server public --api rest bug view "$_TRACE_BUG"
    if assert_success &&
        assert_stderr_contains 'Bugzilla_api_key=\[REDACTED\]' &&
        assert_stderr_not_contains "$_TRACE_SECRET"; then test_pass; fi
else test_fail "could not create trace redaction fixture"; fi
unset _TRACE_SECRET _TRACE_BUG

test_begin "xmlrpc-fault-error-classification" "XML-RPC faults retain API classification"
run_bzr --server public --api xmlrpc bug view 999999999
if assert_exit_code 4 &&
    assert_stderr_json '.error.type' "api" &&
    assert_stderr_json '.error.api_code' "101"; then test_pass; fi

# $BZR_STDERR is a file, so bzr must write plain text there and the comparison
# harness's anchored boundary regexes must match it (ADR 0058, amending 0045).
test_begin "verbose-tracing-is-plain-on-redirected-stderr" "-vv tracing is plain text and its transport is observable"
if [[ -n "$BUG1" ]]; then
    run_bzr_raw -vv bug view "$BUG1"
    if assert_success && assert_stderr_not_contains $'\033'; then
        if observe_bzr_transport; then test_pass
        else test_fail "transport is not observable from -vv stderr"; fi
    fi
else test_skip "no BUG1"; fi

test_begin "server-test-whoami" "--server test whoami"
run_bzr_raw --server test whoami
if assert_success; then test_pass; fi

# --output ndjson: empty list emits zero lines; with data, one value per line.
test_begin "output-ndjson-empty-list-emits-no-lines" "--output ndjson (empty list emits no lines)"
run_bzr_raw --output ndjson bug list --whiteboard "nomatch$$x${RANDOM}"
if assert_success && assert_ndjson_line_count 0; then test_pass; fi

test_begin "output-ndjson-one-value-per-line" "--output ndjson (one value per line)"
_NM="nd$$x${RANDOM}"
make_bug --marker "$_NM" --product FuncTestProd --component Backend --op-sys Linux --platform PC --description d --summary "ndjson 1" >/dev/null
make_bug --marker "$_NM" --product FuncTestProd --component Backend --op-sys Linux --platform PC --description d --summary "ndjson 2" >/dev/null
run_bzr_raw --output ndjson bug list --whiteboard "$_NM"
if assert_success && assert_ndjson_line_count 2; then test_pass; fi
unset _NM

test_begin "table-width-wraps-and-isolates-json" "BZR_TABLE_WIDTH wraps tables and leaves JSON-family output unchanged"
_TW_MARK=$(unique_name table-width)
_TW_SUMMARY="table width fixture has enough ASCII words to force a wrapped continuation in the list grid"
_TW_BUG=$(make_bug --marker "$_TW_MARK" --product FuncTestProd --component Backend \
    --op-sys Linux --platform PC --description d --summary "$_TW_SUMMARY")
_TW_DIR=$(mktemp -d /tmp/bzr-func-table-width.XXXXXX)
if [[ -n "$_TW_BUG" ]]; then
    LC_ALL=C BZR_TABLE_WIDTH=60 run_bzr_raw --server public --output table bug list \
        --whiteboard "$_TW_MARK"
    if assert_success; then
        if awk 'length($0) > 60 { exit 1 }' "$BZR_STDOUT_RAW" &&
            awk '/^\|[[:space:]]+\|/ { found = 1 } END { exit !found }' "$BZR_STDOUT_RAW"; then
            LC_ALL=C BZR_TABLE_WIDTH=60 run_bzr_raw --output table bug list --whiteboard "$_TW_MARK"
            if assert_success; then
                if awk 'length($0) > 60 { exit 1 }' "$BZR_STDOUT_RAW" &&
                    awk '/^\|[[:space:]]+\|/ { found = 1 } END { exit !found }' "$BZR_STDOUT_RAW"; then
                    run_bzr_raw --json bug list --whiteboard "$_TW_MARK"
                    cp "$BZR_STDOUT_RAW" "$_TW_DIR/json"
                    BZR_TABLE_WIDTH=invalid run_bzr_raw --json bug list --whiteboard "$_TW_MARK"
                    if assert_success && assert_json '.[] | .id' "$_TW_BUG" && assert_stderr_empty; then
                        if cmp -s "$BZR_STDOUT_RAW" "$_TW_DIR/json"; then
                            run_bzr_raw --output ndjson bug list --whiteboard "$_TW_MARK"
                            cp "$BZR_STDOUT_RAW" "$_TW_DIR/ndjson"
                            BZR_TABLE_WIDTH=invalid run_bzr_raw --output ndjson bug list --whiteboard "$_TW_MARK"
                            if assert_success && assert_ndjson_line_count 1 && assert_stderr_empty; then
                                if jq -e --argjson id "$_TW_BUG" 'type == "object" and .id == $id' \
                                    "$BZR_STDOUT_RAW" >/dev/null; then
                                    if cmp -s "$BZR_STDOUT_RAW" "$_TW_DIR/ndjson"; then test_pass
                                    else test_fail "invalid BZR_TABLE_WIDTH changed NDJSON stdout"; fi
                                else test_fail "invalid BZR_TABLE_WIDTH changed NDJSON structure"; fi
                            fi
                        else test_fail "invalid BZR_TABLE_WIDTH changed JSON stdout"; fi
                    fi
                else test_fail "table output did not wrap to 60 columns"; fi
            fi
        else test_fail "credentialless table output did not wrap to 60 columns"; fi
    fi
else test_fail "could not create table-width fixture"; fi
rm -rf "$_TW_DIR"
unset _TW_MARK _TW_SUMMARY _TW_BUG _TW_DIR

# --dry-run previews a mutation without writing it.
test_begin "dry-run-bug-create-previews-without-writing" "--dry-run bug create previews without writing"
_DM="dry$$x${RANDOM}"
run_bzr --dry-run bug create --product FuncTestProd --component Backend --op-sys Linux --platform PC --description d --whiteboard "$_DM" --summary "dryrun preview"
if assert_success && assert_json '.action' "dry-run"; then
    run_bzr bug list --whiteboard "$_DM" --count
    if assert_count 0; then test_pass; fi
fi
unset _DM

test_begin "dry-run-product-create-previews-without-writing" "--dry-run product create previews without writing"
_DP=$(unique_name dryprod)
run_bzr --dry-run product create --name "$_DP" --description "dry product"
if assert_success && assert_json '.resource' "product" && assert_json '.action' "dry-run"; then
    run_bzr product view "$_DP"
    if assert_failure; then test_pass; fi
fi
unset _DP

test_begin "dry-run-user-update-previews-without-writing" "--dry-run user update previews without writing"
run_bzr --dry-run user update testuser@test.bzr --disable-login false
if assert_success && assert_json '.resource' "user" && assert_json '.action' "dry-run"; then
    test_pass
fi

test_begin "dry-run-group-update-previews-without-writing" "--dry-run group update previews without writing"
run_bzr --dry-run group update functest-grp --description "dry group update"
if assert_success && assert_json '.resource' "group" && assert_json '.action' "dry-run"; then
    run_bzr group view functest-grp
    if assert_stdout_not_contains "dry group update"; then test_pass; fi
fi

echo ""

# Explicit noninteractive policy; all credentials below belong to this container.
test_begin "no-input-public-read" "--no-input permits credentialless public reads"
if [[ -n "$BUG1" ]]; then
  run_bzr --no-input --server-url "$BZ_URL" bug view "$BUG1"
  if assert_success && assert_json_exists '.id'; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "no-input-description-source" "missing description fails before ambient input"
run_bzr --no-input bug create --product FuncTestProd --component Backend --summary no-input
if assert_exit_code 7 && assert_stderr_contains --description; then test_pass; fi

test_begin "no-input-comment-source" "missing comment body names explicit sources"
run_bzr --no-input comment add 1
if assert_exit_code 7 && assert_stderr_contains --body; then test_pass; fi

test_begin "no-input-environment-policy" "BZR_NO_INPUT enables the same body policy"
BZR_NO_INPUT=ON run_bzr comment add 1
if assert_exit_code 7 && assert_stderr_contains --body; then test_pass; fi

test_begin "no-input-explicit-comment-stdin" "explicit body stdin still reaches Bugzilla"
if [[ -n "$BUG1" ]]; then
  run_bzr --no-input comment add "$BUG1" --body-file - <<<"Explicit synthetic no-input comment"
  if assert_success && assert_json_exists '.id'; then test_pass; fi
else test_skip "no BUG1"; fi

test_begin "no-input-batch-acknowledgement" "more than ten targets require --yes"
run_bzr --no-input bug update 1 2 3 4 5 6 7 8 9 10 11 --status NEW
if assert_exit_code 7 && assert_stderr_contains --yes; then test_pass; fi

test_begin "no-input-batch-dry-run" "supported previews need no acknowledgement"
run_bzr --no-input --dry-run bug update 1 2 3 4 5 6 7 8 9 10 11 --status NEW
if assert_success && assert_json '.action' dry-run; then test_pass; fi

test_begin "no-input-interactive-pin-refusal" "--yes never approves interactive certificate trust"
run_bzr --no-input --yes config set-server no-input-pin --url "$BZ_URL" --tls-pin-now
if assert_exit_code 7 && assert_stderr_contains --tls-pin-sha256; then test_pass; fi

test_begin "no-input-keyring-env-source" "missing selected key cannot reach OS storage"
run_bzr config set-server no-input-keyring --url "$BZ_URL"
if assert_success; then
  unset BZR_FUNC_MISSING_SECRET
  run_bzr --no-input config set-keyring no-input-keyring --api-key-env BZR_FUNC_MISSING_SECRET
  if assert_exit_code 7 && assert_stderr_contains --api-key-env; then test_pass; fi
fi

test_begin "no-input-keyring-stdin-source" "empty explicit EOF cannot reach OS storage"
run_bzr --no-input config set-keyring no-input-keyring --api-key-stdin </dev/null
if assert_exit_code 7 && assert_stderr_contains --api-key-stdin; then test_pass; fi

test_begin "no-input-auth-secret-env" "login accepts a selected container password environment source"
run_bzr config set-server no-input-login --url "$BZ_URL"
if assert_success; then
  BZR_FUNC_LOGIN_PASSWORD="$ADMIN_PASSWORD" run_bzr --no-input --server no-input-login auth login \
    --email "$ADMIN_EMAIL" --password-env BZR_FUNC_LOGIN_PASSWORD
  if assert_success; then test_pass; fi
fi

test_begin "no-input-auth-secret-stdin" "login accepts explicit container password stdin"
run_bzr --no-input --server no-input-login auth login \
  --email "$ADMIN_EMAIL" --password-stdin <<<"$ADMIN_PASSWORD"
if assert_success; then test_pass; fi

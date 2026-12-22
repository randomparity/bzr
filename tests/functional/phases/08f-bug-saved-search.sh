# 08f-bug-saved-search
# Sourced by run-tests.sh in order; assumes lib.sh helpers and the
# orchestrator preamble (constants, shared globals, cleanup trap).
# Reads: BZ_URL. Creates: nothing.
# shellcheck shell=bash
#
# Exercises `bug search --saved-search` / `--sharer` against a real container.
# Resolving a saved search is a Red Hat Bugzilla extension that no supported
# image implements, so the refusal path (ADR-0052, exit 15) is the primary case
# here rather than an edge case, and the success path cannot be exercised — the
# wiremock tests in src/commands/bug/search_tests.rs carry that. All arms use
# the stock server. Only the concurrent profile check needs a POSIX file-lock fixture.
#
# What this phase can and cannot establish (ADR-0052 amendment, 2026-09-06).
# The probe now follows the transport in use, and no supported image advertises
# the RedHat extension, so a POSITIVE capability verdict is not obtainable here
# at all — that lives in the wiremock tier, which can mount an advertising
# XML-RPC response beside a failing REST surface. What a real container proves
# is the probe MECHANISM and the negative verdict: which transport carried the
# probe, from the RUST_LOG debug trace, and that the response was really
# received and parsed. (ADR 0061's shaped proxy can synthesize a positive
# advertisement, but it rewrites /rest/extensions only and carries no XML-RPC
# handling, so it does not cover the XML-RPC path asserted here.) The latter is why these tests assert the *absent*
# wording rather than only exit 15 — absent and undetermined share exit 15, so
# the exit code alone would pass whether the probe worked, silently failed, or
# never fired.

# ══════════════════════════════════════════════════════════════════════
# Phase 8f: Bug search --saved-search (capability refusal)
# ══════════════════════════════════════════════════════════════════════
echo "── Phase 8f: Bug search --saved-search ─────────────────────"

_SS_NAME="bzr-func-saved-search"

# Ordering matters for the two CONFIGURED-server arms: the capability answer is
# cached per server in the shared XDG config this run uses, so the FIRST
# --saved-search invocation is the only cache miss. Run the XML-RPC case first,
# so it is the one that actually issues the probe; the REST case then covers the
# cache-hit path. `RUST_LOG` assertions pin which is which rather than leaving
# it to position.
#
# The two --server-url arms further down are deliberately NOT part of that
# ordering: an inline connection has no config entry, so the gate never reads or
# writes the cache (capability.rs short-circuits on ctx.inline_server()), and
# each is a fresh probe regardless of position.
test_begin "bug-search-saved-search-refused-over-xmlrpc" "bug search --saved-search refused over XML-RPC (cache miss)"
RUST_LOG=bzr=debug run_bzr --api xmlrpc bug search --saved-search "$_SS_NAME"
if assert_exit_code 15 &&
    assert_stderr_contains 'unsupported_server_capability' &&
    assert_stderr_contains 'capability_status":"absent'; then
    test_pass
fi

test_begin "bug-search-saved-search-refused-over-rest" "bug search --saved-search refused over REST (cache hit)"
RUST_LOG=bzr=debug run_bzr --api rest bug search --saved-search "$_SS_NAME"
if assert_exit_code 15 &&
    assert_stderr_contains 'unsupported_server_capability' &&
    assert_stderr_contains 'RedHat' &&
    assert_stderr_not_contains "${BZ_URL}/rest/extensions"; then
    test_pass
fi

# The transport discriminators. Inline --server-url so neither depends on cache
# state or on the arms above. Each asserts three independent things: the verdict
# is *absent* (so the response was received AND parsed — a broken adapter flips
# this to undetermined), the probe went over the transport asked for, and it did
# NOT go over the other one. Wire evidence from the debug trace, not position.
test_begin "bug-search-saved-search-probes-over-xmlrpc" "--api xmlrpc probes extensions over XML-RPC, not REST"
RUST_LOG=bzr=debug run_bzr --server-url "$BZ_URL" --api xmlrpc bug search --saved-search "$_SS_NAME"
if assert_exit_code 15 &&
    assert_stderr_contains 'unsupported_server_capability' &&
    assert_stderr_contains 'does not implement' &&
    assert_stderr_contains 'Bugzilla.extensions' &&
    assert_stderr_not_contains "${BZ_URL}/rest/extensions"; then
    test_pass
fi

test_begin "bug-search-saved-search-probes-over-rest" "--api rest probes extensions over REST, not XML-RPC"
RUST_LOG=bzr=debug run_bzr --server-url "$BZ_URL" --api rest bug search --saved-search "$_SS_NAME"
if assert_exit_code 15 &&
    assert_stderr_contains 'does not implement' &&
    assert_stderr_contains "${BZ_URL}/rest/extensions" &&
    assert_stderr_not_contains 'Bugzilla.extensions'; then
    test_pass
fi

test_begin "bug-search-saved-search-refusal-names-the-search" "refusal names the requested saved search"
run_bzr bug search --saved-search "$_SS_NAME"
if assert_exit_code 15 && assert_stderr_contains "$_SS_NAME"; then
    test_pass
fi

test_begin "bug-search-saved-search-sharer-refused" "bug search --saved-search --sharer refused"
run_bzr bug search --saved-search "$_SS_NAME" --sharer 112233
if assert_exit_code 15 && assert_stderr_contains 'unsupported_server_capability'; then
    test_pass
fi

test_begin "bug-search-saved-search-count-refused" "bug search --saved-search --count refused before counting"
run_bzr bug search --saved-search "$_SS_NAME" --count
if assert_exit_code 15 && assert_stdout_empty; then
    test_pass
fi

test_begin "inline-server-url-bug-search-saved-search-refused" "inline --server-url bug search --saved-search refused"
run_bzr --server-url "$BZ_URL" bug search --saved-search "$_SS_NAME"
if assert_exit_code 15 && assert_stderr_contains 'unsupported_server_capability'; then
    if grep -Fq -- "at ${BZ_URL%/}" "$BZR_STDERR"; then
        test_pass
    else
        test_fail "capability diagnostic does not name the expected inline endpoint"
    fi
fi

test_begin "bug-search-saved-search-rejects-query" "bug search rejects --saved-search with a query"
run_bzr bug search "some text" --saved-search "$_SS_NAME"
if assert_exit_code 2; then test_pass; fi

test_begin "bug-search-saved-search-rejects-from-url" "bug search rejects --saved-search with --from-url"
run_bzr bug search --from-url "${BZ_URL}/buglist.cgi?bug_id=1" --saved-search "$_SS_NAME"
if assert_exit_code 2; then test_pass; fi

test_begin "bug-search-sharer-requires-saved-search" "bug search --sharer requires --saved-search"
run_bzr bug search "some text" --sharer 1
if assert_exit_code 2; then test_pass; fi

test_begin "bug-search-sharer-rejects-non-numeric" "bug search --sharer rejects a non-numeric ID"
run_bzr bug search --saved-search "$_SS_NAME" --sharer not-a-number
if assert_exit_code 2; then test_pass; fi

test_begin "bug-search-saved-search-rejects-empty-name" "bug search rejects an empty --saved-search name"
run_bzr bug search --saved-search ""
if assert_exit_code 7 && assert_stderr_contains 'non-empty'; then
    test_pass
fi

# Connection setup persists the detected API mode before the capability gate.
# Hold that write under a private config lock to switch the default after selection.
test_begin "bug-search-cache-keeps-connected-default" "cache stays on the connected profile"
if ! python3 -c 'import fcntl' 2>/dev/null; then
    test_skip "requires the POSIX Python file-lock fixture"
elif python3 - "$BZR_BIN" "$BZ_URL" <<'PY'
import fcntl
import json
import os
import re
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def run_after_config_change(command, config, replacement):
    with config.with_name("config.lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        # The wait notice is a bzr=warn tracing event; pin the filter (ADR 0142).
        with subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                              bufsize=0, env=dict(os.environ, RUST_LOG="bzr=warn")) as child:
            try:
                notice = b"waiting for another bzr process"
                pending = b""
                deadline = time.monotonic() + 60
                while notice not in pending:
                    remaining = deadline - time.monotonic()
                    if remaining <= 0 or not select.select([child.stderr], [], [], remaining)[0]:
                        raise RuntimeError("CLI did not reach the config lock within 60 seconds")
                    chunk = os.read(child.stderr.fileno(), 4096)
                    if not chunk:
                        raise RuntimeError("CLI exited before waiting on the config lock")
                    pending = pending[-len(notice):] + chunk
                config.write_bytes(replacement)
                fcntl.flock(lock, fcntl.LOCK_UN)
                _, stderr = child.communicate(timeout=60)
            finally:
                child.kill()
    return child.returncode, stderr


def confirms_absence(stderr, name):
    error = json.loads(stderr.splitlines()[-1])["error"]
    return error.get("capability_status") == "absent" and f"server '{name}'" in error["message"]


binary, url = sys.argv[1:]
with tempfile.TemporaryDirectory() as directory:
    config = Path(directory, "config.toml")
    profiles = f'[servers.original]\nurl = "{url}"\n[servers.other]\nurl = "{url}"\n'
    config.write_text('default_server = "original"\n' + profiles)
    config.chmod(0o600)
    command = [binary, "--config", str(config), "--json", "--api", "rest",
               "bug", "search", "--saved-search", "cache-ownership"]
    status, stderr = run_after_config_change(
        command, config, ('default_server = "other"\n' + profiles).encode())
    if status != 15 or not confirms_absence(stderr, "original"):
        raise RuntimeError(f"unexpected capability answer (exit {status}): {stderr!r}")
    # Check the config before a second probe can fill in any missing keys. One
    # valid cache hit below accounts for this single set of capability keys.
    saved = config.read_text()
    for key in ("server_extensions", "server_extensions_known"):
        if len(re.findall(rf"^{key}\s*=", saved, re.MULTILINE)) != 1:
            raise RuntimeError(f"expected exactly one stored {key}")
    if "[servers.original.discovery]" not in saved:
        raise RuntimeError("expected the capability answer in endpoint-bound discovery")
    if not re.search(r"^server_extensions\s*=\s*\[\s*\]", saved, re.MULTILINE):
        raise RuntimeError("expected an empty stock-server capability list")
    # The explicit original must hit its cache. The implicit default must still be
    # other and issue its first probe, even though both names use the same URL.
    for selection, name, fresh in ((["--server", "original"], "original", False),
                                   ([], "other", True)):
        lookup = subprocess.run(command[:1] + selection + command[1:], stdout=subprocess.DEVNULL,
                                stderr=subprocess.PIPE, timeout=60,
                                env=dict(os.environ, RUST_LOG="bzr=debug"))
        probed = f"{url}/rest/extensions".encode() in lookup.stderr
        if (lookup.returncode != 15 or not confirms_absence(lookup.stderr, name)
                or probed != fresh):
            raise RuntimeError(f"unexpected capability cache or server selection for {name}")
    # The anonymous request can complete after its named profile is removed.
    config.write_text('default_server = "original"\n' + profiles)
    replacement = b"# Operator removed the profile while detection was running.\n"
    info = [binary, "--config", str(config), "--json", "server", "info"]
    status, stderr = run_after_config_change(info, config, replacement)
    if status != 0:
        raise RuntimeError(f"credentialless server info failed (exit {status}): {stderr!r}")
    if config.read_bytes() != replacement:
        raise RuntimeError("detection rewrote the replacement config")
PY
then
    test_pass
else
    test_fail "credentialless saved-search did not preserve the connected profile"
fi

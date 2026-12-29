# Test the triage fixture against a selected bzr

Prove the two readers see different blocker state and the request persists.
Run the pinned fixture's own test in a fresh project following ADR 0293.
Use Python's standard library for isolation and evidence checks, with Git,
Make, Docker Compose and uv behind the existing smoke helpers.

Expected implementation size: 300–395 changed lines (M) — code 120–150, tests 160–210, docs 20–35.

The two fault candidates and cleanup checks explain the extra lines above the
M planning reference. Both exercise one command and the same isolated lifecycle.

## Global Constraints

Use the live smoke prerequisites on Linux or macOS, local Docker Compose with
`--wait` and `--wait-timeout`, and uv with Python 3.11 for the fixture.
Keep the Rust 1.89.0 floor and the mandatory functional matrix. Use the standard library.

## File map

Create `tests/live/triage.py` to select and check the binary and run the
disposable test. Create `tests/live/triage_profile.py` for separate profiles,
`tests/live/test_triage.py` for focused checks and `tests/live/triage.md`
for reproductions. Neither the shared smoke helpers nor their callers migrate.
The fixture owns reader and flag semantics. No path is replaced.

## Task 1. Prove the candidate against disposable triage state

### Interfaces

Run `python3 -B tests/live/triage.py PATH`. Use the existing `live_test`
helpers. The pinned test reads `BZ_PORT` and `BZR_LIVE_BZR`. Its client
passes `--server-email` and `BZR_LIVE_API_KEY` to the launcher. Each
candidate receives the original arguments. No later task consumes these files.

### Verification

- Mode: focused-test. Profile selection and forwarding in `test_profiles`.
  Without isolation the two homes coincide. Run `python3 -B tests/live/test_triage.py`.
- Mode: focused-test. Lifecycle, identity, safe output and cleanup in
  `test_runs` and `test_controls`. Missing checks let mismatches or failed cleanup pass.
  Run `python3 -B tests/live/test_triage.py`.
- Mode: focused-test. The pinned case must reject a visible blocker and a
  lost request. Run `python3 -B tests/live/test_triage.py target/debug/bzr`
  after `cargo build --locked`. Ignoring the fixture failure breaks the negative controls.
  Run `python3 -B tests/live/triage.py target/debug/bzr` for the success case.
- Mode: task-test-not-applicable. Usage prose has no machine reader. Exercise
  its commands above and manually compare the documented pin and roles.

### Steps

1. Create `tests/live/test_triage.py` with these offline checks. The optional
   binary selects two live controls using temporary executable proxies.

```python
import io
import os
import signal
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

import triage

SHA = "1" * 40
VERSION = "bzr 1 (" + SHA[:8] + ")"
OTHER = "bzr 1 (abcdef01)"


class TriageTest(unittest.TestCase):
    def test_profiles(self):
        with tempfile.TemporaryDirectory() as temp:
            env = dict(os.environ, HOME=temp, TRIAGE_BINARY=sys.executable, BZR_LIVE_API_KEY="test")
            homes = []
            for login in ("member", "nonmember", "member"):
                code = "import os;print(os.environ['HOME'],os.environ['BZR_LIVE_API_KEY'])"
                args = [triage.LAUNCHER, "-c", code, "--server-email", login]
                home, key = subprocess.check_output(args, env=env, text=True).rsplit(maxsplit=1)
                self.assertEqual(key, "test")
                self.assertEqual(Path(home).parent, Path(temp))
                homes.append(home)
            self.assertNotEqual(homes[0], homes[1])
            self.assertEqual(homes[0], homes[2])

    def test_controls(self):
        failure = "FAILED triage: fixture test failed at triage_live.py:71"
        with self.assertRaises(RuntimeError):
            confirm(1, failure + "\nFAILED workspace: OSError", 71)
        signals = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)
        original = {sig: signal.getsignal(sig) for sig in signals}
        try:
            with patch.object(triage.live, "CANCELLED", False):
                triage.handle_signals()
                self.assertIs(signal.getsignal(signal.SIGTERM), triage.live.cancel)
                signal.raise_signal(signal.SIGTERM)
                with self.assertRaises(RuntimeError):
                    confirm(1, failure, 71)
        finally:
            for sig, handler in original.items():
                signal.signal(sig, handler)

    def test_runs(self):
        for fault in (
            "", "version", "config", "up", "port", "missing", "skip", "fail", "swap",
            "clean", "leftover", "missing-ready", "io", "cancel", "early-swap",
            "wrong-sha", "reported-sha", "reported-version"
        ):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as temp:
                self.attempt(Path(temp), fault)

    def attempt(self, root, fault):
        binary = root / "candidate"
        binary.write_bytes(b"original")
        calls = []

        def command(args, *, cwd, env, **kwargs):
            name, arg = args[:2]
            calls.append(arg)
            reply = ""
            if name == "git":
                reply = SHA
            elif arg == "--version":
                reply = {"version": "private", "wrong-sha": OTHER}.get(fault, VERSION)
            elif name == "make":
                reply = self.make(arg, cwd, env, binary=binary, fault=fault)
            elif arg == "compose":
                reply = "127.0.0.1:" + env["BZ_PORT"] if fault != "port" else ""
            elif name == "uv":
                return self.fixture(args, env, binary, fault)
            return subprocess.CompletedProcess(args, int(arg == fault), reply.encode(), b"private")

        self.run_check(command, binary, fault, calls)

    def make(self, goal, cwd, env, *, binary, fault):
        if goal == "init" and fault != "config":
            (cwd / ".env").touch()
        if goal == "up":
            return self.start(binary, fault)
        if goal == "clean":
            self.assertEqual(env["CONFIRM_CLEAN"], "1")
            if fault != "leftover":
                (cwd / ".env").unlink()
        return ""

    def start(self, binary, fault):
        if fault == "io":
            raise OSError("private")
        if fault == "cancel":
            triage.live.cancel()
        if fault == "early-swap":
            binary.write_bytes(b"changed")
        ready = "Bugzilla is ready on the configured loopback URL."
        return "" if fault == "missing-ready" else ready

    def fixture(self, args, env, binary, fault):
        self.assertEqual(args[-1], "tests.triage_live.TriageLive.test_triage")
        self.assertEqual(env["TRIAGE_BINARY"], str(binary.absolute()))
        self.assertEqual(env["BZR_LIVE_BZR"], str(triage.LAUNCHER))
        if fault == "swap":
            binary.write_bytes(b"changed")
        pin = SHA if fault == "reported-sha" else triage.live.PIN
        version = OTHER if fault == "reported-version" else VERSION
        lines = [pin, version, triage.ACCEPT]
        err = b"OK (skipped=1)" if fault == "skip" else b"OK"
        if fault == "missing":
            lines.pop()
        if fault == "fail":
            return subprocess.CompletedProcess(args, 1, b"", b"private")
        return subprocess.CompletedProcess(args, 0, "\n".join(lines).encode(), err)

    def run_check(self, command, binary, fault, calls):
        output = io.StringIO()
        env = {"BZ_PORT": "12345", "BZR_LIVE_BZR": str(triage.LAUNCHER)}
        with (
            patch.object(triage.live, "CANCELLED", False),
            patch.object(triage.live, "environment", return_value=env),
            patch.object(triage.live, "checkout", lambda path, env: path.mkdir()),
            patch.object(triage.live, "check_project", return_value="project"),
            patch("subprocess.run", command),
            redirect_stdout(output),
            redirect_stderr(output),
        ):
            self.assertEqual(triage.main(binary), int(bool(fault)))
        self.assertNotIn("private", output.getvalue())
        self.assertEqual("clean" in calls, fault not in ("version", "wrong-sha", "config"))
        if fault == "wrong-sha":
            self.assertIn("FAILED candidate", output.getvalue())
        if fault.startswith("reported-"):
            self.assertIn("FAILED triage", output.getvalue())
        self.assertEqual("triage passed" in output.getvalue(), not fault)


def confirm(status, log, line):
    expected = f"FAILED triage: fixture test failed at triage_live.py:{line}"
    if triage.live.CANCELLED or status != 1 or log.splitlines() != [expected]:
        raise RuntimeError(f"expected only {expected}, received {log}")


def controls(binary):
    triage.handle_signals()
    for args, line in (("bug adjacency", 71), ("attachment update", 99)):
        with tempfile.TemporaryDirectory() as temp:
            proxy = Path(temp) / "candidate"
            proxy.write_text(
                "#!/usr/bin/env python3\nimport os, sys, json\n"
                f"binary = {str(binary.resolve())!r}\n"
                f"if {args!r} in ' '.join(sys.argv[1:]):\n"
                "    key = sys.argv[-1]\n"
                "    data = {'bugs': [{'id': int(key), 'status': 'CONFIRMED'}],\n"
                "            'requests': [{'requested': key, 'bug_id': int(key)}]}\n"
                "    print(json.dumps({'schema_version': 1, 'data': data}))\n"
                "else:\n"
                "    os.execv(binary, [binary, *sys.argv[1:]])\n"
            )
            proxy.chmod(0o700)
            output = io.StringIO()
            with redirect_stderr(output):
                status = triage.main(proxy)
            confirm(status, output.getvalue(), line)
            print(f"detected bad {args}")


if __name__ == "__main__":
    if len(sys.argv) == 2 and not sys.argv[1].startswith("-"):
        controls(Path(sys.argv[1]))
    else:
        unittest.main()
```

2. Run `python3 -B tests/live/test_triage.py`. Expect missing runner. Test the
   behavioral failures too by temporarily sharing homes and dropping validation.
3. Create `tests/live/triage_profile.py` and `chmod +x tests/live/triage_profile.py`.

```python
#!/usr/bin/env python3
"""Run the selected bzr with the fixture login's own temporary home."""

import hashlib
import os
import sys
from pathlib import Path

binary = os.environ["TRIAGE_BINARY"]
env = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"]}
if "TMPDIR" in os.environ:
    env["TMPDIR"] = os.environ["TMPDIR"]
if sys.argv[1:] != ["--version"]:
    email = sys.argv[sys.argv.index("--server-email") + 1]
    home = Path(env["HOME"]) / hashlib.sha256(email.encode()).hexdigest()
    home.mkdir(mode=0o700, exist_ok=True)
    env["HOME"] = str(home)
    env["BZR_LIVE_API_KEY"] = os.environ["BZR_LIVE_API_KEY"]
os.execve(binary, [binary, *sys.argv[1:]], env)
```

4. Create `tests/live/triage.py` with the standalone runner.

```python
"""Exercise one selected bzr against the disposable triage scenario."""

import argparse
import re
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

import live_test as live

LAUNCHER = Path(__file__).resolve().with_name("triage_profile.py")
BOUNDARY = "restrict-blocker"
DIGEST = "da91edc2887800ba3b59f6817cf80391b2cf7d29ffb5e1641a189ca119ace906"
ACCEPT = f"acceptance passed: triage {BOUNDARY} {DIGEST}"


def exercise(fixture, env, version):
    case = "tests.triage_live.TriageLive.test_triage"
    result = subprocess.run(
        ["uv", "run", "--python", "3.11", "python", "-m", "unittest", case],
        cwd=fixture,
        env=env,
        capture_output=True,
        start_new_session=True,
    )
    error = result.stderr.decode(errors="replace").strip()
    if result.returncode:
        frames = re.findall(r'/tests/triage_live\.py", line ([0-9]{1,4}),', error)
        site = f" at triage_live.py:{frames[-1]}" if frames else ""
        raise RuntimeError(f"fixture test failed{site}")
    lines = result.stdout.decode(errors="replace").splitlines()
    live.require(error.endswith("\nOK") or error == "OK", "missing test completion")
    for label, expected in (("revision", live.PIN), ("version", version), ("baseline", ACCEPT)):
        live.require(lines.count(expected) == 1, f"missing or repeated {label}")


def check(binary, root):
    fixture = root / "fixture"
    with live.stage("candidate"):
        sha = live.run("git", "rev-parse", "HEAD")
        checksum = live.digest(binary)
        env = live.environment(root, LAUNCHER)
        env["TRIAGE_BINARY"] = str(binary)
        version = live.run(LAUNCHER, "--version", env=env)
        match = re.fullmatch(r"bzr [\w.+-]+ \(([0-9a-f]{8,40})\)", version)
        live.require(re.fullmatch("[0-9a-f]{40}", sha), "invalid checkout revision")
        live.require(match and sha.startswith(match[1]), "candidate must match checkout HEAD")
        print(f"bzr={sha} bzr-live={live.PIN} {version} sha256={checksum}", flush=True)
        print(f"boundary={BOUNDARY} scenario_sha256={DIGEST}", flush=True)
    with live.stage("fixture"):
        live.checkout(fixture, env)
        project = live.check_project(fixture, env)
        live.run("make", "init", cwd=fixture, env=env)
        live.require((fixture / ".env").is_file(), "missing fixture configuration")
    try:
        with live.stage("up"):
            output = live.run("make", "up", cwd=fixture, env=env)
            ready = "Bugzilla is ready on the configured loopback URL."
            live.require(ready in output.splitlines(), "missing startup confirmation")
            endpoint = live.run(
                "docker", "compose", "--project-name", project, "port", "bugzilla", "80",
                cwd=fixture, env=env,
            )
            live.require(endpoint == "127.0.0.1:" + env["BZ_PORT"], "wrong loopback mapping")
        with live.stage("triage"):
            live.require(live.digest(binary) == checksum, "candidate changed before test")
            exercise(fixture, env, version)
            live.require(live.digest(binary) == checksum, "candidate changed during test")
    finally:
        with live.stage("clean"):
            env["CONFIRM_CLEAN"] = "1"
            live.run("make", "clean", cwd=fixture, env=env)
            live.require(not (fixture / ".env").exists(), "incomplete cleanup")


def main(binary):
    try:
        with tempfile.TemporaryDirectory(prefix="triage-") as temp:
            check(binary.absolute(), Path(temp).resolve())
    except OSError as error:
        print(f"FAILED workspace: {type(error).__name__}", file=sys.stderr)
        return 1
    except RuntimeError:
        # live.stage has already printed the safe diagnostic.
        return 1
    if live.CANCELLED:
        print("FAILED cancellation during cleanup", file=sys.stderr)
        return 1
    print("triage passed")
    return 0


def handle_signals():
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, live.cancel)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    handle_signals()
    sys.exit(main(parser.parse_args().candidate))
```

5. Run the offline command in Verification. Expect three passing tests and a
   nonzero result for the two deliberate breaks separately. Restore the code
   after each. Run the live commands. Expect `triage passed` and two detections.
   Inspect only the reported Compose project if cleanup fails.
6. Add `tests/live/triage.md` with the pin, prerequisites, three commands,
   expected roles, reporting, cleanup and pointer to the smoke guide. Keep
   the private fixture data local. Use the sibling file convention for tests.
7. Run `ruff format tests/live/*triage*.py`, `ruff check tests/live/*triage*.py`,
   `ty check tests/live/*triage*.py`, `git diff --check` and
   `make lint && make test`. Expect zero failures. Inspect the diff and commit
   as `test(live): verify triage readers and attachment requests`.
   Rebuild after committing to verify the new candidate. Run `make functional-test`
   before opening the PR. Expect zero failures.

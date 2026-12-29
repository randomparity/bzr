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
            env = dict(
                os.environ,
                HOME=temp,
                TRIAGE_BINARY=sys.executable,
                BZR_LIVE_API_KEY="test",
            )
            homes = []
            for login in ("member", "nonmember", "member"):
                code = (
                    "import os;print(os.environ['HOME'],os.environ['BZR_LIVE_API_KEY'])"
                )
                args = [triage.LAUNCHER, "-c", code, "--server-email", login]
                home, key = subprocess.check_output(args, env=env, text=True).rsplit(
                    maxsplit=1
                )
                self.assertEqual(key, "test")
                self.assertEqual(Path(home).parent, Path(temp))
                homes.append(home)
            self.assertNotEqual(homes[0], homes[1])
            self.assertEqual(homes[0], homes[2])

    def test_controls(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        binary = Path(temp.name) / "candidate"
        binary.write_bytes(b"initial")
        checksum = triage.live.digest(binary)
        failure = "FAILED triage: fixture test failed at triage_live.py:71"
        with self.assertRaises(RuntimeError):
            confirm(1, failure + "\nFAILED workspace: OSError", 71, binary, checksum)
        signals = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)
        original = {sig: signal.getsignal(sig) for sig in signals}
        try:
            with patch.object(triage.live, "CANCELLED", False):
                triage.handle_signals()
                self.assertIs(signal.getsignal(signal.SIGTERM), triage.live.cancel)
                signal.raise_signal(signal.SIGTERM)
                with self.assertRaises(RuntimeError):
                    confirm(1, failure, 71, binary, checksum)
        finally:
            for sig, handler in original.items():
                signal.signal(sig, handler)
        binary.write_bytes(b"rebuild")
        with self.assertRaisesRegex(RuntimeError, "delegated candidate changed"):
            confirm(1, failure, 71, binary, checksum)

    def test_runs(self):
        for fault in (
            "",
            "version",
            "config",
            "up",
            "port",
            "missing",
            "skip",
            "fail",
            "swap",
            "clean",
            "leftover",
            "missing-ready",
            "io",
            "cancel",
            "early-swap",
            "wrong-sha",
            "reported-sha",
            "reported-version",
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
                self.assertIsNone((os.environ if env is None else env).get("GIT_DIR"))
                reply = SHA
            elif arg == "--version":
                reply = {"version": "private", "wrong-sha": OTHER}.get(fault, VERSION)
            elif name == "make":
                reply = self.make(arg, cwd, env, binary=binary, fault=fault)
            elif arg == "compose":
                reply = "127.0.0.1:" + env["BZ_PORT"] if fault != "port" else ""
            elif name == "uv":
                return self.fixture(args, env, binary, fault)
            return subprocess.CompletedProcess(
                args, int(arg == fault), reply.encode(), b"private"
            )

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
            patch.dict(os.environ, GIT_DIR="/other/checkout/.git"),
            patch("subprocess.run", command),
            redirect_stdout(output),
            redirect_stderr(output),
        ):
            self.assertEqual(triage.main(binary), int(bool(fault)))
        self.assertNotIn("private", output.getvalue())
        self.assertEqual(
            "clean" in calls, fault not in ("version", "wrong-sha", "config")
        )
        if fault == "wrong-sha":
            self.assertIn("FAILED candidate", output.getvalue())
        if fault.startswith("reported-"):
            self.assertIn("FAILED triage", output.getvalue())
        self.assertEqual("triage passed" in output.getvalue(), not fault)


def confirm(status, log, line, binary, checksum):
    triage.live.require(
        triage.live.digest(binary) == checksum, "delegated candidate changed"
    )
    expected = f"FAILED triage: fixture test failed at triage_live.py:{line}"
    if triage.live.CANCELLED or status != 1 or log.splitlines() != [expected]:
        raise RuntimeError(f"expected only {expected}, received {log}")


def controls(binary):
    triage.handle_signals()
    checksum = triage.live.digest(binary)
    print(f"delegated_sha256={checksum}", flush=True)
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
            confirm(status, output.getvalue(), line, binary, checksum)
            print(f"detected bad {args}")


if __name__ == "__main__":
    if len(sys.argv) == 2 and not sys.argv[1].startswith("-"):
        controls(Path(sys.argv[1]))
    else:
        unittest.main()

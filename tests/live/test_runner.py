"""Offline contract checks for make live-test."""

import io
import os
import socket
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

import live_test

SHA = "1" * 40
VERSION = "bzr 1 (" + SHA[:8] + ")"
ACCEPT = "acceptance passed: smoke final " + "2" * 64
GOALS = ["init", "up", "smoke", "search-policy-smoke", "clean"]


class RunnerTest(unittest.TestCase):
    def git(self, args, cwd):
        if args[1] == "fetch":
            self.assertEqual(args[-1], live_test.PIN)
        if args[1] != "rev-parse":
            return ""
        if cwd == live_test.ROOT:
            return SHA[:8] if "--short=8" in args else SHA
        return "0" * 40 if self.fault == "pin" else live_test.PIN

    def cargo(self, args):
        self.assertIn("--locked", args)
        self.assertNotIn("--debug", args)
        target = args[args.index("--target-dir") + 1]
        if "--root" in args:
            self.assertEqual(args[args.index("--path") + 1], ".")
            self.binary = args[args.index("--root") + 1] / "bin/bzr"
        else:
            self.binary = target / "native-triple/release/bzr"
        self.assertTrue(self.binary.is_absolute())
        self.assertFalse(self.binary.exists())
        self.binary.parent.mkdir(parents=True)
        self.binary.write_bytes(b"candidate")
        return ""

    def make(self, goal, cwd, env):
        self.goals.append(goal)
        self.assertEqual(env["DOCKER_HOST"], "unix:///local.sock")
        self.assertTrue(0 < int(env["BZ_PORT"]) <= 65535)
        self.assertNotIn("BZR_CONFIG", env)
        self.assertEqual(Path(env["HOME"]).parent, self.root)
        self.assertEqual(Path(env["BZR_LIVE_BZR"]), self.binary)
        self.assertEqual(cwd.parent, self.root)
        if goal == "init" and self.fault != "init":
            (cwd / ".env").touch()
        if goal == "clean":
            if self.fault == "cancel-clean":
                live_test.cancel()
            self.assertEqual(env["CONFIRM_CLEAN"], "1")
            if self.fault != "leftover":
                (cwd / ".env").unlink()
        if goal == "smoke":
            return self.smoke()
        if goal == "search-policy-smoke":
            return f"search policy smoke: bzr under test: {VERSION}\nsearch policy smoke: OK"
        return "Bugzilla is ready on the configured loopback URL."

    def smoke(self):
        if self.fault == "swap":
            self.binary.write_bytes(b"different")
        if self.fault == "cancel":
            live_test.cancel()
        if self.fault == "stream":
            raise BrokenPipeError()
        second = {"short": "", "mismatch": ACCEPT + "a"}.get(self.fault, ACCEPT)
        reported = "other" if self.fault == "reported" else VERSION
        return f"smoke scenario: bzr under test: {reported}\n{ACCEPT}\n{second}\nsmoke scenario: OK"

    def output(self, args, cwd, env):
        cmd, key = args[:2]
        if cmd == "git":
            return self.git(args, cwd)
        if cmd == "cargo":
            return self.cargo(args)
        if key == "--version":
            self.assertEqual(cmd, self.binary)
            return VERSION
        if cmd == "make":
            return self.make(key, cwd, env)
        replies = {
            "context": "unix:///local.sock",
            "run": "final " + "2" * 64,
            "compose": "127.0.0.1:" + env["BZ_PORT"] if env else "",
        }
        return replies.get(key, "")

    def command(self, args, *, cwd, env, capture_output, start_new_session):
        self.assertTrue(start_new_session)
        self.assertTrue(capture_output)
        text = self.output(args, cwd, env)
        key = args[1]
        if args[0] == "git" and cwd != live_test.ROOT and self.fault == f"git {key}":
            return subprocess.CompletedProcess(args, 128, b"private stdout", b"private stderr")
        if key == "up" and self.fault == "collision":
            with socket.socket() as other, socket.socket() as compose:
                address = ("127.0.0.1", int(env["BZ_PORT"]))
                other.bind(address)
                other.listen()
                with self.assertRaises(OSError):
                    compose.bind(address)
                return subprocess.CompletedProcess(args, 1, b"", b"private")
        if key == "clean" and self.fault == "clean":
            return subprocess.CompletedProcess(args, 1, b"", b"private")
        if key == self.fault:
            text = text.rsplit("\n", 1)[0] + "\nprivate" if key.endswith("smoke") else "private"
        return subprocess.CompletedProcess(args, 0, text.encode(), b"")

    @property
    def root(self):
        return self.binary.parents[2]

    def attempt(self, fault=""):
        self.fault = fault
        self.goals = []
        log = io.StringIO()
        with patch.dict(os.environ, {"BZR_CONFIG": "private"}):
            os.environ.pop("BZR_LIVE_BZR", None)
            with patch.object(live_test, "CANCELLED", False), patch("subprocess.run", self.command):
                with redirect_stdout(log), redirect_stderr(log):
                    code = live_test.main()
        self.assertNotIn("private", log.getvalue())
        self.assertFalse(self.root.exists())
        self.assertEqual(code, int(bool(fault)), log.getvalue())
        return log.getvalue()

    def test_success(self):
        output = self.attempt()
        self.assertEqual(self.goals, GOALS)
        for field in (
            SHA,
            live_test.PIN,
            VERSION,
            "sha256=",
            "2" * 64,
            "boundary=final",
            "duration=",
        ):
            self.assertIn(field, output)
        first = self.root
        self.attempt()
        self.assertNotEqual(first, self.root)

    def test_workspace_errors(self):
        for operation, method in (("setup", "__enter__"), ("cleanup", "__exit__")):
            with self.subTest(operation=operation), tempfile.TemporaryDirectory() as path:
                self.goals = []
                self.fault = ""
                log = io.StringIO()
                with patch("tempfile.TemporaryDirectory") as directory:
                    directory.return_value.__enter__.return_value = path
                    getattr(directory.return_value, method).side_effect = OSError("private")
                    with patch.dict(os.environ), patch("subprocess.run", self.command):
                        os.environ.pop("BZR_LIVE_BZR", None)
                        with redirect_stdout(log), redirect_stderr(log):
                            self.assertEqual(live_test.main(), 1)
                self.assertIn("FAILED workspace " + operation, log.getvalue())
                self.assertNotIn("private", log.getvalue())

    def test_failures(self):
        for fault, stage, expected in (
            ("--version", "build", []),
            ("pin", "fixture", []),
            ("context", "fixture", []),
            ("volume", "fixture", []),
            ("init", "init", ["init"]),
            ("collision", "up", ["init", "up", "clean"]),
            ("up", "up", ["init", "up", "clean"]),
            ("compose", "up", ["init", "up", "clean"]),
            ("run", "scenario", ["init", "up", "clean"]),
            ("cancel-clean", "cancellation", GOALS),
            ("clean", "clean", GOALS),
            ("leftover", "clean", GOALS),
            ("search-policy-smoke", "search-policy-smoke", GOALS),
        ):
            with self.subTest(fault=fault):
                self.assertIn("FAILED " + stage, self.attempt(fault))
                self.assertEqual(self.goals, expected)

    def test_fixture_git_failures(self):
        for operation in ("init", "fetch", "checkout", "rev-parse"):
            with self.subTest(operation=operation), patch.object(live_test, "URL", "private-url"):
                output = self.attempt(f"git {operation}")
                self.assertIn(f"FAILED fixture: git {operation} exited 128\n", output)
                self.assertEqual(self.goals, [])
                for value in ("-q", "--depth=1", "--detach", "HEAD", str(self.root), "local.sock"):
                    self.assertNotIn(value, output)

    def test_smoke_failures(self):
        for fault in ("reported", "short", "mismatch", "swap", "smoke", "cancel", "stream"):
            with self.subTest(fault=fault):
                self.assertIn("FAILED smoke", self.attempt(fault))
                self.assertEqual(self.goals, ["init", "up", "smoke", "clean"])


if __name__ == "__main__":
    unittest.main()

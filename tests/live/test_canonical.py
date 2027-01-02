import io
import os
import re
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

import live_test as live
from release_checks import checked_rows, resolved, signed

DIGEST = "c" * 64


class CanonicalTest(unittest.TestCase):
    def setUp(self):
        self.output = []
        for stream in (redirect_stdout, redirect_stderr):
            capture = stream(io.StringIO())
            self.output.append(capture.__enter__())
            self.addCleanup(capture.__exit__, None, None, None)

    def test_selected_candidate_error(self):
        response = subprocess.CompletedProcess([], 1, b"", b"private")
        with patch("subprocess.run", return_value=response):
            with self.assertRaisesRegex(RuntimeError, "^candidate exited 1$"):
                live.run(Path("private\nname"), "--version")

    def test_runner(self):
        expected = [
            ("intake-closed", 722),
            ("active-triage-closed", 998),
            ("release-blocker-analysis-closed", 1130),
            ("post-release-cleanup-closed", 1174),
        ]
        self.assertEqual(list(live.STOPS.items()), expected)
        for event, minimum in expected:
            report = f"verify: {minimum} checks, 0 divergences, 0 unverifiable"
            marker = f"acceptance passed: canonical {event} {DIGEST}"
            good = report + "\n" + marker
            live.accepted(good, event, DIGEST)
            for bad in (
                marker,
                report,
                good + "\n" + marker,
                good + "x",
                good.replace(str(minimum), str(minimum - 1)),
                good.replace("0 divergences", "1 divergences"),
                good.replace("0 unverifiable", "1 unverifiable"),
            ):
                with self.assertRaises(RuntimeError):
                    live.accepted(bad, event, DIGEST)

    def test_reads(self):
        item = {"id": 1}
        good = {"meta": {"truncated": False}, "data": [item]}
        self.assertEqual(checked_rows(good), {1: item})
        for bad in (
            dict(good, data=[item, item]),
            dict(good, meta={"truncated": True}),
            dict(good, data=[{"id": True}]),
            dict(good, data=[dict(item, depth=True)]),
        ):
            with self.assertRaises(RuntimeError):
                checked_rows(bad)

    def test_open_signoff(self):
        bug = {"status": "CONFIRMED", "flags": [{"name": "signoff", "status": "+"}]}
        with self.assertRaises(RuntimeError):
            signed(bug)
        bug["resolution"] = ""
        for value in (None, ""):
            signed(dict(bug, resolution=value))
        for invalid in (False, 0, [], {}, "FIXED"):
            with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                signed(dict(bug, resolution=invalid))
        for bad in (dict(bug, status="RESOLVED"), dict(bug, flags=[])):
            with self.assertRaises(RuntimeError):
                signed(bad)

    def test_resolution_order(self):
        history = [
            {
                "field": "flagtypes.name",
                "new_value": "signoff+",
                "when": "2026-12-25T00:00:01Z",
            },
            {
                "field": "resolution",
                "new_value": "FIXED",
                "when": "2026-12-25T00:00:02Z",
            },
        ]
        resolved(history)
        resolved([dict(row, when=history[0]["when"]) for row in reversed(history)])
        with self.assertRaises(RuntimeError):
            resolved(history[:1])
        history[0]["when"] = "2026-12-25T00:00:03Z"
        with self.assertRaises(RuntimeError):
            resolved(history)

        history[0]["when"] = "2026-12-25T00:00:01-05:00"
        with self.assertRaises(RuntimeError):
            resolved(history)
        with self.assertRaises(ValueError):
            resolved([dict(row, when="?") for row in history])

    def test_privacy(self):
        for label in ("payments", "links"):
            response = subprocess.CompletedProcess([], 1, b"private", label.encode() + b"\nsecret")
            with patch("subprocess.run", return_value=response):
                with self.assertRaisesRegex(RuntimeError, "^" + label + "$"):
                    live.run("uv", probe=True)
        for stream in self.output:
            self.assertNotIn("private", stream.getvalue())
            self.assertNotIn("secret", stream.getvalue())

    def test_payment_failures(self):
        boundary = "release-blocker-analysis-closed candidate reads"
        for label in ("payments actor", "payments rows", "payments pagination"):
            stderr = f"journal\npayments\n{label}\nprivate response\n".encode()
            response = subprocess.CompletedProcess([], 1, b"private key", stderr)
            with self.subTest(label=label), patch("subprocess.run", return_value=response):
                with self.assertRaises(RuntimeError), live.stage(boundary):
                    live.run("uv", "/private/path", "--private-argument", probe=True)
                self.assertIn(f"FAILED {boundary}: {label}", self.output[1].getvalue().splitlines())
        for stream in self.output:
            self.assertNotIn("private", stream.getvalue())

    def test_failure_labels(self):
        for reason in ("wrong report", "wrong status", "wrong walk", "missing sign-off"):
            stderr = f"private\nintake\n{reason}\n".encode()
            response = subprocess.CompletedProcess([], 1, b"private", stderr)
            with patch("subprocess.run", return_value=response):
                with (
                    self.subTest(reason=reason),
                    self.assertRaisesRegex(RuntimeError, f"^{reason}$"),
                ):
                    live.run("uv", probe=True)

    def test_verification_failure(self):
        for counts, reason in (
            ("checks=721 minimum=722 deficit=1 divergences=0 unverifiable=0", "coverage"),
            ("checks=722 minimum=722 deficit=0 divergences=1 unverifiable=0", "divergence"),
            ("checks=722 minimum=722 deficit=0 divergences=0 unverifiable=1", "unverifiable"),
            ("private", "verification"),
        ):
            stderr = f"acceptance failed: private\nverify failed: {counts}\n".encode()
            response = subprocess.CompletedProcess([], 1, b"private", stderr)
            with patch("subprocess.run", return_value=response):
                with (
                    self.subTest(reason=reason),
                    self.assertRaisesRegex(RuntimeError, f"^{reason}$"),
                ):
                    live.run("uv", "--acceptance")

    def test_stop(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / "bzr"
            binary.touch()
            answers = [
                DIGEST,
                "",
                "",
                "verify: 722 checks, 0 divergences, 0 unverifiable\nwrong",
                AssertionError("advanced after failed acceptance"),
            ]
            with patch("live_test.run", side_effect=answers) as commands:
                with self.assertRaisesRegex(RuntimeError, "marker"):
                    live.walkthrough(
                        Path(folder),
                        {"BZ_PORT": "1234"},
                        (binary, "", live.digest(binary)),
                    )
                calls = [c.args for c in commands.call_args_list]
                self.assertEqual(len(calls), 4)
                self.assertIn("replay", calls[2])
                self.assertIn("--acceptance", calls[3])

    def test_redirected_git_directory(self):
        run = live.run
        short = run("git", "rev-parse", "--short=8", "HEAD", env={"PATH": os.environ["PATH"]})
        package = (live.ROOT / "Cargo.toml").read_text()
        version = re.findall(r'^version = "([^"]+)"', package, re.M)[0]

        def command(*args, **kwargs):
            if args == (binary, "--version"):
                return f"bzr {version} ({revision})"
            return run(*args, **kwargs)

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            binary = root / "bzr"
            binary.touch()
            with patch.dict(os.environ, GIT_DIR=str(root / "other"), BZR_LIVE_BZR=str(binary)):
                with patch("live_test.run", side_effect=command):
                    revision = short
                    self.assertEqual(live.build(root, True)[0], binary)
                    revision = "0" * 8 if short != "0" * 8 else "1" * 8
                    with self.assertRaisesRegex(RuntimeError, "^wrong candidate version$"):
                        live.build(root, True)

    def test_package(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "bzr"
            path.write_bytes(b"sample")
            with patch.dict(os.environ, BZR_LIVE_BZR=str(path)):
                package = (live.ROOT / "Cargo.toml").read_text()
                version = re.findall(r'^version = "([^"]+)"', package, re.M)[0]
                reply = f"bzr {version} (aaaaaaaa)"
                with patch("live_test.run", side_effect=["a" * 40, reply, "a" * 8]):
                    self.assertEqual(live.build(Path(directory), True)[0], path)
                for release in ("1.0.0", "1.0.0-rc.1+dist"):
                    reply = f"bzr {release} (aaaaaaaa)"
                    with patch.object(Path, "read_text", return_value=f'version = "{release}"'):
                        with patch("live_test.run", side_effect=["a" * 40, reply, "a" * 8]):
                            self.assertEqual(live.build(Path(directory), True)[0], path)
                with patch.object(Path, "read_text", return_value=""):
                    with patch("live_test.run", side_effect=["a" * 40, reply, "a" * 8]):
                        with self.assertRaisesRegex(RuntimeError, "^missing package version$"):
                            live.build(Path(directory), True)
                for malformed in ("private_sample_value", "9.9.9-foo", "x" * 100000):
                    reply = f"bzr {malformed} (aaaaaaaa)"
                    with patch("live_test.run", side_effect=["a" * 40, reply, "a" * 8]):
                        with self.assertRaisesRegex(RuntimeError, "^wrong candidate version$"):
                            live.build(Path(directory), True)
                with self.assertRaises(RuntimeError):
                    live.build(Path(directory))

    def test_job(self):
        path = live.ROOT / ".github/workflows/live-canonical.yml"
        self.assertTrue(path.is_file())
        job = path.read_text()
        for line in (
            "  workflow_dispatch:",
            "    - cron: '17 5 * * 0'",
            "    timeout-minutes: 180",
            '          make live-canonical 2>&1 | tee -a "$GITHUB_STEP_SUMMARY"',
        ):
            self.assertIn(line, job.splitlines())
        self.assertNotIn("pull_request", job)
        self.assertNotIn("continue-on-error", job)


if __name__ == "__main__":
    unittest.main()

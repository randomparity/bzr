"""Exercise live smoke CI on disposable detached Git histories."""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tests/live/ci.py"


class LiveCI(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.env = {
            "PATH": os.environ["PATH"],
            "HOME": str(self.root),
            "TMPDIR": str(self.root),
            "GITHUB_EVENT_NAME": "pull_request",
            "GITHUB_RUN_ATTEMPT": "2",
            "GITHUB_OUTPUT": str(self.root / "output"),
            "GITHUB_STEP_SUMMARY": str(self.root / "summary"),
        }
        self.git("init", "-q")
        self.git("config", "user.email", "ci@example.invalid")
        self.git("config", "user.name", "CI")
        self.env["BASE_SHA"] = self.commit("src/lib.rs")
        self.env["GITHUB_SHA"] = self.env["BASE_SHA"]
        self.script = SCRIPT
        self.git("checkout", "--detach", "-q")

    def git(self, *args):
        return subprocess.check_output(
            ["git", *args], cwd=self.root, env=self.env, text=True
        ).strip()

    def commit(self, name):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(name)
        self.git("add", "--", name)
        self.git("commit", "-qm", "change")
        return self.git("rev-parse", "HEAD")

    def invoke(self, mode, code=0):
        (self.root / "summary").write_text("")
        result = subprocess.run(
            [sys.executable, "-B", self.script, mode],
            cwd=self.root,
            env=self.env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, code, result.stderr)
        report = (self.root / "summary").read_text()
        self.assertNotIn("private", report + result.stdout + result.stderr)
        self.assertIn("attempt 2", report)
        return report

    def select(self, expected):
        (self.root / "output").write_text("")
        report = self.invoke("select")
        self.assertEqual((self.root / "output").read_text(), f"run={expected}\n")
        self.assertEqual("SKIPPED" in report, expected == "false")

    def test_paths(self):
        for name in (
            "src/main.rs",
            "Cargo.lock",
            "Cargo.toml",
            "build.rs",
            "Makefile",
            "content/skills/s/SKILL.md",
            "tests/live/live_test.py",
            "tests/functional/x",
            ".github/workflows/live-smoke.yml",
            "private\nREADME.md",
        ):
            with self.subTest(name=name):
                self.env["BASE_SHA"] = self.git("rev-parse", "HEAD")
                self.env["HEAD_SHA"] = self.commit(name)
                self.select("true")

    def test_fork_and_events(self):
        ancestor = self.env["BASE_SHA"]
        self.commit("build.rs")
        self.assertTrue(SCRIPT.is_file())
        shutil.copy(SCRIPT, self.root / "ci.py")
        self.git("add", "ci.py")
        self.git("commit", "-qm", "workflow adapter")
        base = self.git("rev-parse", "HEAD")
        self.git("checkout", "--detach", "-q", ancestor)
        head = self.commit("docs/nested/file.md")
        self.git("checkout", "--detach", "-q", base)
        self.git("merge", "-qm", "proposed merge", head)
        self.env["GITHUB_SHA"] = self.git("rev-parse", "HEAD")
        self.env.pop("BASE_SHA")
        self.script = self.root / "staged.py"
        self.script.write_text(self.git("show", "HEAD:ci.py"))
        self.select("false")
        self.assertEqual(self.git("rev-parse", "HEAD"), head)
        self.assertFalse((self.root / "ci.py").exists())
        self.env["GITHUB_SHA"] = head
        for event in ("schedule", "workflow_dispatch"):
            self.env["GITHUB_EVENT_NAME"] = event
            self.select("true")

    def test_move_and_unknown(self):
        self.git("mv", "src/lib.rs", "README.md")
        self.env["HEAD_SHA"] = self.commit("docs/note.md")
        self.select("true")
        self.env["BASE_SHA"] = self.env["HEAD_SHA"]
        self.select("true")
        self.env["BASE_SHA"] = "invalid"
        self.select("true")
        self.env["BASE_SHA"] = "f" * 40
        self.select("true")
        self.env["GITHUB_EVENT_NAME"] = "workflow_dispatch"
        self.env["GITHUB_SHA"] = "0" * 40
        for mode in ("select", "smoke"):
            self.assertIn("FAILED checkout", self.invoke(mode, 1))

    def test_real_negative(self):
        self.env["HEAD_SHA"] = self.env["BASE_SHA"]
        self.env["BZR_LIVE_BZR"] = "private"
        shutil.copy(ROOT / "Makefile", self.root)
        dest = self.root / "tests/live"
        dest.mkdir(parents=True)
        shutil.copy(ROOT / "tests/live/live_test.py", dest)
        self.assertIn("FAILED build", self.invoke("smoke", 1))

    def test_results(self):
        sha = self.env["HEAD_SHA"] = self.env["BASE_SHA"]
        pair = f"bzr={sha} bzr-live={'1' * 40}"
        make = self.root / "make"
        self.env["PATH"] = str(self.root) + os.pathsep + self.env["PATH"]
        wrong_pair = pair.replace(sha, "0" * 40)
        for reported, output, code, message in (
            (pair, "FAILED cancellation during cleanup", 0, "FAILED cancellation"),
            (pair, "FAILED smoke: private", 0, "FAILED smoke"),
            (pair, "private", 0, "FAILED evidence"),
            (pair, "live-test passed", 1, "FAILED evidence"),
            (wrong_pair, "live-test passed", 0, "FAILED evidence"),
            (pair, "live-test passed", 0, "PASSED"),
        ):
            make.write_text(
                f"#!/usr/bin/env python3\nprint({reported!r})\nprint({output!r})\n"
                f"raise SystemExit({code})\n"
            )
            make.chmod(0o700)
            report = self.invoke("smoke", int(message != "PASSED"))
            self.assertIn(message, report)
            self.assertIn(pair if reported == pair else sha, report)
            self.assertIn("seconds", report)

    def test_registration(self):
        recipe = (
            (ROOT / "Makefile").read_text().split("check-shell: ##")[1].split("\n\n")[0]
        )
        self.assertIn("python3 -B tests/live/test_ci.py", recipe)

    def test_gate(self):
        text = (ROOT / ".github/workflows/live-smoke.yml").read_text()
        _, job, gate = text.partition("\n  gate:\n")
        self.assertTrue(job, "Missing gate job")
        _, block, script = gate.partition("        run: |\n")
        self.assertTrue(block, "Missing gate script")
        for event in ("pull_request", "schedule", "workflow_dispatch"):
            for result, selected, outcome in (
                ("success", "true", "success"),
                ("success", "false", "skipped"),
                ("success", "true", "skipped"),
                ("success", "false", "success"),
                ("success", "", "success"),
                ("success", "true", ""),
                ("success", "true", "failure"),
                ("failure", "true", "success"),
                ("cancelled", "true", "success"),
                ("skipped", "false", "skipped"),
                ("", "true", "success"),
            ):
                allowed = result == "success" and (
                    (selected, outcome) == ("true", "success")
                    or (event, selected, outcome)
                    == ("pull_request", "false", "skipped")
                )
                env = dict(
                    self.env,
                    GITHUB_EVENT_NAME=event,
                    RESULT=result,
                    SELECTED=selected,
                    OUTCOME=outcome,
                )
                with self.subTest(env=(event, result, selected, outcome)):
                    run = subprocess.run(
                        ["bash", "-c", script], env=env, capture_output=True
                    )
                    self.assertEqual(run.returncode, 0 if allowed else 1, run.stderr)

    def test_workflow(self):
        workflow = ROOT / ".github/workflows/live-smoke.yml"
        self.assertTrue(workflow.is_file())
        text = workflow.read_text()
        for token in (
            "pull_request:",
            "branches: [main]",
            "schedule:",
            "workflow_dispatch:",
            "contents: read",
            "persist-credentials: false",
            "fetch-depth: 0",
            "github.event.pull_request.head.sha",
            "github.event.pull_request.base.sha",
            'git show "$GITHUB_SHA:tests/live/ci.py" > "$RUNNER_TEMP/ci.py"',
            "selected: ${{ steps.select.outputs.run }}",
            "outcome: ${{ steps.live.outcome }}",
            "  gate:\n    name: Live smoke gate\n    needs: smoke\n    if: always()\n",
            "RESULT: ${{ needs.smoke.result }}",
            "SELECTED: ${{ needs.smoke.outputs.selected }}",
            "OUTCOME: ${{ needs.smoke.outputs.outcome }}",
            "if: failure()",
            "::warning::",
            '"$RUNNER_TEMP/ci.py" select',
            "      - name: Run live smoke\n"
            "        id: live\n"
            "        if: steps.select.outputs.run != 'false'\n"
            '        run: python3 -B "$RUNNER_TEMP/ci.py" smoke',
        ):
            self.assertIn(token, text)
        for token in (
            "secrets.",
            "pull_request_target",
            "upload-artifact",
            "paths:",
            "paths-ignore:",
            "continue-on-error:",
            "live-canonical",
        ):
            self.assertNotIn(token, text)


if __name__ == "__main__":
    unittest.main()

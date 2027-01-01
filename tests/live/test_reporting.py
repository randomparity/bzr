"""Exercise real weekly helpers against controlled release reads and database evidence."""

import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import ExitStack, redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import reporting
from live_test import ROOT, STOPS

START, END = list(STOPS)[-2:]
IDS = {str(i): i for i in range(1, 38)}
MOVED = {str(i) for i in range(1, 11)}
OLD, NEW = "pay-m-4-0", "pay-m-4-1"
ROSA = "rosa-marin@harborline.test"
BINARY = Path("/candidate/bzr")
REAL_RUN = subprocess.run


def record(i, cleanup):
    row = dict(id=i, summary=f"bug {i}", status="CONFIRMED", resolution="")
    row["target_milestone"] = NEW if cleanup and i <= 10 else OLD
    if i == 34:
        row.update(status="VERIFIED" if cleanup else "RESOLVED", resolution="FIXED")
    if i >= 35 and cleanup:
        row.update(status="RESOLVED", resolution="FIXED")
    return row


def fixture():
    groups = {START: (set(IDS), set()), END: (set(IDS) - MOVED, MOVED)}

    def fold(event):
        return SimpleNamespace(
            bugs={
                a: SimpleNamespace(scalars=dict(record(n, event == END), assigned_to=ROSA))
                for a, n in IDS.items()
            }
        )

    return {
        "payments": SimpleNamespace(ANALYSIS=START, CLEANUP=END, ROSA=ROSA),
        "bzr_live.demo": SimpleNamespace(compose_project_name=lambda _: "isolated"),
        "bzr_live.verify": SimpleNamespace(canonical=SimpleNamespace(PAYMENTS=groups)),
        "bzr_live.verify.runner": SimpleNamespace(split_at=lambda s, event: (event, None)),
        "bzr_live.verify.expected": SimpleNamespace(fold=fold),
    }


class ReportingTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.addCleanup(os.chdir, Path.cwd())
        project = self.root / "fixture"
        project.mkdir()
        os.chdir(project)
        self.stream = io.StringIO()
        self.home = self.root
        self.calls = []
        self.env = dict(BZ_PORT="8123", ROSA_KEY="private", PATH=os.environ["PATH"])
        stack = ExitStack()
        self.addCleanup(stack.close)
        for context in (
            patch.dict(sys.modules, fixture()),
            patch("subprocess.run", side_effect=self.child),
            redirect_stderr(self.stream),
            redirect_stdout(self.stream),
        ):
            stack.enter_context(context)

    def exercise(self, event, prior=None, fault=""):
        self.event, self.fault, self.shows, self.runs, self.db = event, fault, 0, 0, 0
        try:
            return reporting.exercise(BINARY, self.env, IDS, None, event, prior=prior)
        finally:
            self.assertEqual(self.db, 2)
            self.assertFalse(self.home.exists())
            self.assertNotIn("private", self.stream.getvalue())

    def child(self, args, **kwargs):
        env = kwargs["env"]
        if args[0] == "docker":
            self.db += 1
            tables = "bugs bugs_activity dependencies flags longdescs attachments attach_data"
            number = 8 if self.fault == "database" and self.db == 2 else 7
            rows = "".join(f"bugs.{name}\t{number}\n" for name in tables.split())
            return subprocess.CompletedProcess(args, 0, rows.encode(), b"")
        self.home = Path(env["HOME"])
        self.assertTrue(kwargs["capture_output"])
        if args[0] != BINARY:
            self.assertNotIn("ROSA_KEY", env)
            return self.helper(args, kwargs)
        self.assertEqual(args[:3], [BINARY, "--no-input", "--yes"])
        self.assertEqual(Path(env["BZR_CONFIG"]), self.home / "config.toml")
        data = self.reply(args)
        limit = 100 if self.runs == 2 else 3
        meta = dict(truncated=False, offset=0, limit=limit)
        if self.runs == 2:
            if self.fault == "profile":
                (self.home / "config.toml").write_text("changed")
            if self.fault == "offset":
                meta["offset"] = 1
            if self.fault == "limit":
                meta["limit"] = 3
            if self.fault == "truncated":
                meta["truncated"] = True
        return subprocess.CompletedProcess(
            args, 0, json.dumps(dict(data=data, meta=meta)).encode(), b""
        )

    def install(self):
        dest = self.home / ".agents/skills"
        for name in ("bzr-project-manager-reporting", "bzr-weekly-status"):
            shutil.copytree(ROOT / "content/skills" / name, dest / name)
        if self.fault == "recipe":
            (dest / "bzr-project-manager-reporting/SKILL.md").write_text("")
        if self.fault == "weekly-recipe":
            path = dest / "bzr-weekly-status/SKILL.md"
            original = path.read_text()
            tail = "--limit 100 --paginate --json"
            path.write_text(original.replace(tail, "--limit 3 --json", 1))
            self.assertIn(tail, path.read_text())

    def reply(self, args):
        if "install" in args:
            self.install()
        elif "set-server" in args:
            (self.home / "config.toml").write_text("private")
        elif "save" in args:
            self.assertEqual(
                args[-7:],
                ["payments", "--target-milestone", OLD, "--target-milestone", NEW, "--limit", "3"],
            )
        elif "whoami" in args:
            return dict(name="other" if self.fault == "actor" else ROSA, auth_mode="api_key")
        elif "show" in args:
            self.shows += 1
            name = "other" if self.fault == f"scope{self.shows}" else "pm-status"
            return dict(
                name=name, kind="list", product=["payments"], target_milestone=[OLD, NEW], limit=3
            )
        else:
            self.assertIn("run", args)
            self.runs += 1
            self.assertEqual(self.shows, self.runs)
            return self.rows(args)
        return {}

    def rows(self, args):
        self.assertIn("--paginate", args)
        self.assertIn("pm-status", args)
        rows = [record(n, self.event == END) for n in reversed(IDS.values())]
        if self.runs == 1:
            for row in rows:
                del row["resolution"]
                row.update(assigned_to=ROSA, last_change_time="2026-03-04T00:00:00Z", whiteboard="")
        else:
            self.assertEqual(args[args.index("--limit") + 1], "100")
            self.assertEqual(args[args.index("--exclude-fields") + 1], "")
        if self.fault == f"drop{self.runs}":
            rows.pop()
        if self.fault == f"duplicate{self.runs}":
            rows[-1] = rows[0]
        if self.fault == f"move{self.runs}":
            rows[-1]["target_milestone"] = OLD if self.event == END else NEW
        if self.fault == "owner" and self.runs == 1:
            rows[-1]["assigned_to"] = "other"
        return rows

    def helper(self, args, kwargs):
        path = Path(args[1] if args[0] == "sh" else args[args.index("-f") + 1])
        self.assertTrue(path.is_relative_to(self.home / ".agents/skills/bzr-weekly-status/scripts"))
        self.calls.append(path.name)
        result = REAL_RUN(args, **kwargs)
        if path.name == "scope-fingerprint.sh" and self.fault == "hash":
            result.stdout = b"f" * 64 + b"\n"
        if path.name == "build-snapshot.jq" and self.fault == "builder":
            data = json.loads(result.stdout)
            del data["bugs"]["1"]
            result.stdout = json.dumps(data).encode()
        if path.name == "select-baseline.sh" and self.fault == "selection":
            result.stdout = b"/other\n"
        if path.name == "compare-snapshots.jq":
            self.alter_comparison(result)
        if path.name == "publish-run.sh" and self.fault == "publication":
            (Path(args[2]) / "latest/snapshot.json").write_text("{}")
        return result

    def alter_comparison(self, result):
        if result.returncode:
            if self.fault == "accept":
                result.returncode = 0
            if self.fault == "diagnostic":
                result.stderr = b"private"
            return
        self.alter_report(result)

    def alter_report(self, result):
        data = json.loads(result.stdout)
        if self.fault == "transition":
            data["transitions"].pop()
        elif self.fault == "closure":
            data["newly_resolved"].pop()
        elif self.fault == "opening":
            data["newly_opened"].append("34")
        elif self.fault == "transition-map":
            data["transitions"] = {}
        elif self.fault == "closure-map":
            data["newly_resolved"] = dict.fromkeys(data["newly_resolved"], False)
        else:
            return
        result.stdout = json.dumps(data).encode()

    def test_baseline_requires_transitions_array(self):
        with self.assertRaises(RuntimeError):
            self.exercise(START, fault="transition-map")

    def test_comparison(self):
        prior = self.exercise(START)
        self.assertRegex(prior, "^[a-f0-9]{64}$")
        self.assertEqual(self.exercise(END, prior), "reports")
        comparison = self.root / "weekly/latest/comparison.json"
        result = json.loads(comparison.read_text())
        self.assertEqual(result["newly_resolved"], ["35", "36", "37"])
        self.assertEqual(result["newly_opened"], [])
        self.assertEqual(self.calls.count("compare-snapshots.jq"), 3)
        self.assertEqual(self.calls.count("publish-run.sh"), 2)
        self.assertEqual(self.calls.count("select-baseline.sh"), 2)
        self.assertEqual(self.calls.count("scope-fingerprint.sh"), 2)
        self.assertIn("validate-json.sh", self.calls)
        self.assertEqual((self.shows, self.runs), (2, 2))

    def test_refuse(self):
        prior = self.exercise(START)
        for fault in (
            "actor",
            "owner",
            "recipe",
            "weekly-recipe",
            "scope1",
            "scope2",
            "drop1",
            "drop2",
            "duplicate1",
            "duplicate2",
            "move1",
            "move2",
            "offset",
            "limit",
            "truncated",
            "hash",
            "builder",
            "selection",
            "transition",
            "opening",
            "closure",
            "closure-map",
            "accept",
            "diagnostic",
            "prior",
            "profile",
            "database",
            "publication",
        ):
            with self.subTest(fault=fault):
                project = self.root / fault / "fixture"
                project.mkdir(parents=True)
                os.chdir(project)
                shutil.copytree(self.root / "weekly", project.parent / "weekly", symlinks=True)
                token = "0" * 64 if fault == "prior" else prior
                with self.assertRaises(RuntimeError):
                    self.exercise(END, token, fault)


if __name__ == "__main__":
    unittest.main()

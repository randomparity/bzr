"""Offline responses at the two saved-query boundaries."""

import io
import json
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

import live_test as live
import query_diff

OLD, NEW = "pay-m-4-0", "pay-m-4-1"
ROSA = "rosa-marin@harborline.test"
START, END = "2026-12-01T01:00:00Z", "2026-12-01T01:00:01Z"
INVALID_TIMES = {"earlier": "2025-12-01T01:00:00Z", "fractional": "2026-12-01T01:00:00.100Z"}
BAD_CAPTURE = {"boolean": False, "negative": -1, "overflow": 2**64}
SERVER = "http://127.0.0.1:8123"
ANALYSIS, CLEANUP = list(live.STOPS)[-2:]
IDS = {str(i): i for i in range(1, 38)}
MOVED = list(range(1, 11))
KEPT = set(IDS) - set(map(str, MOVED))
GROUPS = {ANALYSIS: (set(IDS), set()), CLEANUP: (KEPT, set(IDS) - KEPT)}


def changed(number):
    return dict(id=number, before=START, after=END)


class QueryTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.fixture = Path(tmp.name) / "fixture"
        self.record = self.fixture / "state/journal/canonical/record"
        self.record.parent.mkdir(parents=True)
        self.binary = self.fixture / "bzr"
        self.binary.touch()
        self.candidate = self.binary, "", live.digest(self.binary)
        self.env = dict(BZ_PORT="8123", ROSA_KEY="checked-key", HOME=tmp.name, TMPDIR=tmp.name)
        self.stream = io.StringIO()
        for capture in (redirect_stderr, redirect_stdout):
            context = capture(self.stream)
            context.__enter__()
            self.addCleanup(context.__exit__, None, None, None)

    def test_markers(self):
        sha = "b" * 64
        before = " ".join(IDS)
        saved = f"checked receipts snapshots {sha} {before}"
        compared = "checked comparisons"
        for a, b in (
            (saved, compared),
            (f"checked receipts {before}", compared),
            (saved, "checked"),
        ):
            answers = [sha, ""]
            replies = ["checked", "checked duplicates collision undo", a, b]
            for event, response in zip(live.STOPS, replies):
                answers.extend(
                    [
                        "",
                        f"verify: 1200 checks, 0 divergences, 0 unverifiable\n"
                        f"acceptance passed: canonical {event} {sha}",
                        response,
                    ]
                )
            with self.subTest(a=a, b=b), patch("live_test.run", side_effect=answers) as run:
                if (a, b) == (saved, compared):
                    try:
                        live.walkthrough(self.fixture, self.env, self.candidate)
                    except RuntimeError:
                        self.fail("complete markers refused")
                    self.assertEqual(run.call_args.args[-1], f"{sha} {before}")
                else:
                    with self.assertRaises(RuntimeError):
                        live.walkthrough(self.fixture, self.env, self.candidate)
                    self.assertEqual(run.call_count, 11 if a != saved else 14)

    def test_diagnostics(self):
        for stage in ("query snapshots", "query control and rollback", "query comparisons"):
            response = subprocess.CompletedProcess([], 1, b"private", stage.encode() + b"\nsecret")
            with (
                patch("subprocess.run", return_value=response),
                self.assertRaisesRegex(RuntimeError, f"^{stage}$"),
            ):
                live.run("uv", probe=True)
        self.assertNotIn("secret", self.stream.getvalue())

    def test_cycle(self):
        self.exercise("")
        self.assertEqual(self.invalid, ["partial", "short"])
        self.assertEqual(self.compared, [OLD, OLD, NEW])
        self.assertEqual(self.saved, [OLD, NEW])
        self.assertEqual(self.stream.getvalue().count("checked-key"), 0)

    def test_faults(self):
        for fault in (
            "identity",
            "definition",
            "duplicate",
            "limit",
            "snapshot stamp",
            "second count",
            *BAD_CAPTURE,
            "clobber",
            "control",
            "wrong comment bug",
            "frozen",
            "history",
            "comment",
            "restore",
            "journal",
            "restored bug",
            "restored rows",
            "both",
            "config",
            "file",
            "truncation",
            "missing",
            "extra",
            "earlier",
            "fractional",
            "invented",
            "missing change",
            "duplicate arrival",
            "wrong departure",
            "no arrival",
            "wrong time",
            "extra change",
        ):
            with self.subTest(fault=fault):
                self.exercise(fault)
        for arm in ("partial", "short"):
            for failure in ("exit", "stdout", "error", "data", "type", "trailing"):
                with self.subTest(arm=arm, failure=failure):
                    self.exercise(arm + failure)

    def exercise(self, fault):
        # Each exercise owns a fresh directory even when setup fails.
        self.fixture = self.binary.parent.parent / ("case-" + fault) / "fixture"
        self.record = self.fixture / "state/journal/canonical/record"
        self.record.parent.mkdir(parents=True)
        self.record.write_text("original")
        self.fault = fault
        self.phase = "initial"
        self.comment = ""
        self.invalid, self.compared, self.saved = [], [], []
        self.files = {}
        self.moved = set()
        self.env["ROSA_KEY"] = "checked-key"
        events = [
            SimpleNamespace(payload={"bug": SimpleNamespace(name=n)})
            for n in ("11", "11", "12", "2")
        ]
        events.append(SimpleNamespace(payload={}))
        modules = {
            "payments": SimpleNamespace(ROSA=ROSA, ANALYSIS=ANALYSIS, CLEANUP=CLEANUP),
            "bzr_live.scenario": SimpleNamespace(Reference=SimpleNamespace),
            "bzr_live.verify": SimpleNamespace(canonical=SimpleNamespace(PAYMENTS=GROUPS)),
            "bzr_live.verify.runner": SimpleNamespace(split_at=lambda *_: (None, events)),
        }
        restore = Mock(side_effect=self.restore)
        args = self.candidate, self.fixture, self.env, IDS

        def cycle():
            token = query_diff.exercise(*args, restore)
            self.assertRegex(token, r"^[0-9a-f]{64}$")
            self.phase = "cleanup"
            self.env["ROSA_KEY"] = "cleanup-key"
            self.moved = set(MOVED)
            if fault == "config":
                self.config.write_bytes(b"changed")
            if fault == "file":
                self.files[NEW].write_bytes(b"changed")
            result = query_diff.compare(*args, (object(), token))
            self.assertEqual(result, "comparisons")

        with patch.dict(sys.modules, modules), patch("subprocess.run", side_effect=self.command):
            if fault:
                with self.assertRaises(RuntimeError) as error:
                    cycle()
                if fault in BAD_CAPTURE:
                    restore.assert_not_called()
                    self.assertEqual(self.phase, "initial")
                if fault == "both":
                    self.assertIn("and rollback", str(error.exception))
                if self.moved or self.phase != "initial":
                    restore.assert_called_once()
            else:
                cycle()
                restore.assert_called_once()

    def restore(self):
        self.phase = "restored"
        if self.fault in ("restore", "both"):
            raise OSError("private")
        if self.fault == "journal":
            self.record.write_text("changed")
        self.comment = ""
        self.moved.clear()

    def rows(self, name):
        rows = []
        for i in range(1, 38):
            if (i in self.moved) != (name == NEW):
                continue
            updated = self.phase == "cleanup" and i in (11, 12)
            stamp = END if updated or (i == 3 and self.comment) else START
            if self.phase == "cleanup" and i == 13 and self.fault == "extra":
                stamp = END
            if self.phase == "cleanup" and i == 12:
                if self.fault == "missing":
                    stamp = START
                stamp = INVALID_TIMES.get(self.fault, stamp)
            rows.append(dict(id=i, last_change_time=stamp))
        return rows

    def snapshot(self, name, path):
        rows = self.rows(name)
        query = dict(kind="list", product=["payments"], limit=3, target_milestone=[name])
        if self.phase == "initial":
            self.files[name] = path
            if name == NEW and self.fault == "clobber":
                self.files[OLD].write_bytes(self.files[OLD].read_bytes() + b" ")
            if name == NEW and self.fault == "definition":
                query["limit"] = 4
            if name == OLD and self.fault == "limit":
                rows = rows[:3]
            if name == OLD and self.fault == "snapshot stamp":
                rows[0]["last_change_time"] = END
        data = dict(
            name=name,
            query=query,
            count=len(rows),
            bugs=rows,
            complete=True,
            version=1,
            captured_at=BAD_CAPTURE.get(self.fault, 123) if name == NEW else 123,
            server=SERVER,
        )
        path.write_text(json.dumps(data))
        return dict(count=1 if self.fault == "second count" and name == NEW else len(rows))

    def refusal(self, path):
        copy = json.loads(path.read_bytes())
        source = json.loads(self.files[OLD].read_bytes())
        kind = "partial" if not copy["complete"] else "short"
        self.invalid.append(kind)
        if kind == "partial":
            source["complete"] = False
        else:
            source["bugs"].pop()
        self.assertEqual(copy, source)
        fault = self.fault.removeprefix(kind)
        error = dict(type="other" if fault == "type" else "input", exit_code=7)
        body: dict = {"error": error}
        if fault == "data":
            body["data"] = {"left": [1]}
        message = b"private\n" + json.dumps(body).encode()
        if fault == "trailing":
            message += b"\nprivate"
        return subprocess.CompletedProcess(
            [],
            5 if fault == "exit" else 7,
            b"{}" if fault == "stdout" else b"",
            b"?" if fault == "error" else message,
        )

    def result(self, name):
        self.compared.append(name)
        if self.phase != "cleanup":
            row = changed(3)
            if self.fault == "frozen":
                row["after"] = START
            self.assertEqual(self.moved, {2})
            return dict(
                entered=[1],
                left=[2],
                changed=[] if self.fault in ("control", "both") else [row],
            )
        if name == NEW:
            entered = {"duplicate arrival": [*MOVED, 1], "no arrival": []}.get(self.fault, MOVED)
            return dict(entered=entered, left=[], changed=[])
        changes = [changed(11), changed(12)]
        changes[-1]["after"] = INVALID_TIMES.get(self.fault, END)
        if self.fault in ("invented", "wrong time"):
            changes[-1]["after" if self.fault == "invented" else "before"] = "2026-12-01T01:00:09Z"
        if self.fault in ("missing", "missing change"):
            changes.pop()
        if self.fault in ("extra", "extra change"):
            changes.append(changed(13))
        return dict(
            entered=[], left=[1] if self.fault == "wrong departure" else MOVED, changed=changes
        )

    def command(self, args, *, env, **kwargs):
        self.assertEqual(
            env["ROSA_KEY"], "cleanup-key" if self.phase == "cleanup" else "checked-key"
        )
        self.assertNotIn(env["ROSA_KEY"], args)
        if self.phase == "cleanup":
            self.assertNotIn(self.fault, ("config", "file"), "read before digest check")
        self.assertEqual(args[0], self.binary)
        self.config = Path(args[args.index("--config") + 1])
        self.assertNotIn(self.fixture, self.config.parents)
        data = {}
        if "set-server" in args:
            self.assertIn("ROSA_KEY", args)
            self.config.touch()
        elif "whoami" in args:
            data = dict(name="wrong" if self.fault == "identity" else ROSA, auth_mode="api_key")
        elif "save" in args:
            self.assertEqual(args[args.index("--limit") + 1], "3")
            self.saved.append(args[args.index("save") + 1])
        elif "snapshot" in args:
            data = self.snapshot(args[-2], Path(args[-1]))
        elif "compare" in args:
            path = Path(args[-1])
            if self.phase == "initial":
                return self.refusal(path)
            data = self.result(args[-2])
        else:
            data = self.bug_command(args)
        truncated = self.fault == "truncation" and self.phase == "cleanup" and "list" in args
        raw = json.dumps(dict(data=data, meta=dict(truncated=truncated))).encode()
        return subprocess.CompletedProcess(args, 0, raw, b"")

    def bug_command(self, args):
        if "update" in args:
            self.phase = "control"
            n = int(args[args.index("update") + 1])
            if args[-1] == NEW:
                self.moved.add(n)
            else:
                self.moved.remove(n)
            return {}
        if "add" in args:
            self.assertEqual(args[args.index("add") + 1], "3")
            self.comment = args[-1]
            return {}
        if "bug" in args and "list" in args:
            return self.list_rows(args[args.index("--target-milestone") + 1])
        return self.observation(args[-2], int(args[-1]))

    def list_rows(self, name):
        data = self.rows(name)
        if self.phase == "initial" and self.fault == "duplicate" and data:
            data.append(data[0])
        if self.phase == "restored" and self.fault == "restored rows" and data:
            data.pop()
        if self.fault == "frozen" and self.comment:
            for row in data:
                if row["id"] == 3:
                    row["last_change_time"] = START
        return data

    def observation(self, command, n):
        edited = n == 3 and self.comment
        if command == "view":
            changed = (edited and self.fault != "frozen") or (
                self.fault == "restored bug" and self.phase == "restored" and n == 2
            )
            return dict(
                id=2 if edited and self.fault == "wrong comment bug" else n,
                target_milestone=NEW if n in self.moved else OLD,
                last_change_time=END if changed else START,
            )
        if command == "history":
            return [{"field": "summary"}] if edited and self.fault == "history" else []
        if command == "list":
            if not edited or self.fault == "comment":
                return []
            return [dict(id=11, creator=ROSA, text=self.comment, bug_id=n, creation_time=END)]
        self.fail("unexpected observation")


if __name__ == "__main__":
    unittest.main()

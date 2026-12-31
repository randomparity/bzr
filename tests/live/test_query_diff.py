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
CHLOE = "chloe-martin@harborline.test"
ALIASES = {
    1: "gateway-currency-with-no-minor-unit-is-c",
    35: "gateway-gateway-credentials-are-written",
    36: "gateway-partner-acquirer-drops-the-refer",
    37: "ledger-payout-file-sends-partner-balance",
}
IDS = {ALIASES.get(i, str(i)): i for i in range(1, 38)}
MOVED = list(range(1, 11))
KEPT = {alias for alias, number in IDS.items() if number not in MOVED}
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
        before = " ".join(map(str, IDS.values()))
        baseline = "d" * 64
        words = "checked receipts snapshots visibility dependencies reports"
        saved = f"{words} {baseline} {sha} {before}"
        compared = "checked comparisons history readiness reports"
        for a, b in (
            (saved, compared),
            (f"checked receipts {before}", compared),
            (saved, "checked"),
            (saved.replace(" visibility", ""), compared),
            (saved, "checked comparisons"),
            (saved.replace(" dependencies", ""), compared),
            (saved.replace(" dependencies", " dependencies dependencies"), compared),
            (saved, compared.replace(" readiness", "")),
            (saved, compared.replace(" readiness", " readiness readiness")),
            (saved.replace(" reports", ""), compared),
            (saved.replace(" reports", " reports reports"), compared),
            (saved.replace(baseline, sha[:-1]), compared),
            (saved, compared.removesuffix(" reports")),
            (saved, compared + " reports"),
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
                if event == "active-triage-closed":
                    answers.append("checked blocker traversal")
            with self.subTest(a=a, b=b), patch("live_test.run", side_effect=answers) as run:
                if (a, b) == (saved, compared):
                    try:
                        live.walkthrough(self.fixture, self.env, self.candidate)
                    except RuntimeError:
                        self.fail("complete markers refused")
                    self.assertEqual(run.call_args.args[-1], f"{baseline} {sha} {before}")
                else:
                    with self.assertRaises(RuntimeError):
                        live.walkthrough(self.fixture, self.env, self.candidate)
                    self.assertEqual(run.call_count, 12 if a != saved else 15)

    def test_diagnostics(self):
        for stage in (
            "open blockers",
            "resolved blocker",
            "query snapshots",
            "query control and rollback",
            "query comparisons",
            "query visibility",
            "query visibility and rollback",
            "query visibility rollback",
            "query history",
            "installed dependencies",
            "installed readiness",
            "installed reporting",
        ):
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
        self.assertEqual(self.compared, [OLD, OLD, NEW, "explained"])
        self.assertEqual(self.saved, [OLD, NEW])
        self.assertEqual(self.stream.getvalue().count("checked-key"), 0)

    def test_history_evidence(self):
        for fault in (
            "arrival time",
            "view id",
            "view milestone",
            "view time",
            "stale",
            "actor",
            "from",
            "to",
            "field",
            "extra edit",
            "missing history",
            "detail id",
            "detail time",
            "detail actor",
            "detail from",
            "detail to",
            "detail status",
            "missing detail",
            "repeat detail",
            "limit reached",
            "changed membership",
            "summary only",
            "late snapshot",
        ):
            with self.subTest(fault=fault):
                self.exercise(fault)

    def test_reader_evidence(self):
        for fault in (
            "reader key",
            "reader name",
            "reader rows",
            "reader snapshot",
            "reader access",
            "reader history",
            "write failed",
            "unchanged group",
            "changed milestone",
            "wrong denial",
            "still visible",
            "unverified",
            "leaked change",
            "leaked envelope",
            "leaked stderr",
            "leaked history",
            "reader rollback",
            "reader both",
            "reader journal",
            "reader restored view",
            "reader restored rows",
            "reader file",
            "rosa restored history",
        ):
            with self.subTest(fault=fault):
                self.exercise(fault)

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
        self.reader = False
        self.restrictions = 0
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
            "bzr_live.provision": SimpleNamespace(
                KeyStore=lambda _: SimpleNamespace(
                    actor_key=lambda name: (
                        "reader-key" if name == "chloe-martin" and fault != "reader key" else None
                    )
                )
            ),
            "payments": SimpleNamespace(ROSA=ROSA, ANALYSIS=ANALYSIS, CLEANUP=CLEANUP),
            "bzr_live.scenario": SimpleNamespace(Reference=SimpleNamespace),
            "bzr_live.verify": SimpleNamespace(canonical=SimpleNamespace(PAYMENTS=GROUPS)),
            "bzr_live.verify.runner": SimpleNamespace(split_at=lambda *_: (None, events)),
        }
        restore = Mock(side_effect=self.restore)
        args = self.candidate, self.fixture, self.env, IDS

        def cycle():
            proof = query_diff.exercise(*args, restore)
            self.assertEqual(self.restrictions, 1, "reader was never restricted")
            token, marker = proof
            self.assertEqual(marker, "visibility")
            self.assertRegex(token, r"^[0-9a-f]{64}$")
            self.phase = "cleanup"
            self.env["ROSA_KEY"] = "cleanup-key"
            self.moved = set(MOVED)
            if fault == "config":
                self.config.write_bytes(b"changed")
            if fault == "file":
                self.files[NEW].write_bytes(b"changed")
            result = query_diff.compare(*args, (object(), token))
            self.assertEqual(result, "comparisons history")

        with patch.dict(sys.modules, modules), patch("subprocess.run", side_effect=self.command):
            if fault:
                with self.assertRaises(RuntimeError) as error:
                    cycle()
                if fault in BAD_CAPTURE:
                    restore.assert_not_called()
                    self.assertEqual(self.phase, "initial")
                if fault in ("both", "reader both"):
                    self.assertIn("and rollback", str(error.exception))
                if self.moved or self.phase != "initial":
                    self.assertEqual(restore.call_count, 1 + self.restrictions)
                self.assertNotIn("private", str(error.exception))
            else:
                cycle()
                self.assertEqual(restore.call_count, 2)

    def restore(self):
        if self.restrictions:
            self.phase = "visible"
            if self.fault in ("reader rollback", "reader both"):
                raise OSError("private")
            if self.fault == "reader journal":
                self.record.write_text("changed")
            return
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
            if self.reader and i >= 35:
                continue
            updated = self.phase == "cleanup" and i <= 12
            if self.fault == "arrival time" and i == 8:
                updated = False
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
        if self.reader and self.fault == "reader snapshot":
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
        self.reader = "CHLOE_KEY" in env
        if self.reader:
            self.assertEqual(env["CHLOE_KEY"], "reader-key")
            self.assertNotIn("ROSA_KEY", env)
            self.assertNotIn("reader-key", args)
            self.assertEqual(args[0], self.binary)
            config = Path(args[args.index("--config") + 1])
            self.assertNotEqual(config.parent, self.config.parent)
            return self.reader_command(args, config)
        if "--groups-add" in args:
            self.assertEqual(args[-3:], ["1", "--groups-add", "partner-restricted"])
            self.restrictions += 1
            self.phase = "restricted"
            if self.fault == "write failed":
                return subprocess.CompletedProcess(args, 1, b"", b"private")
        self.assertEqual(
            env["ROSA_KEY"], "cleanup-key" if self.phase == "cleanup" else "checked-key"
        )
        self.assertNotIn(env["ROSA_KEY"], args)
        if self.phase == "cleanup":
            self.assertNotIn(self.fault, ("config", "file"), "read before digest check")
        self.assertEqual(args[0], self.binary)
        self.config = Path(args[args.index("--config") + 1])
        self.assertNotIn(self.fixture, self.config.parents)
        if "compare" in args and self.phase == "initial":
            return self.refusal(Path(args[-1]))
        data = self.rosa_data(args)
        reply = dict(data=data, schema_version="4.0.27")
        if self.fault == "truncation" and self.phase == "cleanup" and "list" in args:
            reply["meta"] = dict(truncated=True)
        return subprocess.CompletedProcess(args, 0, json.dumps(reply).encode(), b"")

    def rosa_data(self, args):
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
        elif "--explain-left" in args:
            self.assertEqual(args[-3:], [OLD, self.files[OLD], "--explain-left"])
            self.compared.append("explained")
            data = self.explained()
        elif "compare" in args:
            self.compared.append(args[-2])
            data = self.result(args[-2])
        else:
            data = self.bug_command(args)
        return data

    def reader_command(self, args, config):
        data = {}
        if "set-server" in args:
            self.assertIn("CHLOE_KEY", args)
            self.assertIn(CHLOE, args)
            config.touch()
        elif "whoami" in args:
            data = dict(name=ROSA if self.fault == "reader name" else CHLOE, auth_mode="api_key")
        elif "save" in args:
            self.assertEqual(args[-3:], ["pay-m-4-0", "--limit", "3"])
        elif "snapshot" in args:
            self.reader_file = Path(args[-1])
            data = self.snapshot(OLD, self.reader_file)
        elif "adjacency" in args:
            self.assertEqual(args[-1], "1")
            error = dict(type="inaccessible", api_code=101 if self.fault == "wrong denial" else 102)
            data = dict(bugs=[], requests=[dict(requested="1", error=error)])
            if self.fault == "still visible":
                data = dict(data, bugs=[dict(id=1)])
        elif "compare" in args:
            return self.reader_comparison(args)
        else:
            data = self.bug_command(args)
        reply = dict(data=data, schema_version="4.0.27")
        return subprocess.CompletedProcess(args, 0, json.dumps(reply).encode(), b"")

    def reader_comparison(self, args):
        stderr = b""
        self.assertEqual(self.phase, "restricted")
        self.assertEqual(args[-3:], [OLD, self.reader_file, "--explain-left"])
        row: dict = dict(id=1, outcome="inaccessible")
        if self.fault in ("unverified", "reader both"):
            row["outcome"] = "undetermined"
        if self.fault == "leaked change":
            row["cause"] = "fixed"
        if self.fault == "leaked history":
            row["history"] = {"recorded": ["private"]}
        if self.fault == "reader file":
            self.reader_file.write_bytes(b"changed")
        if self.fault == "leaked stderr":
            stderr = b"private"
        data = dict(
            entered=[], left=[1], changed=[], departures=[row], departure_limit_reached=False
        )
        reply = dict(data=data, schema_version="4.0.27")
        if self.fault == "leaked envelope":
            reply["secret"] = "private"
        return subprocess.CompletedProcess(args, 0, json.dumps(reply).encode(), stderr)

    def detail(self, n):
        fault = self.fault if n == 10 else ""
        change = dict(
            field_name="target_milestone",
            removed=NEW if fault == "detail from" else OLD,
            added=OLD if fault == "detail to" else NEW,
            attachment_id=None,
        )
        event = dict(
            who=CHLOE if fault == "detail actor" else ROSA,
            when=START if fault == "detail time" else END,
            changes=[change],
        )
        state = dict(
            status="RESOLVED" if fault == "detail status" else "NEW",
            product="payments",
            resolution=None,
            version=["4.0"],
            target_milestone=NEW,
        )
        number = 9 if fault == "detail id" else n
        return dict(id=number, current=state, outcome="visible", history=dict(recorded=[event]))

    def explained(self):
        result = self.result(OLD)
        if self.fault == "summary only":
            return result
        rows = [self.detail(n) for n in MOVED]
        if self.fault == "missing detail":
            rows.pop()
        if self.fault == "repeat detail":
            rows.append(rows[-1])
        if self.fault == "changed membership":
            result["left"] = []
        if self.fault == "late snapshot":
            self.files[OLD].write_bytes(b"changed")
        result.update(departures=rows, departure_limit_reached=self.fault == "limit reached")
        return result

    def bug_command(self, args):
        if "--groups-add" in args:
            return {}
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
        drift = {"restored": "reader rows", "visible": "reader restored rows"}
        if self.reader and self.fault == drift.get(self.phase):
            data.pop()
        return data

    def cleanup_observation(self, command, n):
        fault = self.fault if n == 8 else ""
        if command == "view":
            return dict(
                id=9 if fault == "view id" else n,
                status="NEW",
                product="payments",
                resolution="",
                version=["4.0"],
                target_milestone=OLD if fault == "view milestone" else NEW,
                last_change_time=START if fault == "view time" else END,
            )
        row = dict(
            who=CHLOE if fault == "actor" else ROSA,
            when=START if fault == "stale" else END,
            field="status" if fault == "field" else "target_milestone",
            old_value="wrong" if fault == "from" else OLD,
            new_value="wrong" if fault == "to" else NEW,
            comment_id=None,
        )
        rows = [dict(row, when=START)]
        if fault != "missing history":
            rows.append(row)
        if fault == "extra edit":
            rows.append(row)
        return rows

    def observation(self, command, n):
        if self.phase == "cleanup":
            return self.cleanup_observation(command, n)
        if self.reader or self.phase in ("visible", "restricted"):
            return self.visibility_observation(command, n)
        return self.control_observation(command, n)

    def visibility_observation(self, command, n):
        if self.phase == "restored":
            if command == "view" and self.fault == "reader access":
                return {}
            if command == "history" and self.fault == "reader history":
                return [dict(field="summary")]
        if self.phase == "visible":
            if self.reader and command == "view" and self.fault == "reader restored view":
                return {}
            if not self.reader and command == "history" and self.fault == "rosa restored history":
                return [dict(field="summary")]
        if self.phase == "restricted" and command == "view":
            return dict(
                id=n,
                product="payments",
                groups=[] if self.fault == "unchanged group" else ["partner-restricted"],
                target_milestone=NEW if self.fault == "changed milestone" else OLD,
            )
        return self.control_observation(command, n)

    def control_observation(self, command, n):
        edited = n == 3 and self.comment
        if command == "view":
            changed = (edited and self.fault != "frozen") or (
                self.fault == "restored bug" and self.phase == "restored" and n == 2
            )
            return dict(
                product="payments",
                groups=[],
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

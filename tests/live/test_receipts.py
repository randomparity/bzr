"""Offline controls for the private payments receipt check."""

import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import MagicMock, Mock, patch

import focused
import live_test as live
import receipts
import release_checks

ANALYSIS = "release-blocker-analysis-closed"
CLEANUP = "post-release-cleanup-closed"
ROSA = "rosa-marin@harborline.test"
OLD, NEW = "pay-m-4-0", "pay-m-4-1"
START, END = "2026-12-27T00:00:00Z", "2026-12-27T00:00:02Z"
IDS = {"a": 31, "b": 18, "c": 19, "d": 40}
SERVER = "http://127.0.0.1:8123"
REAL_RUN = subprocess.run


def confirmed(number) -> dict:
    changes = {"target_milestone": dict(removed=OLD, added=NEW)}
    details = dict(last_change_time=END, changes=changes)
    return dict(id=number, outcome="confirmed", receipt=details)


def log(number, status):
    return f'host - - [date zone] "PUT /rest/bug/{number}?private HTTP/1.1" {status} 0 "-" "-"'


class ReceiptTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.binary = self.root / "bzr"
        self.binary.touch()
        self.candidate = (self.binary, "", live.digest(self.binary))
        self.entry = self.root / "state/journal/canonical/record"
        self.entry.parent.mkdir(parents=True)
        self.entry.write_text("base")

    def test_selection(self):
        args = ["--fixture", "/demo", "--checkpoint", ANALYSIS, "--check", "receipts"]
        with redirect_stderr(io.StringIO()):
            for bad in (
                args,
                args[:3] + ["intake-closed", *args[4:], "--replace"],
                args[:-1] + ["intake-update", "--replace"],
            ):
                with self.assertRaises(SystemExit):
                    focused.options(bad)
            try:
                self.assertEqual(focused.options([*args, "--replace"]).checkpoint, ANALYSIS)
            except SystemExit:
                self.fail("receipts unavailable at analysis")

    def test_marker(self):
        self.assert_missing_check("checked duplicates collision", "undo")
        self.assert_missing_check("checked collision undo", "duplicates")
        self.assert_missing_check("checked duplicates collision undo", "receipt")

    def assert_missing_check(self, triage, missing):
        sha = "a" * 64
        answers: list[object] = [sha, ""]
        for event, response in zip(
            live.STOPS,
            ["checked", triage, "checked " + " ".join(map(str, range(1, 38)))],
        ):
            answers += [
                "",
                f"verify: 1200 checks, 0 divergences, 0 unverifiable\n"
                f"acceptance passed: canonical {event} {sha}",
                response,
            ]
            if event == "active-triage-closed":
                answers.append("checked blocker traversal")
        answers.append(AssertionError(f"advanced without {missing}"))
        with (
            patch("live_test.run", side_effect=answers),
            redirect_stdout(io.StringIO()),
            redirect_stderr(io.StringIO()),
        ):
            with self.assertRaisesRegex(RuntimeError, missing):
                live.walkthrough(self.root, {"BZ_PORT": "8123"}, self.candidate)

    def test_failed_probe_blocks_grants(self):
        scenario = MagicMock()
        scenario.load_scenario.return_value.digest = "sha"
        canonical = MagicMock(STOREFRONT="a", EXPORT="b", TRACKERS=[])
        canonical.resolve.return_value = dict(IDS, **{str(i): i for i in range(37)})
        canonical.PAYMENTS = {ANALYSIS: (map(str, range(37)), set())}
        expected = MagicMock()
        expected.reachable.return_value = {"a": 0, "b": 3}
        modules = {
            "bzr_live.scenario": scenario,
            "bzr_live.provision": Mock(),
            "bzr_live.verify": SimpleNamespace(canonical=canonical),
            "bzr_live.verify.expected": expected,
            "bzr_live.verify.runner": MagicMock(),
            "payments": Mock(ANALYSIS=ANALYSIS),
        }
        links = [{"id": 31, "depth": 0}, {"id": 18, "depth": 3}]
        response = json.dumps(dict(data=links, meta=dict(truncated=False)))
        with (
            patch.dict(sys.modules, modules),
            patch.dict(os.environ, BZ_PORT="8123", BZR_LIVE_BZR=str(self.binary)),
            patch.object(sys, "argv", ["check", ANALYSIS, "sha"]),
            patch("subprocess.run", return_value=Mock(stdout=response)),
            patch("release_checks.check_writes", side_effect=RuntimeError("rollback")) as check,
            patch("release_checks.grants") as grants,
            redirect_stderr(io.StringIO()),
            self.assertRaisesRegex(RuntimeError, "rollback"),
        ):
            release_checks.main()
        check.assert_called_once_with(self.binary, canonical.resolve.return_value, receipts)
        grants.assert_not_called()

    def test_restored_checkpoint(self):
        fixture = MagicMock()
        fixture.verify.canonical.REPORT = "a"
        fixture.demo.endpoint.return_value = ("127.0.0.1", 8123)
        modules = {
            "bzr_live": fixture,
            "bzr_live.provision": Mock(),
            "bzr_live.scenario": MagicMock(),
            "bzr_live.verify": fixture.verify,
            "payments": Mock(),
        }
        for address, ids, reason in (
            ("wrong", IDS, "wrong project"),
            (SERVER[7:], {}, "wrong journal"),
        ):
            fixture.verify.canonical.resolve.side_effect = [IDS, ids]
            with (
                patch.dict(sys.modules, modules),
                patch("focused.run", side_effect=["", address]),
                redirect_stdout(io.StringIO()),
                redirect_stderr(io.StringIO()),
            ):
                check = focused.prepare(
                    self.root, self.root, self.root, self.candidate, {}, event=ANALYSIS
                )
                with self.assertRaisesRegex(RuntimeError, reason):
                    check("receipts")

    def test_refusals(self):
        self.probe("")
        self.probe("400", valid=True)
        for fault in (
            "actor",
            "candidate",
            "alias",
            "baseline",
            "preview value",
            "preview records",
            "preview file",
            "preview write",
            "preview PUT",
            "preflight",
            "resource",
            "action",
            "exit",
            "stderr",
            "counts",
            "type",
            "failure",
            "missing error",
            "wrong error type",
            "extra failure member",
            "extra batch member",
            "extra success",
            "duplicate success",
            "missing PUT",
            "extra PUT",
            "extra POST",
            "order",
            "500",
            "408",
            "429",
            "timestamp",
            "actor history",
            "old history",
            "new history",
            "field",
            "missing history",
            "extra history",
            "peer",
            "view",
            "version",
            "server",
            "header ids",
            "line end",
            "restore view",
            "restore history",
            "journal",
            "rollback",
            "both",
        ):
            with self.subTest(fault=fault):
                self.probe(fault)

    def test_record_faults(self):
        for channel in ("stdout", "file"):
            for error in (
                "missing",
                "extra",
                "repeat",
                "swapped",
                "wrong",
                "null",
                "phantom",
                "old",
                "new",
                "time",
                "duplicate key",
                "number",
                "refused",
            ):
                with self.subTest(channel=channel, error=error):
                    self.probe(error, channel=channel)

    def probe(self, fault, *, channel=None, valid=False):
        self.fault, self.channel = fault, channel
        self.phase = "before"
        self.entry.write_text("base")
        self.binary.touch()
        self.candidate = (self.binary, "", live.digest(self.binary))
        canonical = SimpleNamespace(
            PAYMENTS={ANALYSIS: (set(IDS), set()), CLEANUP: ({"d"}, {"a", "b", "c"})}
        )
        provision = Mock()
        provision.KeyStore.return_value.actor_key.side_effect = {"rosa-marin": "rosa"}.get
        modules = {
            "bzr_live.provision": provision,
            "bzr_live.verify": SimpleNamespace(canonical=canonical),
            "bzr_live.demo": Mock(compose_project_name=Mock(return_value="project")),
            "payments": SimpleNamespace(ROSA=ROSA, ANALYSIS=ANALYSIS, CLEANUP=CLEANUP),
        }
        restore = Mock(side_effect=self.restore)
        ids = dict(IDS, c=18) if fault == "alias" else IDS
        args = self.candidate, self.root, {"BZ_PORT": "8123"}, ids, restore
        with patch.dict(sys.modules, modules), patch("subprocess.run", side_effect=self.command):
            if fault and not valid:
                with self.assertRaises(RuntimeError) as error:
                    receipts.exercise(*args)
                if fault == "both":
                    self.assertRegex(str(error.exception), "preview and rollback")
                    self.assertIn(str(error.exception).encode(), live.PROBES)
                    self.assertIn(str(error.exception), focused.SAFE_ASSERTIONS)
            else:
                receipts.exercise(*args)
        if fault not in {"actor", "candidate", "alias", "baseline"}:
            restore.assert_called_once_with()

    def restore(self):
        if self.fault in ("rollback", "both"):
            raise OSError("private")
        if self.fault == "journal":
            self.entry.write_text("other")
        self.phase = "restored"

    def observe(self, number, command):
        changed = self.phase == "written" and number != 19
        fault = self.fault if number == 18 else ""
        if command == "view":
            milestone = NEW if changed else OLD
            bad = {
                "before": "baseline",
                "preview": "preview write",
                "written": "view",
                "restored": "restore view",
            }
            if fault == bad[self.phase] or (
                number == 19 and self.phase == "written" and self.fault == "peer"
            ):
                milestone = "other"
            return dict(
                id=number,
                product="payments",
                target_milestone=milestone,
                last_change_time=END if changed else START,
            )
        history = [{"field": "priority"}]
        if self.phase == "restored" and fault == "restore history":
            return []
        if changed and fault != "missing history":
            row = dict(field="target_milestone", when=END, who=ROSA, old_value=OLD, new_value=NEW)
            for key, problem in zip(
                row, ["field", "timestamp", "actor history", "old history", "new history"]
            ):
                if fault == problem:
                    row[key] = "other"
            history.extend([row] * (2 if fault == "extra history" else 1))
        return history

    def command(self, args, *, env, input=None, **kwargs):
        if args[0] == "docker":
            return self.access_log(args, kwargs["cwd"])
        if self.fault == "candidate":
            self.binary.write_bytes(b"changed")
        self.assertEqual(env["ACTOR_KEY"], "rosa")
        if args[-1] == "whoami":
            data = dict(name="wrong" if self.fault == "actor" else ROSA, auth_mode="api_key")
        elif "update" in args:
            path = Path(args[args.index("--receipt-file") + 1])
            if "--dry-run" not in args:
                self.assertEqual(self.phase, "preview")
                self.assertEqual(input, self.batch)
                return self.update(path)
            data = self.preview(input, path)
        else:
            data = self.observe(int(args[-1]), args[-2])
        return subprocess.CompletedProcess(args, 0, json.dumps({"data": data}).encode(), b"")

    def preview(self, payload, path):
        self.batch = payload
        self.phase = "preview"
        changes = json.loads(payload)
        if self.fault == "preview value":
            changes[1]["target_milestone"] = OLD
        data = dict(resource="bug", action="dry-run", ids=[31, 18, 19], changes=changes)
        if self.fault in ("preview records", "both"):
            data["updates"] = [confirmed(18)]
        if self.fault == "preview file":
            path.touch()
        return data

    def access_log(self, args, cwd):
        self.assertEqual(cwd, self.root)
        self.assertIn("project", args)
        lines = [log(31, 200)]
        if self.phase == "preview" and self.fault == "preview PUT":
            lines.append(log(31, 200))
        if self.phase == "written":
            status = int(self.fault) if self.fault.isnumeric() else 200
            if self.fault == "extra POST":
                lines.append(log(18, 200).replace("PUT", "POST"))
            writes = [log(31, 200), log(18, 200), log(19, status)]
            lines.extend(
                {"missing PUT": writes[:2], "extra PUT": writes * 2, "order": writes[::-1]}.get(
                    self.fault, writes
                )
            )
        result = REAL_RUN(
            args[args.index("awk") : -1],
            input="\n".join(lines).encode(),
            capture_output=True,
            check=True,
        )
        self.assertNotIn(b"private", result.stdout)
        return result

    def records(self, channel):
        second = confirmed(18)
        rows = [confirmed(31), second, dict(id=19, outcome="failed", receipt=None)]
        if channel != self.channel:
            return rows
        if self.fault in ("old", "new"):
            key = "removed" if self.fault == "old" else "added"
            second["receipt"]["changes"]["target_milestone"][key] = "other"
        if self.fault == "time":
            second["receipt"]["last_change_time"] = START
        return {
            "swapped": rows[::-1],
            "repeat": [rows[0], rows[0], rows[2]],
            "missing": rows[:2],
            "extra": rows + rows[:1],
            "phantom": rows[:2] + [confirmed(19)],
            "wrong": [rows[0], confirmed(40), rows[2]],
            "number": [rows[0], confirmed(18.0), rows[2]],
            "null": [rows[0], dict(second, receipt=None), rows[2]],
            "refused": [*rows[:2], dict(rows[2], receipt={})],
        }.get(self.fault, rows)

    def encode(self, data, channel):
        raw = json.dumps(data)
        if self.channel == channel and self.fault == "duplicate key":
            raw = raw.replace('"receipt": null', '"receipt": {}, "receipt": null')
        return raw.encode()

    def failure(self):
        failure = dict(id=19, error_type="api", exit_code=4, error="private")
        if self.fault == "failure":
            failure["error_type"] = "collision"
        if self.fault == "missing error":
            del failure["error"]
        if self.fault == "wrong error type":
            failure["error"] = 4
        if self.fault == "extra failure member":
            failure["other"] = "private"
        return failure

    def update(self, path):
        self.phase = "written"
        keys = [31, 18, 19]
        header = dict(
            version=True if self.fault == "version" else 1,
            server="other" if self.fault == "server" else SERVER,
            ids=keys[::-1] if self.fault == "header ids" else keys,
        )
        content = b"\n".join(self.encode(row, "file") for row in [header, *self.records("file")])
        path.write_bytes(content if self.fault == "line end" else content + b"\n")
        failure = self.failure()
        ok = {"extra success": keys, "duplicate success": [31, 31]}.get(self.fault, keys[:2])
        data = dict(
            resource="user" if self.fault == "resource" else "bug",
            action="dry-run" if self.fault == "action" else "updated",
            succeeded=ok,
            failed=[failure],
            updates=self.records("stdout"),
        )
        if self.fault == "extra batch member":
            data["other"] = "private"
        if self.fault == "preflight":
            data = dict(succeeded=[], failed=[failure])
        error = dict(type="batch_partial_failure", exit_code=11, succeeded=2, failed=1)
        if self.fault == "counts":
            error["failed"] = 0
        if self.fault == "type":
            error["type"] = "wrong"
        stderr = b"warning\n" + json.dumps({"error": error}).encode() + b"\n"
        if self.fault == "stderr":
            stderr += b"private"
        return subprocess.CompletedProcess(
            [], 0 if self.fault == "exit" else 11, self.encode({"data": data}, "stdout"), stderr
        )


if __name__ == "__main__":
    unittest.main()

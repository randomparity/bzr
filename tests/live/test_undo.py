"""Offline observations for the active-triage undo probe."""

import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import MagicMock, Mock, patch

import focused
import live_test as live
import release_checks
import undo

EVENT = "active-triage-closed"
SERVER = "http://127.0.0.1:8123"
IDS = {"report": 21, "cart": 12}
TRIAGER = "devon-pryce@harborline.test"
DEV = "priya-raman@harborline.test"
NOW, LATER = "2026-12-29T00:00:00Z", "2026-12-29T00:00:02Z"
NOTICE = "History and comments remain. Sent mail cannot be recalled. Updates may send new mail."
FIELDS = ["op_sys", "platform", "priority", "severity", "summary", "url", "whiteboard"]


class UndoTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.binary = self.root / "bzr"
        self.binary.touch()
        self.candidate = self.binary, "", live.digest(self.binary)
        self.entry = self.root / "state/journal/canonical/record"
        self.entry.parent.mkdir(parents=True)
        self.entry.write_text("base")
        self.fixture = MagicMock()
        self.fixture.demo.endpoint.return_value = ("127.0.0.1", 8123)
        canonical = self.fixture.verify.canonical
        canonical.REPORT, canonical.CART = IDS
        canonical.resolve.return_value = IDS
        self.fixture.provision.KeyStore.return_value.actor_key.side_effect = lambda name: name
        modules = {
            "bzr_live": self.fixture,
            "bzr_live.demo": self.fixture.demo,
            "bzr_live.provision": self.fixture.provision,
            "bzr_live.scenario": MagicMock(),
            "bzr_live.verify": self.fixture.verify,
        }
        imports = patch.dict(sys.modules, modules)
        imports.start()
        self.addCleanup(imports.stop)

    def test_selection(self):
        for name in ("undo", "duplicates"):
            with self.subTest(name=name):
                self.assert_selection(name)

    def assert_selection(self, name):
        args = ["--fixture", "/demo", "--check", name, "--checkpoint", EVENT]
        with redirect_stderr(io.StringIO()):
            for bad in (args, args[:-1] + ["intake-closed", "--replace"]):
                with self.assertRaises(SystemExit):
                    focused.options(bad)
        self.assertEqual(focused.options(args + ["--replace"]).check, name)

    def test_focused_restore(self):
        for address, restored, error in (
            ("wrong", IDS, "wrong project"),
            (SERVER[7:], {}, "wrong journal"),
            (SERVER[7:], IDS, ""),
        ):
            self.fixture.verify.canonical.resolve.side_effect = [IDS, restored]
            with (
                patch("focused.run", side_effect=["", address]),
                patch("undo.exercise") as probe,
                redirect_stdout(io.StringIO()),
                redirect_stderr(io.StringIO()),
            ):
                check = focused.prepare(
                    self.root, self.root, self.root, self.candidate, {}, event=EVENT
                )
                if error:
                    with self.assertRaisesRegex(RuntimeError, error):
                        check("undo")
                    probe.assert_not_called()
                else:
                    check("undo")
                    self.assertEqual(
                        probe.call_args.args[:4],
                        (self.candidate, self.root, {"BZ_PORT": "8123"}, IDS),
                    )

    def test_duplicates(self):
        for address, restored, result, error in (
            ("wrong", IDS, None, "wrong project"),
            (SERVER[7:], {}, None, "wrong journal"),
            (SERVER[7:], IDS, None, "missing duplicates"),
            (SERVER[7:], IDS, RuntimeError("duplicates unsupported"), "duplicates unsupported"),
            (SERVER[7:], IDS, "duplicates", ""),
        ):
            self.fixture.verify.canonical.resolve.side_effect = [IDS, restored]
            with (
                patch("focused.run", side_effect=["", address]) as run,
                patch("focused.duplicates", side_effect=[result]) as probe,
                redirect_stdout(io.StringIO()),
                redirect_stderr(io.StringIO()),
            ):
                check = focused.prepare(
                    self.root, self.root, self.root, self.candidate, {}, event=EVENT
                )
                if error:
                    with self.assertRaisesRegex(RuntimeError, error):
                        check("duplicates")
                else:
                    check("duplicates")
                if error.startswith("wrong"):
                    probe.assert_not_called()
                    continue
                self.assertEqual(run.call_count, 2)
                probe.assert_called_once_with(self.candidate, self.root, {"BZ_PORT": "8123"}, IDS)

    def test_canonical_checkpoint(self):
        for fault in (
            "",
            "duplicates",
            "missing duplicates",
            "collision rollback",
            "undo round trip",
        ):
            with self.subTest(fault=fault):
                actions = self.check_checkpoint(fault)
                expected: list[tuple[str, object]] = [("duplicates", IDS)]
                if "duplicates" in fault:
                    self.assertEqual(actions, expected)
                    continue
                expected.extend([("save", EVENT), ("collision", IDS), ("restore", EVENT)])
                if fault != "collision rollback":
                    expected.extend([("undo", IDS), ("restore", EVENT)])
                self.assertEqual(actions, expected)

    def check_checkpoint(self, fault):
        actions = []

        def command(*args, **kwargs):
            if "port" in args:
                return SERVER[7:]
            actions.append((args[3], args[4]))
            if args[3] == "restore" and fault == "collision rollback":
                raise RuntimeError(fault)

        def duplicates(candidate, fixture, env, ids):
            actions.append(("duplicates", ids))
            if fault == "duplicates":
                raise RuntimeError(fault)
            return None if fault == "missing duplicates" else "duplicates"

        def probe(name):
            def run(candidate, fixture, env, ids, restore):
                actions.append((name, ids))
                restore()
                if name == "undo" and fault == "undo round trip":
                    raise RuntimeError(fault)

            return run

        scenario = MagicMock()
        scenario.load_scenario.return_value.digest = "sha"
        modules = {
            "bzr_live.scenario": scenario,
            "bzr_live.verify.expected": MagicMock(),
            "bzr_live.verify.runner": MagicMock(),
        }
        bug = dict(id=12, assigned_to=DEV, status="IN_PROGRESS", target_milestone="store-m-4-0")
        history = [dict(field=k, new_value=v) for k, v in dict(bug, keywords="data-loss").items()]
        answers = [Mock(stdout=json.dumps(dict(data=data))) for data in (bug, history)]
        with (
            patch.dict(sys.modules, modules),
            patch.object(sys, "argv", ["check", EVENT, "sha"]),
            patch("subprocess.run", side_effect=answers),
            patch("release_checks.run", side_effect=command),
            patch("pathlib.Path.cwd", return_value=self.root / "fixture"),
            patch.dict(os.environ, BZ_PORT="8123", BZR_LIVE_BZR=str(self.binary)),
            patch("release_checks.duplicates", side_effect=duplicates),
            patch("collision.exercise", side_effect=probe("collision")),
            patch("undo.exercise", side_effect=probe("undo")),
            redirect_stderr(io.StringIO()) as trace,
        ):
            with redirect_stdout(io.StringIO()) as output:
                if fault:
                    with self.assertRaisesRegex(RuntimeError, fault):
                        release_checks.main()
                else:
                    release_checks.main()
            self.assertEqual(
                output.getvalue(), "" if fault else "checked duplicates collision undo\n"
            )
        if fault == "duplicates":
            stderr = trace.getvalue().encode() + b"wrong exit\n"
            failure = subprocess.CompletedProcess([], 1, b"", stderr)
            with patch("subprocess.run", return_value=failure):
                with self.assertRaisesRegex(RuntimeError, "^duplicates$"):
                    live.run("uv", probe=True)
        return actions

    def test_distinct_originals(self):
        report, cart = undo.prepare(Mock(), IDS.values()).values()
        for field in FIELDS:
            self.assertNotEqual(report[field], cart[field], field)

    def test_contracts(self):
        self.probe("", "")
        cases = {
            "wrong actor": ("actor",),
            "candidate changed": ("digest",),
            "undo setup": ("setup",),
            "undo round trip": (
                "header",
                "file",
                "swapped",
                "delta",
                "time",
                "target",
                "unchanged",
                "history",
                "who",
                "duplicate",
                "comment",
                "inverse",
                "confirmed",
                "missing field",
                "skipped",
                "notice",
                "preview",
                "alias",
                "lost comment",
                "inverse history",
                "inverse actor",
            ),
            "undo stale setup": (
                "second file",
                "second delta",
                "same second",
                "older",
                "developer",
                "peer",
                "no edit",
            ),
            "undo stale refusal": (
                "wrong exit",
                "error",
                "counts",
                "trailing",
                "stale preview",
                "attempted",
                "refused",
                "evidence",
                "first changed",
                "second changed",
                "new comment",
                "new activity",
            ),
            "undo rollback": ("journal", "restored bug", "rollback"),
            "undo round trip and rollback": ("both",),
        }
        for stage, faults in cases.items():
            for fault in faults:
                with self.subTest(fault=fault):
                    self.probe(fault, stage)

    def probe(self, fault, stage):
        self.fault = fault
        self.binary.write_bytes(b"")
        self.entry.write_text("base")
        self.calls = []
        self.paths = []
        self.reset()

        def restore():
            self.reset()
            if fault == "journal":
                self.entry.write_text("changed")
            if fault == "restored bug":
                self.views[12]["priority"] = "changed"
            if fault in ("rollback", "both"):
                raise ValueError("private")

        cleanup = Mock(side_effect=restore)
        args = self.candidate, self.root, {"BZ_PORT": "8123"}, IDS, cleanup
        with patch("time.sleep"), patch("subprocess.run", side_effect=self.command):
            if fault:
                with self.assertRaises(RuntimeError) as error:
                    undo.exercise(*args)
                self.assertEqual(str(error.exception), stage)
                if stage == "undo stale setup":
                    self.assertEqual(self.calls, [0])
            else:
                undo.exercise(*args)
                self.assertEqual(self.calls, [0, 11])
                self.assertEqual(len(set(self.paths)), 2)
        self.assertEqual(cleanup.call_count, int(fault not in ("actor", "digest")))
        self.assertFalse(any(p.exists() for p in self.paths))

    def reset(self):
        self.views: dict[int, dict] = {
            i: dict(id=i, alias=[key], last_change_time=NOW) for key, i in IDS.items()
        }
        self.histories = {i: [] for i in IDS.values()}
        self.comments = {i: [] for i in IDS.values()}

    def command(self, args, *, env, input, **kwargs):
        self.assertEqual(args[0], self.binary)
        email = args[args.index("--server-email") + 1]
        self.assertEqual(env["ACTOR_KEY"], email.split("@")[0])
        command = args[args.index("--server-email") + 2 :]
        code, stderr = 0, b""
        if command == ["whoami"]:
            data = dict(name="wrong" if self.fault == "actor" else email, auth_mode="api_key")
            if self.fault == "digest":
                self.binary.write_bytes(b"changed")
        elif command[:2] == ["bug", "undo"]:
            self.assertNotIn("--dry-run", command)
            self.assertEqual(command[2], self.paths[-1])
            data, code, stderr = self.undo()
            self.calls.append(code)
        elif input:
            data = self.batch(json.loads(input), command, email)
        else:
            verb, number = command[1], int(command[2])
            if verb == "update":
                values = dict(zip(command[3::2], command[4::2]))
                if email == DEV:
                    self.edit(values)
                else:
                    self.setup_bug(number, values)
                data = {}
            else:
                data = {"view": self.views, "history": self.histories, "list": self.comments}[verb][
                    number
                ]
        return subprocess.CompletedProcess(args, code, json.dumps({"data": data}).encode(), stderr)

    def setup_bug(self, number, values):
        fields = {name[2:]: value for name, value in values.items() if name != "--field"}
        fields["op_sys"] = values["--field"].split("=")[1]
        self.assertEqual(sorted(fields), FIELDS)
        self.views[number].update(fields)
        if number == 12 and self.fault == "setup":
            self.views[number]["platform"] = self.views[21]["platform"]
        self.histories[number].append(
            dict(
                who=TRIAGER,
                when=NOW,
                field="summary",
                old_value="original",
                new_value=fields["summary"],
                comment_id=None,
            )
        )

    def change(self, i, fields, actor, stamp):
        bug = self.views[i]
        bug["last_change_time"] = stamp
        changes = {}
        for key, value in fields.items():
            old = bug[key][0] if key == "alias" else bug[key]
            bug[key] = [value] if key == "alias" else value
            changes[key] = dict(removed=old, added=value)
            self.histories[i].append(
                dict(who=actor, when=stamp, field=key, old_value=old, new_value=value)
            )
        return changes

    def note(self, i, text, actor, stamp):
        self.comments[i].append(
            dict(
                bug_id=i,
                creator=actor,
                creation_time=stamp,
                text=text,
                is_private=False,
                id=len(self.comments[i]) + 1,
            )
        )

    def batch(self, items, command, email):
        self.assertEqual(email, TRIAGER)
        path = command[command.index("--receipt-file") + 1]
        self.assertFalse(path.exists())
        self.paths.append(path)
        self.records: list[dict] = []
        for item in items:
            i = item.pop("id")
            if not self.calls:
                self.assertIn("op_sys=All", command)
                item["op_sys"] = "All"
                self.note(i, item.pop("comment"), email, NOW)
                self.histories[i][0]["comment_id"] = 1
                self.assertEqual(sorted(item), sorted(FIELDS + ["alias"]))
            delta = self.change(i, item, email, NOW)
            self.records.append(
                dict(id=i, outcome="confirmed", receipt=dict(changes=delta, last_change_time=NOW))
            )
        self.corrupt_forward()
        header = dict(
            version=True if self.fault == "header" else 1, server=SERVER, ids=list(IDS.values())
        )
        rows = [header, *self.records]
        if self.fault == ("second file" if self.calls else "file"):
            rows.pop()
        path.write_text("".join(json.dumps(row) + "\n" for row in rows))
        return dict(
            resource="bug",
            action="updated",
            succeeded=list(IDS.values()),
            failed=[],
            updates=self.records,
        )

    def corrupt_forward(self):
        fault = self.fault
        receipt = self.records[-1]["receipt"]
        if fault == ("second delta" if self.calls else "delta"):
            receipt["changes"]["summary"]["removed"] = "wrong"
        if fault == "swapped":
            self.records.reverse()
        if fault == "time":
            receipt["last_change_time"] = LATER
        if fault == "target":
            self.views[12]["priority"] = "wrong"
        if fault == "unchanged":
            self.views[12]["summary"] = receipt["changes"]["summary"]["removed"]
        self.corrupt_activity()

    def corrupt_activity(self):
        fault = self.fault
        if fault == "history":
            self.histories[12].pop()
        if fault == "who":
            self.histories[12][-1]["who"] = DEV
        if fault == "duplicate":
            self.histories[12].append(self.histories[12][-1])
        if fault == "comment":
            self.comments[12][-1]["text"] = "bad"

    def edit(self, values):
        fault = self.fault
        stamp = {"same second": NOW, "older": "2026-12-28T23:59:59Z"}.get(fault, LATER)
        actor = TRIAGER if fault == "developer" else DEV
        self.change(12, dict(summary=values["--summary"]), actor, LATER)
        self.note(12, values["--comment"], actor, LATER)
        self.views[12]["last_change_time"] = stamp
        if fault == "no edit":
            self.histories[12].pop()
        if fault == "peer":
            self.views[21]["summary"] = "changed"

    def undo(self):
        fault = self.fault
        if self.calls:
            return self.refusal()
        for record in self.records:
            i = record["id"]
            before = {
                k: v["removed"] for k, v in record["receipt"]["changes"].items() if k != "alias"
            }
            self.change(i, before, TRIAGER, NOW)
        rows: list[dict] = [
            dict(
                id=i,
                status="confirmed",
                fields=FIELDS.copy(),
                skipped={"alias": "no verified independent inverse"},
            )
            for i in IDS.values()
        ]
        self.corrupt_inverse()
        if fault == "missing field":
            rows[1]["fields"].pop()
        if fault == "confirmed":
            rows[1]["status"] = "noop"
        if fault == "skipped":
            rows[1]["skipped"] = {}
        notice = "private" if fault in ("notice", "both") else NOTICE
        return dict(dry_run=fault == "preview", notice=notice, rows=rows), 0, b""

    def corrupt_inverse(self):
        fault = self.fault
        if fault == "inverse":
            self.views[12]["platform"] = "wrong"
        if fault == "inverse history":
            self.histories[12].pop()
        if fault == "inverse actor":
            self.histories[12][-1]["who"] = DEV
        if fault == "alias":
            self.views[12]["alias"] = ["cart"]
        if fault == "lost comment":
            self.comments[12].clear()

    def refusal(self):
        fault = self.fault
        summary = self.histories[12][-1]
        change = dict(
            who=DEV,
            when=LATER,
            field="summary",
            removed=summary["old_value"],
            added=summary["new_value"],
        )
        note = dict(who=DEV, when=LATER, id=2)
        evidence = dict(
            fields=dict(status="available", entries=[change]),
            comments=dict(status="available", entries=[note]),
        )
        failure = dict(
            id=12, error_type="collision", exit_code=14, evidence=evidence, error="collision"
        )
        rows = [
            dict(id=21, status="unattempted", fields=["summary"], skipped={}),
            dict(
                id=12,
                status="refused",
                fields=[],
                skipped={"summary": "preflight failed"},
                failure=failure,
            ),
        ]
        if fault == "attempted":
            rows[0]["status"] = "confirmed"
        if fault == "refused":
            rows[1]["status"] = "failed"
        if fault == "evidence":
            note["id"] = 5
        self.corrupt_stale(summary)
        error = dict(type="batch_partial_failure", exit_code=11, succeeded=0, failed=1)
        if fault == "counts":
            error["failed"] = True
        if fault == "error":
            error["type"] = "other"
        stderr = b"trace\n" + json.dumps(dict(error=error)).encode() + b"\n"
        if fault == "trailing":
            stderr += b"invalid"
        return (
            dict(dry_run=fault == "stale preview", notice=NOTICE, rows=rows),
            0 if fault == "wrong exit" else 11,
            stderr,
        )

    def corrupt_stale(self, summary):
        fault = self.fault
        if fault == "first changed":
            self.views[21]["summary"] = "changed"
        if fault == "second changed":
            self.views[12]["summary"] = "changed"
        if fault == "new comment":
            self.note(21, "extra", DEV, LATER)
        if fault == "new activity":
            self.histories[12].append(summary)


if __name__ == "__main__":
    unittest.main()

"""Negative controls for triage requests and the two replay entry paths."""

import io
import json
import os
import re
import runpy
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import Mock, patch

import flag_queues
import live_test as live
import triage
from test_blockers import CLEAR, DENIAL, OPEN, UNPROVEN, wire

MEMBER = "member@example.test"
OTHER = "nonmember@example.test"
IDS = {"bug:root": 4, "attachment:notes": 8, "bug:blocker": 5, "bug:clear": 6}
EARLY = "2026-12-01T02:00:01Z"
LATE = "2026-12-01T02:00:04Z"
REVIEW = dict(
    flag="review",
    direction="outgoing",
    other_party=OTHER,
    bug_id=4,
    attachment_id=None,
    modification_date=EARLY,
)
FEEDBACK = dict(
    REVIEW, flag="feedback", direction="incoming", attachment_id=8, modification_date=LATE
)
SIGNOFF = dict(
    name="signoff", status="?", setter="operator@example.test", requestee="observer@example.test"
)
PENDING = dict(name="review", status="?", setter=MEMBER, requestee=OTHER)
NOTES = dict(name="feedback", status="?", setter=OTHER, requestee=MEMBER)


def replies(pending=True, review=REVIEW, feedback=FEEDBACK):
    def reply(rows):
        return json.dumps(dict(schema_version="4.0.27", data=rows)).encode()

    sent = [review] if pending else []
    received = [dict(review, direction="incoming", other_party=MEMBER)] if pending else []
    made = [dict(feedback, direction="outgoing", other_party=MEMBER)]
    return [
        list(map(reply, [[feedback], sent, sent + [feedback]])),
        list(map(reply, [received, made, received + made])),
    ]


class QueueTest(unittest.TestCase):
    def check(self, results):
        clients = [Mock(), Mock()]
        for client, answers in zip(clients, results):
            client.read_bytes.side_effect = answers
        flag_queues.queues(clients, 4, 8, True, {})
        for client in clients:
            args = [c.args[0] for c in client.read_bytes.call_args_list]
            self.assertEqual(args[0], ["bug", "requests"])
            self.assertEqual(args[1], ["bug", "requests", "--direction", "outgoing"])
            self.assertEqual(args[2], ["bug", "requests", "--direction", "both"])

    def test_queues(self):
        self.check(replies())
        both = replies()[0][2]
        bad = [
            b"{}",
            b"[]",
            b"private",
            both.replace(b'"data"', b'"data": [], "data"'),
            b'{"schema_version":"1","meta":{"truncated":true},"data":'
            + json.dumps([REVIEW, FEEDBACK]).encode()
            + b"}",
        ]
        for actor in range(2):
            for direction in range(3):
                values = replies()
                values[actor][direction] = b'{"schema_version":"1","data":[]}'
                with (
                    self.subTest(actor=actor, direction=direction),
                    self.assertRaises((RuntimeError, KeyError, TypeError, ValueError)),
                ):
                    self.check(values)
        for rows in (
            [FEEDBACK, REVIEW],
            [REVIEW, FEEDBACK, REVIEW],
            [REVIEW, FEEDBACK, dict(REVIEW, flag="signoff")],
        ):
            bad.append(json.dumps(dict(data=rows, schema_version="1")).encode())
        for field, value in dict(
            bug_id=4.0,
            attachment_id=8,
            other_party=MEMBER,
            direction="incoming",
            modification_date=LATE,
        ).items():
            changed = [dict(REVIEW, **{field: value}), FEEDBACK]
            bad.append(json.dumps(dict(data=changed, schema_version="1")).encode())
        for answer in bad:
            values = replies()
            values[0][2] = answer
            with (
                self.subTest(answer=answer),
                self.assertRaises((RuntimeError, KeyError, TypeError, ValueError)),
            ):
                self.check(values)
        for stamp in (
            LATE,
            LATE.replace("04Z", "05Z"),
            EARLY.replace("T", " "),
            EARLY.replace("Z", "+02:00"),
            EARLY.replace("12-01", "13-01"),
        ):
            with (
                self.subTest(stamp=stamp),
                self.assertRaises((RuntimeError, KeyError, TypeError, ValueError)),
            ):
                self.check(replies(review=dict(REVIEW, modification_date=stamp)))


class RestoreTest(unittest.TestCase):
    def attempt(self, fault):
        with tempfile.TemporaryDirectory() as tmp:
            fixture = Path(tmp) / "fixture"
            entry = fixture / "state/journal/triage/record"
            entry.parent.mkdir(parents=True)
            entry.write_bytes(b"base")
            binary = Path(tmp) / "bzr"
            binary.touch()
            self.run_case(fixture, entry, binary, fault)

    def write(self, args, target):
        self.assertEqual(target, ["4"])
        self.assertEqual(args[:2], ["bug", "update"])
        self.actions.append(args[2])
        if self.fault != "ignored":
            granted = args[2] == "--flag=review+" and self.fault != "deleted"
            self.review = [dict(name="review", status="+", setter=OTHER)] if granted else []
        if self.fault == "lost notes":
            self.feedback = []

    def bug(self, *_):
        flags = list(self.review)
        if self.actions[-1] != "--flag=reviewX" or self.fault != "lost signoff":
            flags.append(SIGNOFF)
        return dict(id=4, flags=flags)

    def attachments(self, _):
        final = self.actions.count("restore") == 2
        private = final and self.fault == "private"
        flags = {} if final and self.fault == "malformed" else self.feedback
        return [dict(id=8, bug_id=4, is_private=private, flags=flags)]

    def checkpoint(self, *args, **kwargs):
        if "port" in args:
            wrong = self.fault == "port" and "restore" in self.actions
            return "127.0.0.1:1" if wrong else "127.0.0.1:2"
        action = args[3]
        self.actions.append(action)
        self.assertEqual(args[4], "restrict-blocker")
        if self.fault == action or (action == "restore" and self.fault == "both"):
            raise RuntimeError("unavailable")
        if action == "restore":
            self.review = [PENDING]
            self.feedback = [NOTES] if self.fault == "dirty" else []
            if self.fault == "journal":
                self.entry.write_bytes(b"changed")

    def answers(self, i):
        changed = dict(REVIEW, modification_date=EARLY.replace("01Z", "02Z"))
        next_review = changed if self.fault == "drift" else REVIEW
        answers = (
            replies()[i] + replies(False)[i] + replies(review=next_review)[i] + replies(False)[i]
        )
        if self.fault in ("queue", "both"):
            answers[2] = b"{}"
        if self.fault == "time":
            drift = dict(FEEDBACK, modification_date="2026-12-01T02:00:06Z")
            answers[-3:] = replies(False, feedback=drift)[i]
        if self.fault == "retained":
            answers[-1] = replies()[i][2]
        before = [wire(OPEN)] if i == 0 else [wire(DENIAL), wire(CLEAR)]
        return before + answers

    def run_case(self, fixture, entry, binary, fault):
        self.fault, self.entry = fault, entry
        self.actions = []
        self.feedback = []
        self.review = [PENDING]
        external = Mock()
        external.Reference.side_effect = lambda _, role: role
        member, nonmember = Mock(), Mock()
        clients = {"member": member, "nonmember": nonmember}
        external.ReplayContext.return_value.client.side_effect = clients.__getitem__
        reader = external.ServerReader.return_value

        def request(*_):
            self.feedback = [NOTES]

        external.TriageLive.return_value.check_attachment.side_effect = request
        nonmember.write.side_effect = self.write
        reader.bug.side_effect = self.bug
        reader.attachments.side_effect = self.attachments
        for i, client in enumerate((member, nonmember)):
            client.read_bytes.side_effect = self.answers(i)
        modules = {
            "tests.triage_live": external,
            "bzr_live.scenario": Mock(),
            "bzr_live.demo": Mock(),
        }
        with (
            patch.dict(sys.modules, modules),
            patch.dict(os.environ, BZ_PORT="2", BZR_LIVE_BZR="launcher"),
            patch("release_checks.run", side_effect=self.checkpoint),
            patch("subprocess.run", return_value=Mock(stdout=wire(UNPROVEN))),
            redirect_stdout(io.StringIO()),
            patch.object(Path, "cwd", return_value=fixture),
            redirect_stderr(io.StringIO()),
        ):
            if fault:
                with self.assertRaises(RuntimeError) as error:
                    flag_queues.check_writes(binary, IDS, flag_queues)
                if fault in ("private", "malformed"):
                    self.assertEqual(str(error.exception), "rollback")
                if fault in ("both", "queue"):
                    suffix = " and rollback" if fault == "both" else ""
                    self.assertEqual(str(error.exception), "pending queues" + suffix)
            else:
                flag_queues.check_writes(binary, IDS, flag_queues)
        if fault == "save":
            self.assertEqual(self.actions, ["save"])
        else:
            self.assertEqual(self.actions[-1], "restore")
        if not fault:
            self.assertEqual(
                self.actions, ["save", "--flag=review+", "restore", "--flag=reviewX", "restore"]
            )

    def test_transitions(self):
        for fault in (
            "",
            "ignored",
            "deleted",
            "lost notes",
            "lost signoff",
            "retained",
            "time",
            "drift",
            "save",
            "restore",
            "dirty",
            "private",
            "malformed",
            "port",
            "journal",
            "queue",
            "both",
        ):
            with self.subTest(fault=fault):
                self.attempt(fault)


class AdmissionTest(unittest.TestCase):
    def test_gate(self):
        for supplied in (True, False):
            for fault in (
                "",
                "missing",
                "repeat",
                "missing visibility",
                "repeat visibility",
                "bad visibility",
                "version",
                "pin",
                "boundary",
                "skip",
                "failed",
                "clean",
                "cancel",
                "swap",
            ):
                with (
                    self.subTest(supplied=supplied, fault=fault),
                    tempfile.TemporaryDirectory() as tmp,
                ):
                    self.attempt(Path(tmp), supplied, fault)

    def probe(self, args, env):
        self.actions.append("probe")
        self.assertEqual(env["TRIAGE_BINARY"], str(self.binary))
        self.assertEqual(env["BZR_LIVE_BZR"], str(triage.LAUNCHER))
        self.assertEqual(Path(args[-1]).name, "flag_queues.py")
        marker = "checked flag queues and rollback"
        visibility = "checked blocker visibility"
        lines = [live.PIN, self.version, triage.ACCEPT, marker, visibility]
        if self.fault == "repeat visibility":
            lines.append(visibility)
        labels = ["pin", "version", "boundary", "missing", "missing visibility"]
        if self.fault in labels:
            lines[labels.index(self.fault)] = "wrong"
        if self.fault == "repeat":
            lines.append(marker)
        if self.fault == "swap":
            self.binary.write_bytes(b"swap")
        err = b"private\nOK (skipped)" if self.fault == "skip" else b"private\nOK"
        if self.fault == "failed":
            err = b"private\nRuntimeError: clear queues and rollback\n"
        if self.fault == "bad visibility":
            err = b"private\nRuntimeError: blocker visibility\n"
        code = int(self.fault in ("failed", "bad visibility"))
        return subprocess.CompletedProcess(args, code, "\n".join(lines).encode(), err)

    def make(self, goal, cwd):
        self.actions.append(goal)
        if goal == "init":
            (cwd / ".env").touch()
        if goal == "up":
            if self.fault == "cancel":
                self.cancel()
            return "Bugzilla is ready on the configured loopback URL."
        if goal == "clean" and self.fault != "clean":
            (cwd / ".env").unlink()
        return ""

    def command(self, args, *, cwd, env, **kwargs):
        first, arg = args[:2]
        if first == "uv" and arg == "run":
            return self.probe(args, env)
        text = ""
        if first == "git":
            text = "a" * (8 if "--short=8" in args else 40)
        elif arg == "--version":
            text = self.version
        elif first == "make":
            text = self.make(arg, cwd)
        elif arg == "compose":
            text = "127.0.0.1:" + env["BZ_PORT"]
        elif arg == "context":
            text = "unix:///local"
        return subprocess.CompletedProcess(args, 0, text.encode(), b"private")

    def attempt(self, root, supplied, fault):
        binary = root / "bzr"
        binary.write_bytes(b"selected")
        self.binary = binary
        self.fault = fault
        package = (live.ROOT / "Cargo.toml").read_text()
        self.version = (
            "bzr " + re.findall(r'^version = "([^"]+)"', package, re.M)[0] + " (aaaaaaaa)"
        )
        self.actions = []
        # Running live_test.py as a script gives it a different signal flag from the import.
        script = runpy.run_path(live.__file__) if supplied and fault == "cancel" else None
        self.cancel = script["cancel"] if script else live.cancel

        def replay(fixture, env, candidate):
            self.assertEqual(candidate[0], binary)
            self.assertEqual(env["BZR_LIVE_BZR"], str(binary))
            self.assertEqual(fixture.parent, root)
            self.actions.append("canonical")

        output = io.StringIO()
        with (
            patch.dict(os.environ, {"BZR_LIVE_BZR": str(binary)} if supplied else {}, clear=True),
            patch.dict(os.environ, PATH="/bin"),
            patch.object(live, "CANCELLED", False),
            patch.object(live, "install_candidate", return_value=binary) as build,
            patch.object(live, "checkout", lambda fixture, env: fixture.mkdir()),
            patch.object(live, "check_project", return_value="project"),
            patch.object(live, "walkthrough", replay),
            patch("subprocess.run", self.command),
            redirect_stdout(output),
            redirect_stderr(output),
        ):
            if fault:
                with self.assertRaises(RuntimeError):
                    if script:
                        script["live"](root, canonical=True)
                    else:
                        live.live(root, canonical=True)
            else:
                live.live(root, canonical=True)
        self.assertEqual(build.call_count, int(not supplied))
        self.assertEqual(self.actions[-1], "clean")
        self.assertEqual("probe" in self.actions, fault != "cancel")
        self.assertEqual("canonical" in self.actions, not fault)
        self.assertEqual("flag queues passed and restored" in output.getvalue(), not fault)
        self.assertEqual("blocker visibility passed" in output.getvalue(), not fault)
        if fault == "bad visibility":
            self.assertIn("FAILED triage: blocker visibility", output.getvalue())
        if fault == "failed":
            self.assertIn("clear queues and rollback", output.getvalue())
        self.assertNotIn("private", output.getvalue())


if __name__ == "__main__":
    unittest.main()

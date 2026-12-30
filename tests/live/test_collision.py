"""Offline controls for the two-actor collision and rollback."""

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

import collision
import focused
import live_test as live

EVENT = "active-triage-closed"
DEV = "priya-raman@harborline.test"
TRIAGER = "devon-pryce@harborline.test"
ACTORS = {"triage": TRIAGER, "edit": DEV}
OLD, NEW = "2026-12-27T00:00:00Z", "2026-12-27T00:00:02Z"


class CollisionTest(unittest.TestCase):
    def test_selection(self):
        args = ["--fixture", "/demo", "--check", "collision", "--checkpoint", EVENT]
        with redirect_stderr(io.StringIO()):
            for invalid in (
                args,
                args[:-1] + ["intake-closed", "--replace"],
                args[:3] + ["intake-update", "--checkpoint", EVENT, "--replace"],
            ):
                with self.assertRaises(SystemExit):
                    focused.options(invalid)
        self.assertEqual(focused.options(args + ["--replace"]).checkpoint, EVENT)

    def test_canonical_marker(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / "bzr"
            binary.touch()
            sha = "a" * 64
            answers = [sha, ""]
            for event in ("intake-closed", EVENT):
                answers += [
                    "",
                    f"verify: 998 checks, 0 divergences, 0 unverifiable\n"
                    f"acceptance passed: canonical {event} {sha}",
                    "checked",
                ]
            with (
                patch("live_test.run", side_effect=answers),
                redirect_stderr(io.StringIO()),
                redirect_stdout(io.StringIO()),
            ):
                with self.assertRaisesRegex(RuntimeError, "collision"):
                    live.walkthrough(root, {"BZ_PORT": "8081"}, (binary, "", live.digest(binary)))

    def test_refusals(self):
        self.probe("")
        for fault in (
            "time",
            "history",
            "actor",
            "exit",
            "peer",
            "comment",
            "rollback",
            "both",
            "private",
            "truncated",
            "attempted",
            "wrong batch exit",
            "single write",
            "dirty",
        ):
            with self.subTest(fault=fault):
                self.probe(fault)

    def probe(self, fault):
        self.cart = dict(
            id=3, summary="Old", last_change_time=OLD, assigned_to=DEV, status="IN_PROGRESS"
        )
        self.peer = dict(id=4, summary="Report", last_change_time="2026-12-26T00:00:00Z")
        self.guards = []
        self.fault = fault
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            journal = root / "state/journal/canonical"
            journal.mkdir(parents=True)
            entry = journal / "record"
            entry.write_bytes(b"base")

            self.reset()

            def restore():
                if fault != "dirty":
                    self.reset()
                if fault in ("rollback", "both"):
                    entry.write_bytes(b"changed")

            binary = root / "binary"
            binary.touch()
            candidate = (binary, "", live.digest(binary))
            canonical = SimpleNamespace(CART="cart", REPORT="report")
            provision = Mock()
            keys = {email.split("@")[0]: key for key, email in ACTORS.items()}
            provision.KeyStore.return_value.actor_key.side_effect = keys.get
            modules = {
                "bzr_live.provision": provision,
                "bzr_live.verify": SimpleNamespace(canonical=canonical),
            }
            rollback = Mock(side_effect=restore)
            args = (candidate, root, {"BZ_PORT": "8081"}, {"cart": 3, "report": 4}, rollback)
            with (
                patch.dict(sys.modules, modules),
                patch("time.sleep"),
                patch("subprocess.run", side_effect=self.command),
            ):
                if fault:
                    with self.assertRaises(RuntimeError) as raised:
                        collision.exercise(*args)
                    if fault == "time":
                        self.assertEqual(self.guards, [])
                    if fault == "single write":
                        self.assertEqual(self.guards, [14])
                else:
                    collision.exercise(*args)
                    self.assertEqual(self.guards, [14, 11])
            rollback.assert_called_once_with()
            if fault == "both":
                stderr = f"private\n{raised.exception}\nsecret".encode()
                result = subprocess.CompletedProcess([], 1, b"", stderr)
                with patch("subprocess.run", return_value=result):
                    with self.assertRaisesRegex(RuntimeError, "^collision single and rollback$"):
                        live.run("uv", probe=True)

    def reset(self):
        self.views = {3: self.cart.copy(), 4: self.peer.copy()}
        self.history = []
        self.comments = []

    def read(self, args, actor):
        if args[-1] == "whoami":
            return {"name": actor, "auth_mode": "api_key"}
        number = int(args[-1])
        if "history" in args:
            return self.history if number == 3 else []
        if "list" in args:
            return self.comments if number == 3 else []
        return self.views[number]

    def assert_actor(self, args, env):
        actor = ACTORS[env["ACTOR_KEY"]]
        self.assertEqual(args[args.index("--server-email") + 1], actor)
        if args[-1] != "whoami":
            self.assertEqual(actor, DEV if "--comment" in args else TRIAGER)
        return actor

    def command(self, args, *, env, input=None, **kwargs):
        def response(value, code=0):
            truncated = self.fault == "truncated" and self.history and "history" in args
            raw = json.dumps({"data": value, "meta": {"truncated": bool(truncated)}}).encode()
            return subprocess.CompletedProcess(args, code, raw, b"")

        actor = self.assert_actor(args, env)
        if "update" not in args:
            return response(self.read(args, actor))
        if actor == DEV:
            self.edit(args)
            return response({})
        field = dict(who=DEV, when=NEW, field="summary", removed="Old", added=collision.SUMMARY)
        note = dict(who=DEV, when=NEW, id=7)
        evidence = dict(
            fields=dict(status="available", entries=[field]),
            comments=dict(status="available", entries=[note]),
        )
        if input:
            self.guards.append(11)
            items = json.loads(input)
            guards = [(item["id"], item["expect_unchanged_since"]) for item in items]
            self.assertEqual(guards, [(4, self.peer["last_change_time"]), (3, OLD)])
            self.assertNotEqual(items[0]["summary"], self.peer["summary"])
            self.assertNotEqual(items[1]["summary"], collision.SUMMARY)
            if self.fault == "peer":
                self.views[4]["summary"] = items[0]["summary"]
            if self.fault == "comment":
                note["who"] = actor
            row = dict(id=3, error_type="collision", exit_code=14, evidence=evidence)
            result = dict(failed=[row], succeeded=[])
            if self.fault == "attempted":
                result["updates"] = [{"id": 4}]
            return response(result, 14 if self.fault == "wrong batch exit" else 11)
        return self.single(args, actor, evidence)

    def single(self, args, actor, evidence):
        self.guards.append(14)
        self.assertEqual(args[args.index("--expect-unchanged-since") + 1], OLD)
        if self.fault in ("actor", "both"):
            evidence["fields"]["entries"][0]["who"] = actor
        if self.fault == "single write":
            self.views[3]["summary"] = "Stale"
        error = dict(
            type="collision", bug_id=3, if_match_token=OLD, last_change_time=NEW, evidence=evidence
        )
        code = 1 if self.fault == "exit" else 14
        stderr = b"WARN HTTP\n" + json.dumps({"error": error}).encode() + b"\n"
        return subprocess.CompletedProcess(args, code, b"", stderr)

    def edit(self, args):
        summary = args[args.index("--summary") + 1]
        text = args[args.index("--comment") + 1]
        self.views[3].update(summary=summary, last_change_time=OLD if self.fault == "time" else NEW)
        if self.fault != "history":
            self.history.append(
                dict(who=DEV, when=NEW, field="summary", old_value="Old", new_value=summary)
            )
        self.comments.append(
            dict(
                id=7,
                creator=DEV,
                creation_time=NEW,
                text=text,
                bug_id=3,
                is_private=self.fault == "private",
            )
        )


if __name__ == "__main__":
    unittest.main()

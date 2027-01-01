"""Offline controls for the local restore lifecycle."""

import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import MagicMock, Mock, patch

import focused


class FocusedTest(unittest.TestCase):
    def test_selection(self):
        args = ["--fixture", "/demo", "--check", "intake-search", "--checkpoint", "intake-closed"]
        with redirect_stderr(io.StringIO()) as errors:
            for bad in (
                args,
                args + ["--rep"],
                args + ["--fixture", "/other", "--replace"],
                args + ["--check", "intake-update", "--replace"],
                args[:-1] + ["other", "--replace"],
            ):
                with self.assertRaises(SystemExit):
                    focused.options(bad)
        self.assertNotIn("other", errors.getvalue())
        self.assertIn("prepare", errors.getvalue())
        self.assertEqual(focused.options(args + ["--replace"]).fixture, Path("/demo"))

    def assert_refused(self, fixture, remedy):
        args = [
            "--fixture",
            str(fixture),
            "--check",
            "intake-search",
            "--checkpoint",
            "intake-closed",
            "--replace",
        ]
        with (
            redirect_stdout(io.StringIO()) as output,
            redirect_stderr(io.StringIO()) as errors,
            patch("focused.live.build") as build,
            patch("focused.prepare") as prepare,
            patch("focused.run") as command,
        ):
            self.assertEqual(focused.main(args), 1)
        build.assert_not_called()
        prepare.assert_not_called()
        command.assert_not_called()
        self.assertEqual(errors.getvalue(), remedy + "\n")
        self.assertRegex(
            output.getvalue(),
            r"\Afocused check=intake-search boundary=intake-closed\nduration=\d+\.\d{2}s\n\Z",
        )

    def test_fixture_path_refusal(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            alias = root / "private-alias"
            alias.symlink_to(root, target_is_directory=True)
            missing = root / "missing"
            for fixture in (".", "missing-relative", root / "..", alias, missing):
                with self.subTest(fixture=fixture):
                    self.assert_refused(
                        fixture,
                        "Invalid checkout path. "
                        "Set --fixture to the absolute physical checkout root.",
                    )

    def test_busy_checkout_refusal(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            with focused.exclusive(root):
                self.assert_refused(
                    root, "Checkout lock busy. Wait for the other writer to finish and retry."
                )

    def test_checkout(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve() / "demo"
            store = root.with_name("demo-checkpoints")
            store.mkdir(0o700)
            (root / "state").mkdir(0o700, parents=True)
            for revision, dirty, mode, reason in (
                ("old", "", 0o700, "wrong fixture revision"),
                (focused.live.PIN, "? secret", 0o700, "dirty fixture"),
                (focused.live.PIN, "", 0o755, "need owner-only store and state"),
            ):
                store.chmod(mode)
                output = io.StringIO()
                with (
                    patch("focused.run", side_effect=[str(root), revision, dirty]),
                    redirect_stderr(output),
                    self.assertRaises(RuntimeError),
                    focused.stage("checkout"),
                ):
                    focused.check_checkout(root, {})
                self.assertEqual(output.getvalue(), f"FAILED checkout ({reason})\n")

    def test_search(self):
        row = {"id": 3, "status": "NEW"}
        for rows, reason in (
            ([], "wrong report"),
            ([{"id": 4}], "wrong report"),
            ([row], "wrong status"),
            ([row, row], "invalid or duplicate ID"),
        ):
            reply = {"data": rows, "meta": {"truncated": False}}
            output = io.StringIO()
            with redirect_stderr(output), self.assertRaises(RuntimeError):
                focused.exercise("intake-search", Mock(return_value=Mock(return_value=reply)), 3)
            self.assertIn("FAILED search (" + reason + ")", output.getvalue())

    def test_restore(self):
        self.assertEqual(self.probe("intake-search"), ["restore", "search", "view"])
        start = ["restore", "search", "view"]
        self.assertEqual(self.probe("intake-update"), start + ["update", "view"] + start)

    def test_rollback(self):
        for failure in ("update", "readback", "cancel"):
            with self.subTest(failure=failure):
                self.assertEqual(
                    self.probe("intake-update", failure)[-3:], ["restore", "search", "view"]
                )

    def test_private_diagnostics(self):
        for failure in ("search", "milestone", "cleanup", "both"):
            with self.subTest(failure=failure):
                self.probe("intake-update", failure)

    def probe(self, check, failure=None):
        calls = []

        def read(command, *args):
            calls.append(command)
            if command == "search":
                if failure == "search" or (failure == "both" and "update" in calls):
                    return {"secret": "bad"}
                return {"data": [{"id": 3, "status": "CONFIRMED"}], "meta": {"truncated": False}}
            if command == "update":
                if failure in ("update", "both"):
                    raise ValueError("secret")
                if failure == "cancel":
                    focused.live.cancel()
                return {"data": []}
            self.assertEqual(command, "view")
            changed = calls[-2] == "update"
            milestone = "store-m-4-0" if changed else "---"
            if failure == ("readback" if changed else "milestone"):
                milestone = "secret"
            return {"data": {"id": 3, "target_milestone": milestone}}

        def restore():
            calls.append("restore")
            if failure == "cleanup" and "update" in calls:
                raise RuntimeError("secret")
            return read

        output = io.StringIO()
        with (
            patch.object(focused.live, "CANCELLED", False),
            redirect_stderr(output),
            redirect_stdout(output),
        ):
            if failure:
                with self.assertRaises((KeyError, ValueError, RuntimeError)):
                    focused.exercise(check, restore, 3)
                labels = {"both": ["update", "cleanup"], "cancel": ["readback"]}
                for label in labels.get(failure, [failure]):
                    self.assertIn("FAILED " + label, output.getvalue())
                self.assertNotIn("secret", output.getvalue())
            else:
                focused.exercise(check, restore, 3)
                self.assertIn("baseline id=3 status=CONFIRMED milestone=---", output.getvalue())
        return calls

    def test_archive_rejected_before_restore(self):
        checkpoint = MagicMock()
        canonical = Mock()
        canonical.resolve.side_effect = ValueError("wrong journal")
        modules = {
            "bzr_live": SimpleNamespace(checkpoint=checkpoint, demo=MagicMock()),
            "bzr_live.provision": Mock(),
            "bzr_live.scenario": MagicMock(),
            "bzr_live.verify": SimpleNamespace(canonical=canonical),
            "payments": Mock(),
        }
        root = Path("/demo")
        with (
            patch.dict(sys.modules, modules),
            patch("subprocess.run") as command,
            redirect_stdout(io.StringIO()),
            redirect_stderr(io.StringIO()),
        ):
            with self.assertRaisesRegex(ValueError, "wrong journal"):
                focused.prepare(root, root, root, (root, "", ""), {})
            checkpoint.validate_bundle.assert_called_once()
            command.assert_not_called()


if __name__ == "__main__":
    unittest.main()

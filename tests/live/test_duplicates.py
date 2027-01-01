"""Offline controls for the reviewed photo duplicate at active triage."""

import io
import json
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import Mock, patch

import focused
import live_test as live
import release_checks

SOURCE = "reviews-my-review-photo-is-sideways"
ORIGINAL = "reviews-photo-upload-rotates-portrait-pi"
PHOTO = dict(
    id=42,
    summary="Photo upload rotates portrait pictures sideways",
    status="RESOLVED",
    resolution="FIXED",
)
PEER = dict(id=12, summary="Review photo upload", status="NEW", resolution="")
ABSENT = dict(
    type="unsupported_server_capability",
    exit_code=15,
    capability="Bug.possible_duplicates",
    capability_status="absent",
)


def success(data, **extra):
    return subprocess.CompletedProcess([], 0, json.dumps(dict(data=data, **extra)).encode(), b"")


class DuplicateTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.fixture = Path(temp.name)
        binary = self.fixture / "candidate"
        binary.touch()
        self.candidate = (binary, "", live.digest(binary))
        self.ids = {SOURCE: 3, ORIGINAL: 42}
        self.replies = [
            success(dict(name="rosa-marin@harborline.test", auth_mode="api_key")),
            success([PEER, PHOTO]),
            success([PHOTO, dict(PEER, id=98)]),
            success([]),
        ]

    def probe(self, index=0, answer=None):
        replies = self.replies.copy()
        if answer is not None:
            replies[index] = answer
        with (
            patch.dict(sys.modules, {"bzr_live.provision": Mock()}),
            patch("subprocess.run", side_effect=replies) as run,
        ):
            result = release_checks.duplicates(
                self.candidate, self.fixture, {"BZ_PORT": "8201"}, self.ids
            )
        self.assertEqual(result, "duplicates")
        commands = [call.args[0] for call in run.call_args_list]
        self.assertEqual([cmd[0] for cmd in commands], [self.candidate[0]] * 4)
        self.assertEqual(commands[0][-1], "whoami")
        self.assertEqual(
            [cmd[-4:] for cmd in commands[1:]],
            [
                ["bug", "possible-duplicates", "--summary", "My review photo is sideways"],
                ["bug", "possible-duplicates", "--id", "3"],
                ["bug", "possible-duplicates", "--summary", "bzrnomatchphotocontrol"],
            ],
        )

    def test_pair_and_control(self):
        self.probe()
        for index in (1, 2):
            for rows in (
                [PEER],
                [],
                [PHOTO, dict(PEER, id=3)],
                [PHOTO, PHOTO],
                [PHOTO, dict(PEER, id=True)],
                [PHOTO, {"id": 12}],
                [PHOTO, dict(PEER, summary="")],
                [PHOTO, dict(PEER, status=None)],
                [PHOTO, dict(PEER, resolution=False)],
                [dict(PHOTO, id=43)],
                [dict(PHOTO, summary="unrelated")],
                [dict(PHOTO, status="CONFIRMED")],
                [dict(PHOTO, resolution="")],
            ):
                with (
                    self.subTest(index=index, rows=rows),
                    self.assertRaisesRegex(RuntimeError, "duplicates"),
                ):
                    self.probe(index, success(rows))

    def test_bad_baselines(self):
        for index, reply in (
            (0, success(dict(name="other", auth_mode="api_key"))),
            (1, success([PHOTO], meta=dict(truncated=True))),
            (3, success([PEER])),
        ):
            with self.subTest(index=index), self.assertRaises(RuntimeError):
                self.probe(index, reply)
        for source in (42, False, 0):
            self.ids[SOURCE] = source
            with self.assertRaises(RuntimeError):
                self.probe()
        self.ids[SOURCE] = 3
        self.candidate[0].write_bytes(b"changed")
        with self.assertRaisesRegex(RuntimeError, "candidate changed"):
            self.probe()

    def test_unsupported(self):
        for index, error, reason in (
            (1, ABSENT, "duplicates unsupported"),
            (2, dict(ABSENT, capability="Bug.get"), "duplicates unsupported"),
            (3, ABSENT, "duplicates unsupported"),
            (1, dict(ABSENT, capability="Bug.get"), "invalid duplicate error"),
            (1, dict(ABSENT, type="other"), "invalid duplicate error"),
            (1, dict(ABSENT, exit_code=5), "invalid duplicate error"),
            (1, dict(ABSENT, capability_status="failed"), "invalid duplicate error"),
        ):
            stderr = b"private\n" + json.dumps(dict(error=error)).encode() + b"\n"
            with self.subTest(error=error), self.assertRaisesRegex(RuntimeError, f"^{reason}$"):
                self.probe(index, subprocess.CompletedProcess([], 15, b"", stderr))
        valid = json.dumps(dict(error=ABSENT)).encode()
        conflict = json.dumps(dict(data=[], error=ABSENT)).encode()
        for stdout, stderr in (
            (b"", b"private"),
            (b"", valid + b"\nprivate"),
            (b"[]", valid),
            (b"", conflict),
        ):
            with self.assertRaisesRegex(RuntimeError, "^invalid duplicate error$"):
                self.probe(1, subprocess.CompletedProcess([], 15, stdout, stderr))
        with self.assertRaisesRegex(RuntimeError, "^wrong exit$"):
            self.probe(1, subprocess.CompletedProcess([], 5, b"", valid))

    def test_conflicting_evidence(self):
        empty = success([])
        for diagnostic in (b"first-use message\n", b'{"message":"trace"}\n'):
            empty.stderr = diagnostic
            self.probe(3, empty)
        empty.stderr += json.dumps(dict(error=ABSENT)).encode() + b"\n"
        for reply in (success([], error=ABSENT), empty):
            with (
                self.subTest(reply=reply),
                self.assertRaisesRegex(RuntimeError, "invalid duplicate"),
            ):
                self.probe(3, reply)

    def test_safe_diagnostic(self):
        for label in ("duplicates unsupported", "duplicates summary", "duplicates id"):
            stderr = f"private\nhistory\n{label}\n".encode()
            result = subprocess.CompletedProcess([], 1, b"", stderr)
            with patch("subprocess.run", return_value=result):
                with self.assertRaisesRegex(RuntimeError, f"^{label}$"):
                    live.run("uv", probe=True)
            with redirect_stderr(io.StringIO()) as log, self.assertRaises(RuntimeError):
                with focused.stage("duplicates"):
                    raise RuntimeError(label)
            self.assertEqual(log.getvalue(), f"FAILED duplicates ({label})\n")


if __name__ == "__main__":
    unittest.main()

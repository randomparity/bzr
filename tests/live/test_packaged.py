import hashlib
import io
import os
import tarfile
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import MagicMock, patch

import packaged


class PackageTest(unittest.TestCase):
    def setUp(self):
        capture = redirect_stdout(io.StringIO())
        capture.__enter__()
        self.addCleanup(capture.__exit__, None, None, None)
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "output"
        self.sha = "a" * 40
        env = patch.dict(os.environ, GITHUB_SHA=self.sha, GITHUB_OUTPUT=str(self.output))
        env.start()
        self.addCleanup(env.stop)
        self.data = b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0"
        self.data += b"/lib64/ld-linux-x86-64.so.2\0"
        self.archive = self.root / "bzr-v1.0.0-x86_64-unknown-linux-gnu.tar.gz"

    def pack(self, count=1, kind=tarfile.REGTYPE, alias=False, *, mode=0o755):
        with tarfile.open(self.archive, "w:gz") as package:
            for _ in range(count):
                info = tarfile.TarInfo(self.archive.name[:-7] + "/bzr")
                info.size = len(self.data)
                info.mode = mode
                info.type = kind
                package.addfile(info, io.BytesIO(self.data))
            if alias:
                second = tarfile.TarInfo("./" + self.archive.name[:-7] + "/bzr")
                second.size = 5
                package.addfile(second, io.BytesIO(b"other"))

    def test_member(self):
        for count, kind in (
            (0, tarfile.REGTYPE),
            (2, tarfile.REGTYPE),
            (1, tarfile.SYMTYPE),
        ):
            self.pack(count, kind)
            with self.assertRaises(RuntimeError):
                packaged.extract(self.archive, self.root / "bzr")
        self.pack(alias=True)
        with self.assertRaises(RuntimeError):
            packaged.extract(self.archive, self.root / "bzr")
        self.data = b"wrong target"
        self.pack()
        with self.assertRaises(RuntimeError):
            packaged.extract(self.archive, self.root / "bzr")

    def test_wrong_machine(self):
        self.data = self.data[:18] + b"\xb7\0" + self.data[20:]
        self.pack()
        with self.assertRaisesRegex(RuntimeError, "^wrong ELF target$"):
            packaged.extract(self.archive, self.root / "bzr")

    def test_non_executable_member(self):
        self.pack(mode=0o644)
        with self.assertRaisesRegex(RuntimeError, "^expected regular executable$"):
            packaged.extract(self.archive, self.root / "bzr")

    def test_invalid_tag(self):
        with (
            patch.dict(os.environ, GITHUB_REF_NAME="v../1"),
            self.assertRaisesRegex(RuntimeError, "^invalid tag$"),
        ):
            packaged.gate("replay", self.root)

    def test_missing_archive(self):
        with (
            patch.dict(os.environ, GITHUB_REF_NAME="v1.0.0"),
            self.assertRaisesRegex(RuntimeError, "^missing tagged archive$"),
        ):
            packaged.gate("replay", self.root)

    def test_missing_loader(self):
        self.data = self.data[:20]
        self.pack()
        with self.assertRaises(RuntimeError):
            packaged.extract(self.archive, self.root / "bzr")

    def test_replay(self):
        def runner(command, *, env, **kwargs):
            self.assertEqual(command, ["make", "live-canonical"])
            binary = Path(env["BZR_LIVE_BZR"])
            self.assertTrue(binary.is_absolute() and os.access(binary, os.X_OK))
            self.assertEqual(binary.read_bytes(), self.data)
            process = MagicMock()
            process.__enter__.return_value = process
            process.wait.return_value = code
            process.stdout = io.StringIO(result)
            return process

        for tag in ("v1.0.0", "v1.0.0-rc1"):
            self.archive = self.root / f"bzr-{tag}-x86_64-unknown-linux-gnu.tar.gz"
            os.environ["GITHUB_REF_NAME"] = tag
            self.pack()
            with (
                patch("subprocess.Popen", side_effect=runner),
                patch("subprocess.check_output", return_value=self.sha),
            ):
                with (
                    patch.dict(os.environ, GITHUB_SHA="b" * 40),
                    self.assertRaises(RuntimeError),
                ):
                    packaged.gate("replay", self.root)
                sha = hashlib.sha256(self.data).hexdigest()
                queues = "flag queues passed and restored\n"
                seen = "blocker visibility passed\n"
                walked = "blocker traversal passed\n"
                dependencies = "installed dependencies passed\n"
                readiness = "installed readiness passed\n"
                baseline = "installed reporting baseline passed\n"
                comparison = "installed reporting comparison passed\n"
                good = (
                    f"bzr {tag[1:]} (aaaaaaaa) sha256={sha}\n"
                    f"{queues}{seen}{walked}{dependencies}{baseline}{readiness}{comparison}"
                    "live-canonical passed\n"
                )
                for code, result in (
                    (0, ""),
                    (0, good.replace(baseline, "")),
                    (0, good.replace(baseline, baseline * 2)),
                    (0, good.replace(comparison, "")),
                    (0, good.replace(comparison, comparison * 2)),
                    (0, good.replace(dependencies, "")),
                    (0, good.replace(dependencies, dependencies * 2)),
                    (0, good.replace(readiness, "")),
                    (0, good.replace(readiness, readiness * 2)),
                    (0, good.replace(seen, "")),
                    (0, good.replace(walked, "")),
                    (0, good.replace(seen, seen * 2)),
                    (0, good.replace(walked, walked * 2)),
                    (0, good.replace(queues, "")),
                    (0, good.replace(queues, queues * 2)),
                    (0, good.replace("canonical", "test")),
                    (0, good.replace(sha, "b" * 64)),
                    (0, good.replace(tag[1:], "1.1.0")),
                    (1, good),
                    (-15, good),
                ):
                    with self.assertRaises(RuntimeError):
                        packaged.gate("replay", self.root)
                    self.assertFalse(self.output.exists())
                code, result = 0, good
                packaged.gate("replay", self.root)
            digest = self.output.read_text().strip().removeprefix("sha256=")
            self.output.unlink()
            for wrong in ("", "bad", "a" * 64):
                with (
                    patch.dict(os.environ, TESTED_SHA256=wrong),
                    self.assertRaises(RuntimeError),
                ):
                    packaged.gate("check", self.root)
            with patch.dict(os.environ, TESTED_SHA256=digest):
                packaged.gate("check", self.root)
                self.archive.write_bytes(b"replacement")
                with self.assertRaises(RuntimeError):
                    packaged.gate("check", self.root)


if __name__ == "__main__":
    unittest.main()

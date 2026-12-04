"""Execution-boundary tests for sidecar comparison selection."""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import comparison_artifacts as artifacts


class SourceStateTests(unittest.TestCase):
    def test_dirty_and_untracked_build_inputs_change_state(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            subprocess.run(["git", "init", "-q", root], check=True)
            source = root / "src"
            source.mkdir()
            file = source / "a.rs"
            file.write_bytes(b"one")
            subprocess.run(["git", "-C", root, "add", "."], check=True)
            initial = artifacts.input_digest(root)
            file.write_bytes(b"two")
            self.assertNotEqual(initial, artifacts.input_digest(root))
            file.write_bytes(b"one")
            extra = source / "odd\nname"
            (root / ".gitignore").write_text("odd*\n")
            extra.write_bytes(b"")
            self.assertNotEqual(initial, artifacts.input_digest(root))
            extra.unlink()
            self.assertEqual(initial, artifacts.input_digest(root))
            file.unlink()
            self.assertNotEqual(initial, artifacts.input_digest(root))

    def test_sidecar_distinguishes_exec_failure_from_program_failure(self):
        with tempfile.TemporaryDirectory() as temporary:
            binary = Path(temporary) / "bzr"
            binary.write_bytes(b"foreign machine code")
            binary.chmod(0o700)
            self.assertEqual(artifacts.local_probe(binary)[0], "incompatible")
            binary.write_text("#!/bin/sh\nexit 126\n")
            with self.assertRaises(subprocess.CalledProcessError):
                artifacts.local_probe(binary)
            binary.unlink()
            with self.assertRaises(FileNotFoundError):
                artifacts.local_probe(binary)


class CargoArtifactTests(unittest.TestCase):
    def test_native_make_recipe_preserves_trusted_override_and_target_argument(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            scripts = root / "tests" / "functional"
            scripts.mkdir(parents=True)
            real_scripts = Path(__file__).resolve().parents[1]
            shutil.copyfile(real_scripts.parents[1] / "Makefile", root / "Makefile")
            shutil.copyfile(
                real_scripts / "compare-executable.sh",
                scripts / "compare-executable.sh",
            )
            setup = scripts / "setup-bugzilla.sh"
            setup.write_text("#!/bin/sh\nexit 0\n")
            setup.chmod(0o700)
            runner = scripts / "run-compare.sh"
            runner.write_text(
                "#!/usr/bin/env python3\nfrom pathlib import Path\nimport os\n"
                "from comparison_artifacts import native_release\n"
                'assert native_release(Path.cwd(), os.environ["TEST_TARGET"]) == Path("/built/bzr")\n'
            )
            runner.chmod(0o700)
            cargo = root / "fake=cargo tool"
            cargo.write_text(
                "#!/usr/bin/env python3\nimport json, os, sys\n"
                'open("observed.json", "w").write(json.dumps([os.environ["SETTING"], '
                'os.environ["PATH"], sys.argv[1:]]))\n'
                'print(json.dumps({"reason": "compiler-artifact", "target": {"name": "bzr"}, '
                '"executable": "/built/bzr"}))\n'
            )
            cargo.chmod(0o700)
            target = str(root / """target $PATH 'quoted'""")
            env = dict(
                os.environ, TEST_TARGET=target, PYTHONPATH=str(real_scripts / "pybz")
            )
            recipe = f'PATH=/prefix:$$PATH SETTING="two words" "{cargo}" "one argument"'
            subprocess.run(
                [
                    "make",
                    "functional-compare",
                    "BZR_COMPARE_BIN=/bin/sh",
                    f"CARGO={recipe}",
                ],
                env=env,
                cwd=root,
                check=True,
                stdout=subprocess.PIPE,
            )
            setting, search_path, args = json.loads(
                (root / "observed.json").read_text()
            )
            self.assertEqual(setting, "two words")
            self.assertEqual(search_path, "/prefix:" + env["PATH"])
            self.assertEqual(args[:2], ["one argument", "build"])
            self.assertEqual(args[-2:], ["--target-dir", target])

            direct = dict(env, CARGO=recipe)
            for inherited in ("BZR_COMPARE_CARGO_RECIPE", "MAKEFLAGS", "MFLAGS"):
                direct.pop(inherited, None)
            with patch.dict(os.environ, direct, clear=True):
                self.assertEqual(artifacts.native_release(root), Path("/built/bzr"))
            _, direct_path, direct_args = json.loads(
                (root / "observed.json").read_text()
            )
            self.assertEqual(direct_path, search_path)
            self.assertEqual(direct_args, args[:-2])


class MatrixEntryTests(unittest.TestCase):
    def test_only_reached_versions_are_reset_and_cleaned(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name in ("run-compare-all.sh", "compare-executable.sh"):
                shutil.copyfile(Path(__file__).resolve().parents[1] / name, root / name)
            lifecycle = root / "setup-bugzilla.sh"
            lifecycle.write_text('#!/bin/sh\necho "$BZR_BZ_VERSION $1" >> "$LOG"\n')
            lifecycle.chmod(0o700)
            (root / "run-compare.sh").write_text(
                'touch "$_matrix_pair_dir/preflight-failed"\nexit 1\n'
            )
            log = root / "log"
            env = dict(os.environ, LOG=str(log), BZR_COMPARE_BIN="absent-bzr-for-1142")
            command = ["bash", root / "run-compare-all.sh"]
            missing = subprocess.run(command, env=env, capture_output=True)
            self.assertNotEqual(missing.returncode, 0)
            self.assertIn(b"not found on PATH", missing.stderr)
            self.assertFalse(log.exists())
            env["BZR_COMPARE_BIN"] = "/bin/bash"
            failed = subprocess.run(command, env=env, capture_output=True)
            self.assertNotEqual(failed.returncode, 0)
            self.assertEqual(log.read_text().splitlines(), ["bz50 reset", "bz50 stop"])

            log.unlink()
            lifecycle.write_text(
                '#!/bin/sh\necho "$BZR_BZ_VERSION $1" >> "$LOG"\n'
                '[ "$BZR_BZ_VERSION $1" != "bz50 reset" ]\n'
            )
            partial = subprocess.run(command, env=env, capture_output=True)
            self.assertNotEqual(partial.returncode, 0)
            self.assertEqual(
                log.read_text().splitlines(),
                [
                    "bz50 reset",
                    "bz52 reset",
                    "bz50 stop",
                    "bz52 stop",
                ],
            )

    def test_single_make_preflights_before_reset(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            scripts = root / "tests" / "functional"
            scripts.mkdir(parents=True)
            real_scripts = Path(__file__).resolve().parents[1]
            shutil.copyfile(real_scripts.parents[1] / "Makefile", root / "Makefile")
            shutil.copyfile(
                real_scripts / "compare-executable.sh",
                scripts / "compare-executable.sh",
            )
            lifecycle = scripts / "setup-bugzilla.sh"
            lifecycle.write_text("#!/bin/sh\ntouch reset-called\n")
            lifecycle.chmod(0o700)
            result = subprocess.run(
                ["make", "functional-compare", "BZR_COMPARE_BIN=missing-1142"],
                cwd=root,
                capture_output=True,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((root / "reset-called").exists())
            self.assertIn(b"not found on PATH", result.stderr)


class SelectionTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.stage = Path(directory.name)
        self.selected = self.stage / "selected"
        self.reference = self.stage / "reference"
        short = (
            subprocess.check_output(
                ["git", "rev-parse", "--short=8", "HEAD"], cwd=Path(__file__).parent
            )
            .decode()
            .strip()
        )
        self.version = f"bzr 1.0 ({short})"
        for path in (self.selected, self.reference):
            path.write_text(f"#!/bin/sh\nprintf '%s\\n' '{self.version}'\n")
            path.chmod(0o700)

        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        self.stack.enter_context(patch.dict(os.environ, BZR_COMPARE_BIN=""))
        self.probe = self.stack.enter_context(patch.object(artifacts, "sidecar_probe"))
        self.native = self.stack.enter_context(
            patch.object(artifacts, "native_release")
        )
        self.linux = self.stack.enter_context(patch.object(artifacts, "linux_release"))
        self.native.return_value = self.reference

    def prepare(self):
        artifacts.prepare("docker", "sidecar", self.stage, self.stage, self.selected)

    def test_compatible_override_is_pinned_across_matrix_without_build(self):
        os.environ["BZR_COMPARE_BIN"] = str(self.selected)
        self.probe.return_value = ["version", self.version]
        self.prepare()
        self.selected.unlink()
        self.prepare()
        self.prepare()
        self.assertEqual(self.probe.call_count, 3)
        self.native.assert_not_called()
        self.linux.assert_not_called()

    def test_incompatible_explicit_mismatch_fails_before_linux_build(self):
        os.environ["BZR_COMPARE_BIN"] = str(self.selected)
        self.reference.write_text(self.reference.read_text() + "# other flags\n")
        self.probe.return_value = ["incompatible", "ENOEXEC"]
        with self.assertRaisesRegex(ValueError, "unset BZR_COMPARE_BIN"):
            self.prepare()
        self.linux.assert_not_called()
        self.assertFalse((self.stage / "ready").exists())

    def test_default_refreshes_and_builds_once(self):
        self.selected.write_text("#!/bin/sh\necho 'bzr 0.1 (stale)'\n")
        good = ["version", self.version]
        self.probe.side_effect = [["incompatible", ""], good, good, good]
        for _ in range(3):
            self.prepare()
        self.assertEqual(self.probe.call_count, 4)
        probed_host = self.probe.call_args_list[0][0][2]
        self.assertFalse(probed_host.samefile(self.stage / "host-bzr"))
        self.native.assert_called_once()
        self.linux.assert_called_once()
        self.assertEqual(artifacts.version_of(self.stage / "host-bzr"), self.version)

    def test_failed_smoke_never_rebuilds_or_publishes(self):
        error = subprocess.CalledProcessError(125, "docker exec")
        for outcome in (error, ["version", "bzr 9 (other)"]):
            with self.subTest(outcome=outcome):
                self.probe.side_effect = [outcome]
                with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                    self.prepare()
                self.assertFalse((self.stage / "ready").exists())
                self.linux.assert_not_called()

    def test_dirty_input_change_blocks_publication(self):
        self.probe.return_value = ["incompatible", ""]
        with patch.object(
            artifacts, "input_digest", side_effect=[b"initial", b"changed"]
        ):
            with self.assertRaisesRegex(ValueError, "checkout changed"):
                self.prepare()
        self.assertFalse((self.stage / "ready").exists())


if __name__ == "__main__":
    unittest.main()

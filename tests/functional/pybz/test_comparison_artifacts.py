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

    def test_release_rule_and_loader_change_input_fingerprint(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            subprocess.run(["git", "init", "-q", root], check=True)
            for name in ("Makefile", "tests/functional/pybz/native-release.mk"):
                file = root / name
                file.parent.mkdir(parents=True, exist_ok=True)
                before = artifacts.input_digest(root)
                file.write_text("release rule")
                self.assertNotEqual(before, artifacts.input_digest(root))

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
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        scripts = self.root / "tests" / "functional"
        (scripts / "pybz").mkdir(parents=True)
        real_scripts = Path(__file__).resolve().parents[1]
        shutil.copyfile(real_scripts.parents[1] / "Makefile", self.root / "Makefile")
        shutil.copyfile(
            real_scripts / "compare-executable.sh", scripts / "compare-executable.sh"
        )
        recipe = Path("pybz/native-release.mk")
        shutil.copyfile(real_scripts / recipe, scripts / recipe)
        for name in ("setup-bugzilla.sh", "pybz/container-tests.sh"):
            (scripts / name).write_text("#!/bin/sh\nexit 0\n")
            (scripts / name).chmod(0o700)
        (scripts / "pybz/test_comparison_artifacts.py").write_text("")
        for name in ("run-compare.sh", "run-compare-all.sh"):
            (scripts / name).write_text(
                "#!/usr/bin/env python3\nimport os\nfrom pathlib import Path\n"
                "from comparison_artifacts import native_release\n"
                'native_release(Path.cwd(), os.environ["TEST_TARGET"])\n'
            )
            (scripts / name).chmod(0o700)
        self.target = self.root / "target $PATH 'quoted'"
        self.target.mkdir()
        self.binary = self.target / "bzr"
        self.binary.touch()
        cargo = self.root / "fake=cargo tool"
        cargo.write_text(
            "#!/usr/bin/env python3\nimport os, sys, json\n"
            'open("observed.json", "w").write(json.dumps([os.getenv("SETTING"), '
            'os.environ["PATH"], sys.argv[1:]]))\n'
            'with open("cargo-env.jsonl", "a") as log:\n'
            '    print(json.dumps([os.getenv("CARGO"), os.getenv("SETTING"), sys.argv[1:]]), file=log)\n'
            'print(json.dumps({"reason": "compiler-artifact", "target": {"name": "bzr"}, '
            '"executable":os.environ["TEST_ARTIFACT"]}))\n'
            'sys.exit(int(os.getenv("TEST_CARGO_EXIT", "0")))\n'
        )
        cargo.chmod(0o700)
        self.recipe = (
            f'PATH=/prefix:$$PATH SETTING="$(PROFILE)" "{cargo}" "one argument"'
        )
        self.env = dict(
            {
                k: v
                for k, v in os.environ.items()
                if not k.startswith("BZR_NATIVE_")
                and k
                not in {
                    "MAKEFLAGS",
                    "MFLAGS",
                    "GNUMAKEFLAGS",
                    "MAKEOVERRIDES",
                    "MAKEFILES",
                    "MAKELEVEL",
                }
            },
            TEST_TARGET=str(self.target),
            TEST_ARTIFACT=str(self.binary),
            PYTHONPATH=str(real_scripts / "pybz"),
            PROFILE="$(NATIVE_GOAL)",
            NATIVE_GOAL="two words for $@",
        )

    def test_release_context_and_literal_paths_on_both_make_entries(self):
        config = [
            f"CARGO={self.recipe} '$(LITERAL)'",
            "LITERAL:=literal $$PATH",
            "MAKEOVERRIDES=",
            "BZR_NATIVE_TARGET=/wrong",
            "MAKEFLAGS=--debug",
        ]
        for goal in ("release", "functional-compare", "functional-compare-all"):
            subprocess.run(
                ["make", goal, "BZR_COMPARE_BIN=/bin/sh", *config],
                cwd=self.root,
                env=self.env,
                check=True,
                stdout=subprocess.PIPE,
            )
            setting, search_path, args = json.loads(
                (self.root / "observed.json").read_text()
            )
            self.assertEqual(setting, "two words for release")
            self.assertEqual(search_path, "/prefix:" + self.env["PATH"])
            self.assertEqual(args[:3], ["one argument", "literal $PATH", "build"])
            if goal != "release":
                self.assertEqual(args[-2:], ["--target-dir", str(self.target)])

    def test_release_only_command_line_cargo_is_lazy_on_both_comparison_entries(self):
        cargo = f"CARGO=$(if $(filter release,$@),{self.recipe},$(error unexpected CARGO in $@))"
        for goal in ("functional-compare", "functional-compare-all"):
            result = subprocess.run(
                ["make", goal, cargo, "BZR_COMPARE_BIN=/bin/sh", "MAKEOVERRIDES="],
                env=self.env,
                cwd=self.root,
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            setting, _, args = json.loads((self.root / "observed.json").read_text())
            self.assertEqual(setting, "two words for release")
            self.assertEqual(args[-2:], ["--target-dir", str(self.target)])

    def test_combined_goals_keep_the_ordinary_release_and_build_environment(self):
        cargo = f"CARGO=$(if $(filter functional-compare%,$@),$(error early CARGO),{self.recipe})"
        log = self.root / "cargo-env.jsonl"

        def run(*goals, explicit=True):
            subprocess.run(
                [
                    "make",
                    *goals,
                    cargo,
                    "BZR_COMPARE_BIN=" + ("/bin/sh" if explicit else ""),
                ],
                env=self.env,
                cwd=self.root,
                check=True,
                capture_output=True,
            )
            values = [json.loads(line) for line in log.read_text().splitlines()]
            log.unlink()
            return values

        ordinary = run("release", "build")
        combined = run("functional-compare", "release", "build")
        self.assertEqual(combined[1:], ordinary)
        reverse = run("build", "release", "functional-compare")
        self.assertEqual(reverse[:-1], list(reversed(ordinary)))

        default = self.root / "target/release/bzr"
        default.parent.mkdir(parents=True)
        default.touch(mode=0o700)
        implicit = run("functional-compare", "release", "build", explicit=False)
        self.assertEqual([implicit[0], implicit[-1]], ordinary)
        self.assertEqual(len(implicit), 3)

    def test_outer_make_preserves_environment_cargo_for_release(self):
        env = dict(self.env, CARGO=self.recipe)
        subprocess.run(
            ["make", "functional-compare", "BZR_COMPARE_BIN=/bin/sh"],
            env=env,
            cwd=self.root,
            check=True,
            capture_output=True,
        )
        setting, _, args = json.loads((self.root / "observed.json").read_text())
        self.assertEqual(setting, "two words for release")
        self.assertEqual(args[-2:], ["--target-dir", str(self.target)])

    def test_zero_make_status_without_new_cargo_report_is_rejected(self):
        env = dict(self.env, CARGO=self.recipe)
        with patch.dict(os.environ, env, clear=True):
            artifacts.native_release(self.root, self.target)
            fake_make = self.root / "make"
            fake_make.write_text("#!/bin/sh\nexit 0\n")
            fake_make.chmod(0o700)
            os.environ["PATH"] = str(self.root) + os.pathsep + env["PATH"]
            with self.assertRaisesRegex(ValueError, "no successful Cargo report"):
                artifacts.native_release(self.root, self.target)

    def test_standalone_debug_output_and_failed_cargo(self):
        env = dict(self.env, CARGO=self.recipe, MAKEFLAGS="--debug -i")
        with patch.dict(os.environ, env, clear=True):
            self.assertEqual(
                artifacts.native_release(self.root, self.target), self.binary.resolve()
            )
            os.environ["TEST_CARGO_EXIT"] = "42"
            with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                artifacts.native_release(self.root, self.target)

    def test_rejects_missing_and_escaping_reference(self):
        outside = self.root / "different"
        outside.touch()
        linked = self.target / "link"
        linked.symlink_to(outside)
        for artifact in (outside, linked, self.target / "missing"):
            env = dict(self.env, CARGO=self.recipe, TEST_ARTIFACT=str(artifact))
            with (
                patch.dict(os.environ, env, clear=True),
                self.assertRaises((ValueError, OSError)),
            ):
                artifacts.native_release(self.root, self.target)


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

    def test_failed_native_acquisition_stops_before_linux_build(self):
        self.probe.return_value = ["incompatible", ""]
        self.native.side_effect = ValueError("native release build failed")
        with self.assertRaisesRegex(ValueError, "native release build failed"):
            self.prepare()
        self.linux.assert_not_called()
        self.assertFalse((self.stage / "ready").exists())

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

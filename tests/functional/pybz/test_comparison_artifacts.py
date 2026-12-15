"""Execution-boundary tests for sidecar comparison selection."""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import comparison_artifacts as artifacts

FAKE_RUNTIME = r"""#!/bin/sh
printf '%s\n' "$*" >> "$LOG"
case "$*" in
  "exec -i side sh -c "*) cat > "$CAPTURE/published" ;;
  "exec -i side python - probe") cat > "$CAPTURE/probe.py"; printf '["version", "v"]' ;;
  "image inspect --format {{.Id}} {{.Os}}/{{.Architecture}} tag")
    [ -f "$CAPTURE/image" ] || exit 1
    cat "$CAPTURE/image" ;;
  "pull --platform linux/arm64 tag") printf 'sha256:pulled linux/arm64\n' > "$CAPTURE/image" ;;
  *) exit 9 ;;
esac
"""


MAKE_CONTROLS = {
    "MAKEFLAGS",
    "MFLAGS",
    "GNUMAKEFLAGS",
    "MAKEOVERRIDES",
    "MAKEFILES",
    "MAKELEVEL",
}


def fixture_env():
    return {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}


def fixture_git(*args):
    command = ["git", "-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false"]
    return subprocess.check_output(
        [*command, *args], env=fixture_env(), text=True
    ).strip()


module_environment = ExitStack()


def setUpModule():
    module_environment.enter_context(patch.dict(os.environ, fixture_env(), clear=True))


def tearDownModule():
    module_environment.close()


class GitIsolationTests(unittest.TestCase):
    def test_linked_worktree(self):
        tools = Path(__file__).resolve().parents[3] / "tools"
        for command in (
            [sys.executable, __file__, "SourceStateTests", "SnapshotTests"],
            ["bash", tools / "claude-pre-commit-tests.sh"],
            ["bash", tools / "check-release-security-notes-tests.sh"],
        ):
            with self.subTest(command=command), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                repo = root / "caller"
                linked = root / "linked"
                fixture_git("init", "-q", repo)
                fixture_git(
                    "-C",
                    repo,
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "commit",
                    "--allow-empty",
                    "-qm",
                    "base",
                )
                fixture_git("-C", repo, "worktree", "add", "-q", "--detach", linked)
                gitdir = Path(
                    fixture_git("-C", linked, "rev-parse", "--absolute-git-dir")
                )
                config = repo / ".git" / "config"
                index = gitdir / "index"
                before = config.read_bytes(), index.read_bytes()
                trace = root / "trace"
                env = {k: v for k, v in fixture_env().items() if k not in MAKE_CONTROLS}
                env.update(GIT_DIR=str(gitdir), GIT_TRACE=str(trace))
                result = subprocess.run(
                    command, env=env, capture_output=True, text=True
                )
                self.assertEqual(
                    fixture_git("config", "-f", config, "core.bare"), "false"
                )
                self.assertEqual((config.read_bytes(), index.read_bytes()), before)
                self.assertFalse(trace.exists())
                self.assertEqual(result.returncode, 0, result.stderr)


class SourceStateTests(unittest.TestCase):
    def test_dirty_and_untracked_build_inputs_change_state(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fixture_git("init", "-q", root)
            source = root / "src"
            source.mkdir()
            file = source / "a.rs"
            file.write_bytes(b"one")
            fixture_git("-C", root, "add", ".")
            initial = artifacts.input_digest(root)
            file.write_bytes(b"two")
            self.assertNotEqual(initial, artifacts.input_digest(root))
            file.write_bytes(b"one")
            extra = source / "odd\nname"
            extra.write_bytes(b"")
            self.assertNotEqual(initial, artifacts.input_digest(root))
            (root / ".gitignore").write_text("odd*\n")
            self.assertEqual(initial, artifacts.input_digest(root))
            extra.unlink()
            self.assertEqual(initial, artifacts.input_digest(root))
            file.unlink()
            self.assertNotEqual(initial, artifacts.input_digest(root))

    def test_release_rule_and_loader_change_input_fingerprint(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fixture_git("init", "-q", root)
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
            self.assertEqual(
                artifacts.local_probe(binary), ["failed", "exit status 126"]
            )
            binary.write_text("#!/bin/sh\nkill -KILL $$\n")
            self.assertEqual(artifacts.local_probe(binary), ["failed", "signal 9"])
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
                'native_release(Path.cwd(), os.environ["TEST_TARGET"], Path.cwd())\n'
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
                if not k.startswith("BZR_NATIVE_") and k not in MAKE_CONTROLS
            },
            TEST_TARGET=str(self.target),
            TEST_ARTIFACT=str(self.binary),
            PYTHONPATH=str(real_scripts / "pybz"),
            PROFILE="$(NATIVE_GOAL)",
            NATIVE_GOAL="two words for $@",
        )

    def native_tail(self):
        manifest = str(self.root.resolve() / "Cargo.toml")
        return ["--target-dir", str(self.target), "--manifest-path", manifest]

    def test_native_build_cleans_then_builds_snapshot_manifest(self):
        snapshot = self.root / "snapshot $x"
        log = self.root / "cargo-env.jsonl"
        env = dict(self.env, CARGO=self.recipe)
        with patch.dict(os.environ, env, clear=True):
            artifacts.native_release(self.root, self.target, snapshot)
        calls = [json.loads(line)[2] for line in log.read_text().splitlines()]
        tail = [
            "--target-dir",
            str(self.target),
            "--manifest-path",
            str(snapshot / "Cargo.toml"),
        ]
        self.assertEqual(
            calls[0][1:7], ["clean", "--release", "--locked", "-p", "bzr", *tail[:1]]
        )
        self.assertEqual(calls[0][-4:], tail)
        self.assertEqual(calls[1][1], "build")
        self.assertEqual(calls[1][-4:], tail)
        self.assertEqual(len(calls), 2)
        self.assertTrue((self.root / "observed.json").is_file())

    def test_environment_pathname_with_dollar_is_literal(self):
        selected = self.root / "bzr $x$(NATIVE_GOAL)"
        selected.write_text("#!/bin/sh\n")
        selected.chmod(0o700)
        record = self.root / "selected-path"
        for name in ("run-compare.sh", "run-compare-all.sh"):
            (self.root / "tests/functional" / name).write_text(
                '#!/bin/sh\nprintf %s "$BZR_COMPARE_BIN" > selected-path\n'
            )
        env = dict(self.env, CARGO=self.recipe, BZR_COMPARE_BIN=str(selected))
        for goal in ("functional-compare", "functional-compare-all"):
            record.unlink(missing_ok=True)
            subprocess.run(
                ["make", goal], cwd=self.root, env=env, check=True, capture_output=True
            )
            self.assertEqual(record.read_text(), str(selected))
            self.assertFalse((self.root / "observed.json").exists())

    def test_rhbz_binary_selection(self):
        goal = "functional-compare-rhbz"
        (self.root / goal).touch()
        runner = self.root / "tests/functional/run-rhbz-compare.sh"
        runner.write_text(
            '#!/bin/sh\nprintf "runner %s %s\\n" "$BZR_BZ_VERSION" "$BZR_COMPARE_BIN" >> events\n'
        )
        runner.chmod(0o700)
        events = self.root / "events"
        for selected in (None, "", "bzr $NATIVE_GOAL"):
            with self.subTest(selected=selected):
                events.write_text("")
                env = dict(self.env, CARGO="echo cargo >> events")
                if selected is None:
                    env.pop("BZR_COMPARE_BIN", None)
                else:
                    env["BZR_COMPARE_BIN"] = selected
                subprocess.run(
                    ["make", goal],
                    cwd=self.root,
                    env=env,
                    check=True,
                    capture_output=True,
                )
                build = "" if selected else "cargo build --release\n"
                self.assertEqual(
                    events.read_text(), f"{build}runner rhbz {selected or ''}\n"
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
                self.assertEqual(args[-4:], self.native_tail())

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
            self.assertEqual(args[-4:], self.native_tail())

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
        self.assertEqual(combined[2:], ordinary)
        reverse = run("build", "release", "functional-compare")
        self.assertEqual(reverse[:-2], list(reversed(ordinary)))

        default = self.root / "target/release/bzr"
        default.parent.mkdir(parents=True)
        default.touch(mode=0o700)
        implicit = run("functional-compare", "release", "build", explicit=False)
        self.assertEqual([implicit[0], implicit[-1]], ordinary)
        self.assertEqual(len(implicit), 4)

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
        self.assertEqual(args[-4:], self.native_tail())

    def test_zero_make_status_without_new_cargo_report_is_rejected(self):
        env = dict(self.env, CARGO=self.recipe)
        with patch.dict(os.environ, env, clear=True):
            artifacts.native_release(self.root, self.target, self.root)
            fake_make = self.root / "make"
            fake_make.write_text("#!/bin/sh\nexit 0\n")
            fake_make.chmod(0o700)
            os.environ["PATH"] = str(self.root) + os.pathsep + env["PATH"]
            with self.assertRaisesRegex(ValueError, "no successful Cargo report"):
                artifacts.native_release(self.root, self.target, self.root)

    def test_standalone_debug_output_and_failed_cargo(self):
        env = dict(self.env, CARGO=self.recipe, MAKEFLAGS="--debug -i")
        with patch.dict(os.environ, env, clear=True):
            self.assertEqual(
                artifacts.native_release(self.root, self.target, self.root),
                self.binary.resolve(),
            )
            os.environ["TEST_CARGO_EXIT"] = "42"
            with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                artifacts.native_release(self.root, self.target, self.root)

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
                artifacts.native_release(self.root, self.target, self.root)


class FakeRuntimeCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.runtime = self.root / "runtime"
        self.runtime.write_text(FAKE_RUNTIME)
        self.runtime.chmod(0o700)
        self.log = self.root / "log"
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        self.stack.enter_context(
            patch.dict(os.environ, LOG=str(self.log), CAPTURE=str(self.root))
        )

    def calls(self):
        return self.log.read_text().splitlines() if self.log.exists() else []


class StagingTests(FakeRuntimeCase):
    def test_stage_must_be_private(self):
        stage = self.root / "stage"
        stage.mkdir(mode=0o700)
        stage.chmod(0o755)
        linked = self.root / "linked"
        linked.symlink_to(self.root)
        for candidate in (stage, linked):
            with self.assertRaisesRegex(ValueError, "mode 0700"):
                artifacts.prepare(str(self.runtime), "side", candidate, self.runtime)
        self.assertEqual(self.calls(), [])

    def test_existing_staged_link_is_not_followed(self):
        stage = self.root / "stage"
        stage.mkdir(mode=0o700)
        outside = self.root / "outside"
        outside.write_text("keep")
        (stage / "selected-bzr").symlink_to(outside)
        with self.assertRaises(FileExistsError):
            artifacts.prepare(str(self.runtime), "side", stage, self.runtime)
        self.assertEqual(outside.read_text(), "keep")
        self.assertEqual(self.calls(), [])

    def test_sidecar_receives_bytes_not_paths(self):
        exchange = self.root / "exchange"
        exchange.mkdir()
        binary = self.root / "host bzr"
        binary.write_bytes(b"executable bytes")
        result = artifacts.sidecar_probe(str(self.runtime), "side", binary)
        self.assertEqual(result, ["version", "v"])
        self.assertEqual((self.root / "published").read_bytes(), b"executable bytes")
        self.assertEqual(
            (self.root / "probe.py").read_bytes(), Path(artifacts.__file__).read_bytes()
        )
        self.assertEqual(list(exchange.iterdir()), [])
        self.assertFalse(any(str(self.root) in call for call in self.calls()))
        self.assertIn(artifacts.SIDECAR_BZR, self.calls()[0])

    def test_container_failure_names_operation_and_remedy(self):
        binary = self.root / "host bzr"
        binary.write_bytes(b"executable bytes")
        with self.assertRaisesRegex(
            ValueError, "copying bzr into other failed with exit status 9; check that"
        ):
            artifacts.sidecar_probe(str(self.runtime), "other", binary)


class BuilderTests(FakeRuntimeCase):
    def command(self, image_id):
        return artifacts.builder_command(
            "docker",
            Path("/checkout"),
            Path("/stage/source"),
            "linux/arm64",
            image_id,
            "1.89.0",
            "f" * 40,
        )

    def test_cache_names_follow_image_id(self):
        first, second = self.command("sha256:one"), self.command("sha256:two")
        volumes = [
            {
                v
                for i, v in enumerate(c)
                if c[i - 1] == "--volume"
                and v.endswith(
                    ("-target:/target", "-registry:/usr/local/cargo/registry")
                )
            }
            for c in (first, second)
        ]
        self.assertEqual(len(volumes[0]), 2)
        self.assertFalse(volumes[0] & volumes[1])

    def test_builder_mounts_only_snapshot(self):
        command = self.command("sha256:one")
        binds = [
            v
            for i, v in enumerate(command)
            if command[i - 1] == "--volume" and v.startswith("/")
        ]
        self.assertEqual(binds, ["/stage/source:/src:ro,Z"])
        self.assertEqual(command[command.index("--platform") + 1], "linux/arm64")
        self.assertIn("sha256:one", command)
        self.assertFalse(any("/checkout" in part for part in command))

    def test_missing_or_other_platform_image_is_pulled(self):
        image = self.root / "image"
        self.assertEqual(
            artifacts.builder_image(str(self.runtime), "tag", "linux/arm64"),
            "sha256:pulled",
        )
        self.assertEqual(sum(c.startswith("pull") for c in self.calls()), 1)
        image.write_text("sha256:other linux/amd64\n")
        artifacts.builder_image(str(self.runtime), "tag", "linux/arm64")
        self.assertEqual(sum(c.startswith("pull") for c in self.calls()), 2)
        image.write_text("sha256:index linux/arm64\n")
        self.assertEqual(
            artifacts.builder_image(str(self.runtime), "tag", "linux/arm64"),
            "sha256:index",
        )
        self.assertEqual(sum(c.startswith("pull") for c in self.calls()), 2)


def git_checkout(root):
    fixture_git("init", "-q", root)
    for name, data in {
        "src/a.rs": "one",
        ".cargo/mutants.toml": "tracked",
        "README.md": "unrelated",
        "rust-toolchain.toml": 'channel = "1.89.0"',
    }.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(data)
    fixture_git("-C", root, "add", ".")
    fixture_git(
        "-C", root, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"
    )
    return fixture_git("-C", root, "rev-parse", "HEAD")


class SnapshotTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "checkout"
        self.root.mkdir()
        self.revision = git_checkout(self.root)
        self.snapshot = Path(directory.name) / "snapshot"
        self.snapshot.mkdir(mode=0o700)

    def test_allowlist(self):
        (self.root / ".gitignore").write_text("gen.rs\n")
        (self.root / "src/gen.rs").write_text("ignored input")
        (self.root / "src/new.rs").write_text("untracked input")
        (self.root / ".cargo/config.toml").write_text("local secret")
        (self.root / "secret.txt").write_text("local secret")
        artifacts.capture(self.root, self.revision, self.snapshot)
        copied = sorted(
            str(p.relative_to(self.snapshot))
            for p in self.snapshot.rglob("*")
            if p.is_file() and ".git" not in p.parts
        )
        self.assertEqual(
            copied,
            [
                ".cargo/mutants.toml",
                "rust-toolchain.toml",
                "src/a.rs",
                "src/new.rs",
            ],
        )

    def test_synthetic_head(self):
        artifacts.capture(self.root, self.revision, self.snapshot)
        git = self.snapshot / ".git"
        self.assertEqual(
            sorted(p.name for p in git.iterdir()), ["HEAD", "objects", "refs"]
        )
        self.assertEqual(list((git / "objects").iterdir()), [])
        self.assertEqual(
            artifacts.output(
                "git", "rev-parse", "--short=8", "HEAD", cwd=self.snapshot
            ),
            self.revision[:8],
        )

    def test_escaping_link_and_special_file_refused(self):
        (self.root / "src/inside").symlink_to("a.rs")
        artifacts.capture(self.root, self.revision, self.snapshot)
        self.assertEqual(os.readlink(self.snapshot / "src/inside"), "a.rs")
        for name, make in (
            ("escape", lambda p: p.symlink_to("../../secret")),
            ("non-input", lambda p: p.symlink_to("../README.md")),
            (
                "chain",
                lambda p: (p.symlink_to("up/.."), (p.parent / "up").symlink_to("..")),
            ),
            ("nested", lambda p: fixture_git("init", "-q", p)),
        ):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as fresh:
                path = self.root / "src" / name
                make(path)
                with self.assertRaisesRegex(ValueError, "build input (link|is not)"):
                    artifacts.capture(self.root, self.revision, Path(fresh))
                shutil.rmtree(
                    path
                ) if path.is_dir() and not path.is_symlink() else path.unlink()
                (path.parent / "up").unlink(missing_ok=True)

    def test_edit_during_capture_fails(self):
        live = self.root / "src/a.rs"
        original = artifacts.copy_entry

        def save_and_revert(source, destination, name):
            live.write_text("edited")
            original(source, destination, name)
            live.write_text("one")

        with patch.object(artifacts, "copy_entry", side_effect=save_and_revert):
            with self.assertRaisesRegex(ValueError, "checkout changed"):
                artifacts.capture(self.root, self.revision, self.snapshot)

    def test_edit_after_copy_during_capture_fails(self):
        live = self.root / "src/a.rs"
        original = artifacts.copy_entry

        def save_after_copy(source, destination, name):
            original(source, destination, name)
            if name == "src/a.rs":
                live.write_text("saved after its copy")

        with patch.object(artifacts, "copy_entry", side_effect=save_after_copy):
            with self.assertRaisesRegex(ValueError, "checkout changed"):
                artifacts.capture(self.root, self.revision, self.snapshot)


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
        self.stage = Path(directory.name) / "stage"
        self.stage.mkdir(mode=0o700)
        self.selected = Path(directory.name) / "selected"
        self.reference = Path(directory.name) / "reference"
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
        self.capture = self.stack.enter_context(patch.object(artifacts, "capture"))
        self.probe = self.stack.enter_context(patch.object(artifacts, "sidecar_probe"))
        self.native = self.stack.enter_context(
            patch.object(artifacts, "native_release")
        )
        self.linux = self.stack.enter_context(patch.object(artifacts, "linux_release"))
        self.linux.side_effect = lambda *args: shutil.copyfile(self.reference, args[-1])
        self.native.return_value = self.reference

    def prepare(self):
        artifacts.prepare("docker", "sidecar", self.stage, self.selected)

    def test_builds_share_one_snapshot(self):
        self.probe.side_effect = [["incompatible", ""], ["version", self.version]]
        self.prepare()
        snapshot = self.capture.call_args[0][2]
        self.assertEqual(self.native.call_args[0][2], snapshot)
        self.assertEqual(self.linux.call_args[0][3], snapshot)
        self.assertEqual(self.native.call_args[0][0], artifacts.checkout_root())
        self.assertNotEqual(snapshot, artifacts.checkout_root())
        self.assertFalse(snapshot.exists())
        self.assertEqual(stat.S_IMODE((self.stage / "host-bzr").stat().st_mode), 0o700)

    def test_edit_after_capture_reaches_neither_build(self):
        self.stack.close()
        root = self.stage / "checkout"
        root.mkdir()
        revision = git_checkout(root)
        seen = []

        def native(_root, _target, source):
            (root / "src/a.rs").write_text("edited after capture")
            seen.append((source / "src/a.rs").read_text())
            return self.reference

        def linux(*args):
            seen.append((args[3] / "src/a.rs").read_text())
            shutil.copyfile(self.reference, args[-1])

        version = f"bzr 1.0 ({revision[:8]})"
        self.reference.write_text(f"#!/bin/sh\necho '{version}'\n")
        with (
            patch.dict(os.environ, BZR_COMPARE_BIN=""),
            patch.object(artifacts, "checkout_root", return_value=root),
            patch.object(artifacts, "native_release", side_effect=native),
            patch.object(artifacts, "linux_release", side_effect=linux),
            patch.object(
                artifacts,
                "sidecar_probe",
                side_effect=[["incompatible", ""], ["version", version]],
            ),
        ):
            self.prepare()
        self.assertEqual(seen, ["one", "one"])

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

    def test_incompatible_explicit_selection_fails_without_builds(self):
        os.environ["BZR_COMPARE_BIN"] = str(self.selected)
        self.probe.return_value = ["incompatible", "ENOEXEC"]
        with self.assertRaisesRegex(ValueError, "unset BZR_COMPARE_BIN") as caught:
            self.prepare()
        self.assertIn(str(self.selected), str(caught.exception))
        self.capture.assert_not_called()
        self.native.assert_not_called()
        self.linux.assert_not_called()
        self.assertFalse((self.stage / "ready").exists())

    def test_program_failure_in_sidecar_names_operator_path(self):
        self.probe.return_value = ["failed", "exit status 127"]
        with self.assertRaisesRegex(
            ValueError, "failed with exit status 127.*select a compatible executable"
        ) as caught:
            self.prepare()
        self.assertIn(str(self.selected), str(caught.exception))
        self.assertNotIn("unset BZR_COMPARE_BIN", str(caught.exception))
        shutil.rmtree(self.stage)
        self.stage.mkdir(mode=0o700)
        os.environ["BZR_COMPARE_BIN"] = str(self.selected)
        with self.assertRaisesRegex(ValueError, "the sidecar's C library") as caught:
            self.prepare()
        self.assertNotIn("unset", str(caught.exception))
        self.capture.assert_not_called()
        self.native.assert_not_called()
        self.linux.assert_not_called()

    def test_version_mismatch_in_sidecar_names_operator_path(self):
        self.probe.return_value = ["version", "bzr 0.0 (other)"]
        with self.assertRaisesRegex(
            ValueError, "same version in both locations"
        ) as caught:
            self.prepare()
        self.assertIn(str(self.selected), str(caught.exception))
        self.assertFalse((self.stage / "ready").exists())

    def test_linux_build_mismatch_names_checkout_build(self):
        self.probe.side_effect = [["incompatible", ""], ["version", "bzr 0.0 (other)"]]
        with self.assertRaisesRegex(
            ValueError,
            "the Linux build of this checkout reported .*builder diagnostics",
        ):
            self.prepare()

    def test_native_build_without_version_names_checkout_build(self):
        self.probe.return_value = ["incompatible", ""]
        self.reference.write_text("#!/bin/sh\nexit 3\n")
        with self.assertRaisesRegex(
            ValueError, "native build of this checkout did not report .*exit status 3"
        ) as caught:
            self.prepare()
        self.assertNotIn("host-bzr", str(caught.exception))
        self.linux.assert_not_called()

    def test_changed_sidecar_after_acceptance_names_remedy(self):
        self.probe.return_value = ["version", self.version]
        self.prepare()
        self.probe.return_value = ["version", "bzr 0.0 (other)"]
        with self.assertRaisesRegex(ValueError, "same python-bugzilla image") as caught:
            self.prepare()
        self.assertIn("bzr 0.0 (other)", str(caught.exception))
        self.assertNotIn(str(self.stage), str(caught.exception))
        (self.stage / "host-bzr").write_text("#!/bin/sh\nexit 4\n")
        with self.assertRaisesRegex(
            ValueError,
            "accepted earlier did not report .*prepares the executables again",
        ) as caught:
            self.prepare()
        self.assertNotIn(str(self.stage), str(caught.exception))

    def test_host_incompatible_selection_names_operator_path(self):
        os.environ["BZR_COMPARE_BIN"] = str(self.selected)
        self.selected.write_bytes(b"foreign machine code")
        with self.assertRaisesRegex(ValueError, "built for this host") as caught:
            self.prepare()
        self.assertIn(str(self.selected), str(caught.exception))
        self.assertNotIn("selected-bzr", str(caught.exception))
        self.probe.assert_not_called()

    def test_crashing_checkout_build_gets_checkout_remedy(self):
        self.selected.write_text("#!/bin/sh\nkill -SEGV $$\n")
        with self.assertRaisesRegex(ValueError, "signal 11") as caught:
            self.prepare()
        self.assertIn("rerun make release", str(caught.exception))
        self.assertNotIn("unset BZR_COMPARE_BIN", str(caught.exception))
        self.probe.assert_not_called()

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
        target = self.native.call_args[0][1]
        self.assertEqual(
            target, artifacts.checkout_root() / "target/bzr-compare-native"
        )

    def test_failed_smoke_never_rebuilds_or_publishes(self):
        error = subprocess.CalledProcessError(125, "docker exec")
        for outcome in (error, ["version", "bzr 9 (other)"]):
            with self.subTest(outcome=outcome):
                shutil.rmtree(self.stage)
                self.stage.mkdir(mode=0o700)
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

    def test_failed_capture_blocks_both_builds(self):
        self.probe.return_value = ["incompatible", ""]
        self.capture.side_effect = ValueError("checkout changed")
        with self.assertRaisesRegex(ValueError, "checkout changed"):
            self.prepare()
        self.native.assert_not_called()
        self.linux.assert_not_called()
        self.assertFalse((self.stage / "ready").exists())


if __name__ == "__main__":
    unittest.main()

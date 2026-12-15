# Isolate Git fixture environments (#1251)

Keep the caller's worktrees unchanged when Git variables are exported.
Filter direct Git calls and indirect reads in the Python suite. Clear the prefix at the
entry to each Bash fixture. Use a disposable linked checkout to exercise these paths.
The stack is Python unittest, Bash and Git.

Expected implementation size: 70–135 changed lines (M) — three fixture filters and a caller test

## Global Constraints

Use existing Python unittest, Git, Bash, jq and Make on macOS and Linux.
Keep Bash 3.2 compatibility and existing entry points. Add no dependencies.

## File map

- `tests/functional/pybz/test_comparison_artifacts.py` keeps comparison fixtures (C1)
  and hosts the linked worktree regression (C3).
- `tools/claude-pre-commit-tests.sh` and `tools/check-release-security-notes-tests.sh`
  keep their fixture setup (C2). Remove the latter's partial unset.
- No ownership transfer, caller migration or compatibility path.

## Task 1 — Isolate the suites and prove it with one caller test

**Interfaces**. No cross-task interfaces. Use `fixture_git(*args)` for checked Git
output and `fixture_env()` for the filtered process environment in the Python file.

### Verification

- C1. Mode: focused-test.
  Run `python3 tests/functional/pybz/test_comparison_artifacts.py GitIsolationTests`.
  The Python child initially leaks Git settings or fails. Expect success after filtering.
- C2. Mode: focused-test.
  Run `python3 tests/functional/pybz/test_comparison_artifacts.py GitIsolationTests`.
  Both shell subtests initially leak settings or fail. Expect both to pass after filtering.
- C3. Mode: focused-test.
  Run `python3 tests/functional/pybz/test_comparison_artifacts.py GitIsolationTests`.
  Expect changed caller metadata or a trace before the fix and neither afterward. Confirm
  the original six sites with `rg -n 'git.{0,30}init' tools tests` before changing callers.

### Steps

1. Add `import sys` after `import subprocess` in the Python file. Insert this code before
   `SourceStateTests`. The helper keeps setup of the disposable caller safe during red.

```python
MAKE_CONTROLS = {
    "MAKEFLAGS", "MFLAGS", "GNUMAKEFLAGS", "MAKEOVERRIDES", "MAKEFILES", "MAKELEVEL"
}


def fixture_env():
    return {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}


def fixture_git(*args):
    command = ["git", "-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false"]
    return subprocess.check_output([*command, *args], env=fixture_env(), text=True).strip()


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
                    "-C", repo, "-c", "user.name=t", "-c", "user.email=t@t",
                    "commit", "--allow-empty", "-qm", "base",
                )
                fixture_git("-C", repo, "worktree", "add", "-q", "--detach", linked)
                gitdir = Path(fixture_git("-C", linked, "rev-parse", "--absolute-git-dir"))
                config = repo / ".git" / "config"
                index = gitdir / "index"
                before = config.read_bytes(), index.read_bytes()
                trace = root / "trace"
                env = {k: v for k, v in fixture_env().items() if k not in MAKE_CONTROLS}
                env.update(GIT_DIR=str(gitdir), GIT_TRACE=str(trace))
                result = subprocess.run(command, env=env, capture_output=True, text=True)
                self.assertEqual(fixture_git("config", "-f", config, "core.bare"), "false")
                self.assertEqual((config.read_bytes(), index.read_bytes()), before)
                self.assertFalse(trace.exists())
                self.assertEqual(result.returncode, 0, result.stderr)
```

2. Run the focused command and verify failures for the three subtests.
3. Insert module setup after the helpers to cover indirect Git reads.

```python
module_environment = ExitStack()


def setUpModule():
    module_environment.enter_context(patch.dict(os.environ, fixture_env(), clear=True))


def tearDownModule():
    module_environment.close()
```

4. In the two source cases and `git_checkout`, replace direct init calls with
   `fixture_git("init", "-q", root)` and staging calls with
   `fixture_git("-C", root, "add", ".")`. Use `lambda p: fixture_git("init", "-q", p)`
   for nested setup. Replace the inline Make variable set in `CargoArtifactTests`
   with `MAKE_CONTROLS`. End `git_checkout` after staging with these lines.

```python
    fixture_git(
        "-C", root, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"
    )
    return fixture_git("-C", root, "rev-parse", "HEAD")
```

5. After strict mode in the two shell files, insert `unset -v "${!GIT_@}"`.
   Delete `unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE` from the release fixture.
6. Repeat the focused command with and without
   `MAKEFLAGS=' -- VERBOSE=1 CARGO=/nonexistent'`. Confirm a passing and deliberately
   failing in-process unittest both restore an injected Git setting after module teardown.
   Run the Python file without a selector and each
   shell file with Bash. Expect clean exits. Run `make lint`, `make test` and
   `make functional-test`. Require exit zero, then `make functional-stop` for cleanup.
   Commit the three test files together. Revert that commit as a unit if needed.

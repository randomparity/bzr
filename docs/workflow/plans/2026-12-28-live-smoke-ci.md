# Report live smoke from GitHub Actions

Run #1516 against the proposed binary with visible advisory PR failures.
A dedicated Actions workflow supplies trusted event IDs. A Python 3 adapter
selects the work and reports the existing Make target's result.

Expected implementation size: 275–350 changed lines (M) — job 55–65, CI 80–105, tests 140–180

## Global Constraints

Use GitHub-hosted Ubuntu 24.04 x86-64, contents read only, no supplied secrets,
no saved checkout credentials or fixture artifacts. Pin actions to full commits.
Use the checkout's Rust 1.89.0 toolchain, Docker Compose with wait support,
Python 3 and uv 0.14.0 for the fixture's Python 3.11 environment.
Keep the daily version matrix and companion weekly check unchanged.

## File map

Create `.github/workflows/live-smoke.yml` for event and advisory policy and
`tests/live/ci.py` for candidate selection and bounded reporting. Create
`tests/live/test_ci.py` and register it with `Makefile`'s `check-shell`
to enforce both sides of this interface. No migration. `make live-test`
continues to own the fixture as described in ADR 0293.

## Task 1. Report a classified live run

### Interfaces

Stage `tests/live/ci.py` from the event commit in `RUNNER_TEMP` before changing
checkout. `python3 -B "$RUNNER_TEMP/ci.py" select` verifies the candidate and compares
the PR against `BASE_SHA`, returning `run=true` or `run=false` via
`GITHUB_OUTPUT`. `python3 -B "$RUNNER_TEMP/ci.py" smoke` verifies again,
calls `make live-test`, reports to `GITHUB_STEP_SUMMARY`, exits 1 on
a failed target or incomplete evidence. Actions supplies event and attempt.
On a PR use `HEAD_SHA` or, for missing fork fields, the second parent of
`GITHUB_SHA`. The first parent supplies a missing base. On other events use
`GITHUB_SHA`. Use the existing revision pair, first FAILED stage and final pass marker.

### Verification

Use `python3 -B tests/live/test_ci.py` for each red and green check below.

- Selection and identity. Mode: focused-test. Path, fork and event cases
  fail on missing selector, then check the exact run output or mismatch.
- Reporting and privacy. Mode: focused-test. Target cases fail on missing
  reporter, then check denial, incomplete evidence, safe output and success.
- Trigger, authority and advisory policy. Mode: focused-test. Workflow case
  fails on absent file, then checks event, setup and failure wiring.
- Registration. Mode: focused-test. Workflow case checks the missing Make
  recipe line, then verifies inclusion.

### Steps

1. Create `tests/live/test_ci.py`. Run the focused command and observe red.

```python
"""Exercise live smoke CI on disposable detached Git histories."""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tests/live/ci.py"


class LiveCI(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.env = {
            "PATH": os.environ["PATH"],
            "HOME": str(self.root),
            "TMPDIR": str(self.root),
            "GITHUB_EVENT_NAME": "pull_request",
            "GITHUB_RUN_ATTEMPT": "2",
            "GITHUB_OUTPUT": str(self.root / "output"),
            "GITHUB_STEP_SUMMARY": str(self.root / "summary"),
        }
        self.git("init", "-q")
        self.git("config", "user.email", "ci@example.invalid")
        self.git("config", "user.name", "CI")
        self.env["BASE_SHA"] = self.commit("src/lib.rs")
        self.env["GITHUB_SHA"] = self.env["BASE_SHA"]
        self.script = SCRIPT
        self.git("checkout", "--detach", "-q")

    def git(self, *args):
        return subprocess.check_output(
            ["git", *args], cwd=self.root, env=self.env, text=True
        ).strip()

    def commit(self, name):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(name)
        self.git("add", "--", name)
        self.git("commit", "-qm", "change")
        return self.git("rev-parse", "HEAD")

    def invoke(self, mode, code=0):
        result = subprocess.run(
            [sys.executable, "-B", self.script, mode],
            cwd=self.root,
            env=self.env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, code, result.stderr)
        report = (self.root / "summary").read_text()
        self.assertNotIn("private", report + result.stdout + result.stderr)
        self.assertIn("attempt 2", report)
        return report

    def select(self, expected):
        (self.root / "output").write_text("")
        report = self.invoke("select")
        self.assertEqual((self.root / "output").read_text(), f"run={expected}\n")
        self.assertEqual("SKIPPED" in report, expected == "false")

    def test_paths(self):
        for name in (
            "src/main.rs", "Cargo.lock", "Cargo.toml", "build.rs", "Makefile",
            "content/skills/s/SKILL.md", "tests/live/live_test.py", "tests/functional/x",
            ".github/workflows/live-smoke.yml", "private\nREADME.md",
        ):
            with self.subTest(name=name):
                self.env["BASE_SHA"] = self.git("rev-parse", "HEAD")
                self.env["HEAD_SHA"] = self.commit(name)
                self.select("true")

    def test_fork_and_events(self):
        ancestor = self.env["BASE_SHA"]
        self.commit("build.rs")
        self.commit("ci.py")
        shutil.copy(SCRIPT, self.root / "ci.py")
        self.git("commit", "-am", "workflow adapter")
        base = self.git("rev-parse", "HEAD")
        self.git("checkout", "--detach", "-q", ancestor)
        head = self.commit("docs/nested/file.md")
        self.git("checkout", "--detach", "-q", base)
        self.git("merge", "-qm", "proposed merge", head)
        self.env["GITHUB_SHA"] = self.git("rev-parse", "HEAD")
        self.env.pop("BASE_SHA")
        self.script = self.root / "staged.py"
        self.script.write_text(self.git("show", "HEAD:ci.py"))
        self.select("false")
        self.assertEqual(self.git("rev-parse", "HEAD"), head)
        self.assertFalse((self.root / "ci.py").exists())
        self.env["GITHUB_SHA"] = head
        for event in ("schedule", "workflow_dispatch"):
            self.env["GITHUB_EVENT_NAME"] = event
            (self.root / "summary").write_text("")
            self.select("true")

    def test_move_and_unknown(self):
        self.git("mv", "src/lib.rs", "README.md")
        self.env["HEAD_SHA"] = self.commit("docs/note.md")
        self.select("true")
        self.env["BASE_SHA"] = self.env["HEAD_SHA"]
        self.select("true")
        self.env["BASE_SHA"] = "f" * 40
        self.select("true")
        self.env["GITHUB_EVENT_NAME"] = "workflow_dispatch"
        self.env["GITHUB_SHA"] = "0" * 40
        for mode in ("select", "smoke"):
            self.assertIn("FAILED checkout", self.invoke(mode, 1))

    def test_real_negative(self):
        self.env["HEAD_SHA"] = self.env["BASE_SHA"]
        self.env["BZR_LIVE_BZR"] = "private"
        shutil.copy(ROOT / "Makefile", self.root)
        dest = self.root / "tests/live"
        dest.mkdir(parents=True)
        shutil.copy(ROOT / "tests/live/live_test.py", dest)
        self.assertIn("FAILED build", self.invoke("smoke", 1))

    def test_results(self):
        sha = self.env["HEAD_SHA"] = self.env["BASE_SHA"]
        pair = f"bzr={sha} bzr-live={'1' * 40}"
        for output, status, message in (
            ("FAILED cancellation during cleanup", 1, "FAILED cancellation"),
            ("FAILED smoke: private", 1, "FAILED smoke"),
            ("private", 1, "FAILED evidence"),
            ("live-test passed", 0, "PASSED"),
        ):
            (self.root / "summary").write_text("")
            (self.root / "Makefile").write_text(
                f"live-test:\n\t@echo '{pair}'\n\t@echo '{output}'\n"
            )
            report = self.invoke("smoke", status)
            self.assertIn(message, report)
            self.assertIn(pair, report)
            self.assertIn("seconds", report)

    def test_registration(self):
        self.assertIn("python3 -B tests/live/test_ci.py", (ROOT / "Makefile").read_text())

    def test_workflow(self):
        text = (ROOT / ".github/workflows/live-smoke.yml").read_text()
        for token in (
            "pull_request:", "branches: [main]", "schedule:", "workflow_dispatch:",
            "contents: read", "persist-credentials: false", "fetch-depth: 0",
            "github.event.pull_request.head.sha", "github.event.pull_request.base.sha",
            'git show "$GITHUB_SHA:tests/live/ci.py" > "$RUNNER_TEMP/ci.py"',
            "\n    continue-on-error: ${{ github.event_name == 'pull_request' }}\n",
            "if: failure()", "::warning::", '"$RUNNER_TEMP/ci.py" select',
            "      - name: Run live smoke\n"
            "        if: steps.select.outputs.run != 'false'\n"
            '        run: python3 -B "$RUNNER_TEMP/ci.py" smoke',
        ):
            self.assertIn(token, text)
        for token in ("secrets.", "pull_request_target", "upload-artifact", "paths:"):
            self.assertNotIn(token, text)


if __name__ == "__main__":
    unittest.main()
```

2. Add `tests/live/ci.py`. Run the focused command again. Only Make and workflow
   wiring should still fail.

```python
"""Select and summarize the existing live smoke target for Actions."""

import os
import re
import subprocess
import sys
import time
from pathlib import Path

ENV = os.environ


def report(message):
    line = f"Live smoke attempt {ENV['GITHUB_RUN_ATTEMPT']} — {message}"
    print(line)
    with Path(ENV["GITHUB_STEP_SUMMARY"]).open("a") as summary:
        print(line, file=summary)


def docs_only():
    base = ENV.get("BASE_SHA") or revision("^1")
    if not re.fullmatch("[0-9a-f]{40}", base):
        report("Missing PR base, running smoke")
        return False
    result = subprocess.run(
        ["git", "diff", "--no-renames", "--name-only", "-z", f"{base}...HEAD"],
        capture_output=True,
    )
    if result.returncode or result.stderr:
        report("Uncertain diff, running smoke")
        return False
    paths = result.stdout.split(b"\0")[:-1]
    return bool(paths) and all(
        path in (b"README.md", b"CHANGELOG.md", b"CONTRIBUTING.md", b"RELEASING.md")
        or (path.startswith(b"docs/") and path.endswith(b".md"))
        for path in paths
    )


def smoke(sha):
    start = time.monotonic()
    run = subprocess.run(
        ["make", "live-test"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT
    )
    elapsed = time.monotonic() - start
    lines = run.stdout.decode(errors="replace").splitlines()
    pair = next(
        (line for line in lines if re.fullmatch(rf"bzr={sha} bzr-live=[0-9a-f]{{40}}", line)),
        "",
    )
    failure = next((line for line in lines if line.startswith("FAILED ")), "")
    passed = pair and not run.returncode and not failure and lines[-1] == "live-test passed"
    stage = re.match(
        r"FAILED (build|fixture|init|up|scenario|smoke|search-policy-smoke|"
        r"clean|workspace|cancellation)\b",
        failure,
    )
    result = "PASSED" if passed else "FAILED " + (stage[1] if stage else "evidence")
    report(f"{result} {pair or sha} in {elapsed:.1f} seconds")
    return int(not passed)


def revision(parent):
    return subprocess.check_output(
        ["git", "rev-parse", ENV["GITHUB_SHA"] + parent], text=True
    ).strip()


def main():
    pr = ENV["GITHUB_EVENT_NAME"] == "pull_request"
    selecting = sys.argv[1] == "select"
    sha = (ENV.get("HEAD_SHA") or revision("^2")) if pr else ENV["GITHUB_SHA"]
    if pr and selecting:
        subprocess.run(["git", "checkout", "--detach", "--quiet", sha], check=True)
    if subprocess.check_output(["git", "rev-parse", "HEAD"]).decode().strip() != sha:
        report("FAILED checkout")
        return 1
    if selecting:
        skip = pr and docs_only()
        report(f"{sha} SKIPPED documentation" if skip else f"{sha} selected")
        with Path(ENV["GITHUB_OUTPUT"]).open("a") as output:
            print("run=false" if skip else "run=true", file=output)
        return 0
    return smoke(sha)


if __name__ == "__main__":
    sys.exit(main())
```

3. Register the test after `test_runner.py` in `Makefile`'s `check-shell`.

```make
	python3 -B tests/live/test_ci.py
```

4. Add `.github/workflows/live-smoke.yml`. Use the verified release refs
   and archive digest for Linux x86-64. Leave the checkout toolchain pin in charge.

```yaml
name: Live smoke

on:
  pull_request:
    branches: [main]
  schedule:
    - cron: '37 3 * * *'
  workflow_dispatch:

permissions:
  contents: read

jobs:
  smoke:
    runs-on: ubuntu-24.04
    timeout-minutes: 60
    continue-on-error: ${{ github.event_name == 'pull_request' }}
    env:
      HEAD_SHA: ${{ github.event.pull_request.head.sha }}
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1  # v7.0.1
        with:
          persist-credentials: false
          fetch-depth: 0

      - id: select
        env:
          BASE_SHA: ${{ github.event.pull_request.base.sha }}
        run: |
          set -euo pipefail
          git show "$GITHUB_SHA:tests/live/ci.py" > "$RUNNER_TEMP/ci.py"
          python3 -B "$RUNNER_TEMP/ci.py" select

      - if: steps.select.outputs.run != 'false'
        uses: astral-sh/setup-uv@36300bab3f61b84e19f32b6bd26b7897f3c7e951  # v10.4.2
        with:
          version: '0.14.0'
          checksum: 5ef099434875a9c9178db4c6d058b829f9b0619aaf9258ee38dec848acc216b9
          enable-cache: false

      - name: Install build prerequisites
        if: steps.select.outputs.run != 'false'
        run: |
          set -euo pipefail
          sudo apt-get update
          sudo apt-get install -y libdbus-1-dev pkg-config
          rustup toolchain install

      - name: Run live smoke
        if: steps.select.outputs.run != 'false'
        run: python3 -B "$RUNNER_TEMP/ci.py" smoke

      - name: Flag failed job
        if: failure()
        run: |
          set -euo pipefail
          echo "::warning::Live smoke failed. Inspect the failed step and job summary."
          echo "FAILED for event $GITHUB_SHA on attempt $GITHUB_RUN_ATTEMPT" >> "$GITHUB_STEP_SUMMARY"
```

5. Run `ruff format tests/live/{ci,test_ci}.py`. Expect formatted files.
   Run `ruff check tests/live/{ci,test_ci}.py`, `ty check tests/live/{ci,test_ci}.py`,
   `python3 -B tests/live/test_ci.py` and `make check-actionlint check-zizmor`.
   Expect passing tests and clean linters. Remove the smoke step guard temporarily
   and require the workflow case to fail. Restore it and confirm green.
6. Run `make lint && make test` before committing. Expect zero failures. Use
   `ci(ci): report pinned live smoke on pull requests and nightly`.
7. Run `make live-test` for positive evidence. Expect `live-test passed`.
   Run `BZR_LIVE_BZR=invalid make live-test`. Expect nonzero and `FAILED build`.
   Run `make functional-test` on the default version. Expect the matrix arm to pass.
8. Check the PR run for candidate SHA and summary. The PR failure policy should
   preserve evidence without requiring the job. Verify hosted execution of the real
   negative in `check-shell`. Distinguish this controlled failure from a failed
   hosted job. Revert the implementation commit to roll back. Git
   fixtures use temporary directories. The live runner owns Compose cleanup.

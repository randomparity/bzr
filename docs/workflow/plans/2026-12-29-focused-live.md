# Repeat a local Intake check

Run one named check on the candidate. Python delegates bundle and journal
validation to the pinned fixture. The runner shares the release assertions
and owns restore ordering, locking and private subprocess environments.

Expected implementation size: 290–420 changed lines (M) — 160–215 runner and assertions, 85–140 tests and wiring, 45–65 guide

## Global Constraints

Local macOS or Linux with Docker Compose, uv and Python 3.11, Rust 1.89.0
for builds. Use the existing live pin and CLI. Keep keys, profiles and
bundles private. Leave smoke, triage, certification and release gates intact.

## File map

Add `tests/live/focused.py` for local orchestration. Extract the existing
search into `tests/live/release_checks.py` for both callers. Create
`tests/live/test_focused.py` under the existing Makefile shell gate and
extend `tests/functional/README.md` with preparation, use and recovery.
The full runner keeps its current inputs. No obsolete path or migration.

## Task 1. Restore, probe and recover

### Interfaces

`focused.py` runs once per process with the four required options below.
It uses `live_test.build(root, canonical=True)` and `environment(root, binary)`.
Both runners call `release_checks.intake(read, number)`. The fixture supplies
`demo restore`, checkpoint validators and `canonical.resolve`.

### Verification

- Mode: focused-test. Run `python3 -B tests/live/test_focused.py`. Missing
  module initially, then OK. Remove exact consent, lock, search or final
  restore in turn and confirm failure before restoring each control.
- Mode: focused-test. The real commands below initially lack the runner.
  Expect identical Intake baselines twice per check, no full pass marker,
  refusal before replacement on stale data or wrong boundary, and observable
  rollback after a failed write. Test cleanup failure separately offline.
- Mode: task-test-not-applicable. The guide's recovery advice is read by
  humans. Exercise its commands directly instead of matching prose.

### Steps

1. Add the following offline controls and run the red check.

```python
import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock

import focused
from release_checks import intake


class FocusedTest(unittest.TestCase):
    def test_selection(self):
        args = ["--fixture", "/demo", "--check", "intake-search",
                "--checkpoint", "intake-closed"]
        with contextlib.redirect_stderr(io.StringIO()):
            for bad in (args, args + ["--rep"], args + ["--fixture", "/other"], args[:-1] + ["other", "--replace"]):
                with self.assertRaises(SystemExit):
                    focused.options(bad)
        self.assertEqual(focused.options(args + ["--replace"]).fixture, Path("/demo"))

    def test_exclusion(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            with focused.exclusive(root):
                with self.assertRaises(BlockingIOError), focused.exclusive(root):
                    self.fail("overlap")

    def test_search(self):
        for rows in ([], [{"id": 3, "status": "NEW"}], [{"id": 4}]):
            reply = {"data": rows, "meta": {"truncated": False}}
            with self.assertRaises(RuntimeError):
                intake(Mock(return_value=reply), 3)

    def test_rollback(self):
        def probe(*args):
            if args[0] == "search":
                return {"data": [{"id": 3, "status": "CONFIRMED"}],
                        "meta": {"truncated": False}}
            if args[0] == "update":
                raise RuntimeError("write")
            return {"data": {"id": 3, "target_milestone": "---"}}

        restore = Mock(return_value=probe)
        focused.exercise("intake-search", restore, 3)
        restore.assert_called_once_with()
        restore.reset_mock()
        with self.assertRaisesRegex(RuntimeError, "write"):
            focused.exercise("intake-update", restore, 3)
        self.assertEqual(restore.call_count, 2)
        restore.side_effect = [probe, RuntimeError("cleanup")]
        with self.assertRaisesRegex(RuntimeError, "cleanup"):
            focused.exercise("intake-update", restore, 3)


if __name__ == "__main__":
    unittest.main()
```

2. Move the intake branch's search into this function and replace its body
   with `intake(read, ids[canonical.REPORT])`. Retain the existing stage marker.

```python
def intake(read, number):
    rows = checked_rows(read("search", "shows the list price"))
    require(set(rows) == {number}, "wrong report")
    require(rows[number]["status"] == "CONFIRMED", "wrong status")
```

3. Add the following runner. Keep the guard around the complete write attempt,
   including failed readback. The signal handler records cancellation until
   the active child exits so cleanup can still run.

```python
import argparse
import fcntl
import json
import os
import signal
import stat
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

import live_test as live
from live_test import require, run
from release_checks import intake

EVENT = "intake-closed"


@contextmanager
def stage(label):
    try:
        if label != "cleanup":
            require(not live.CANCELLED, "cancelled")
        yield
    except (Exception, KeyboardInterrupt) as error:
        print(f"FAILED {label} ({type(error).__name__})", file=sys.stderr, flush=True)
        raise


def options(argv):
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--fixture", type=Path, required=True, action="append")
    parser.add_argument("--checkpoint", choices=[EVENT], required=True, action="append")
    parser.add_argument("--check", choices=["intake-search", "intake-update"],
                        required=True, action="append")
    parser.add_argument("--replace", action="store_true", required=True,
                        help="discard both active volumes and runner state")
    args = parser.parse_args(argv)
    for name in ("fixture", "checkpoint", "check"):
        values = getattr(args, name)
        if len(values) != 1:
            parser.error(f"select --{name} exactly once")
        setattr(args, name, values[0])
    return args


@contextmanager
def exclusive(root):
    require(root == root.resolve(strict=True), "use the physical checkout root")
    fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield
    finally:
        os.close(fd)


def check_checkout(root, env):
    def git(*args):
        return run("git", *args, cwd=root, env=env)

    require(git("rev-parse", "--show-toplevel") == str(root), "wrong root")
    require(git("rev-parse", "HEAD") == live.PIN, "wrong fixture revision")
    require(not git("status", "--porcelain"), "dirty fixture")
    store = root.with_name(root.name + "-checkpoints")
    for directory in (store, root / "state"):
        info = directory.lstat()
        require(info.st_uid == os.getuid() and info.st_mode == stat.S_IFDIR | 0o700,
                "need owner-only store and state")
    return store


def milestone(read, number, expected):
    bug = read("view", str(number))["data"]
    require(type(bug["id"]) is int and bug["id"] == number, "wrong view")
    require(bug["target_milestone"] == expected, "wrong milestone")


def exercise(check, restore, number):
    def baseline():
        read = restore()
        intake(read, number)
        milestone(read, number, "---")
        print(f"baseline id={number} status=CONFIRMED milestone=---")
        return read

    with stage("restore and baseline"):
        read = baseline()
    if check == "intake-update":
        try:
            with stage("update"):
                read("update", "--target-milestone", "store-m-4-0", "--", str(number))
            with stage("readback"):
                milestone(read, number, "store-m-4-0")
        finally:
            with stage("cleanup"):
                baseline()


def prepare(root, fixture, store, candidate, env):
    from bzr_live import checkpoint, demo
    from bzr_live.provision import KeyStore
    from bzr_live.scenario import JournalStore, load_scenario
    from bzr_live.verify import canonical
    from payments import ROSA

    binary, _, checksum = candidate
    state = fixture / "state"
    scenario = load_scenario(fixture / "scenarios/canonical")
    print(f"scenario_sha256={scenario.digest}")
    paths = checkpoint.validate_paths("restore", fixture, EVENT, str(store), str(state))
    fingerprint = checkpoint.stack_fingerprint(fixture, state)
    checkpoint.validate_bundle(paths.final, name=EVENT, revision=live.PIN,
                               fingerprint=fingerprint)
    archived = root / "archive"
    checkpoint.extract_runner_archive(paths.final / "runner-state.tar", archived)

    def resolve(directory):
        with JournalStore(directory / "journal/canonical") as journal:
            return canonical.resolve(scenario, journal, EVENT)

    ids = resolve(archived)
    project = demo.compose_project_name(str(fixture))
    address = "127.0.0.1:" + str(demo.endpoint()[1])

    def restore():
        run(Path(sys.executable), "-B", "-m", "bzr_live.demo", "restore", EVENT,
            "--replace", cwd=fixture, env=dict(env, PYTHONPATH=str(fixture / "src")))
        port = run("docker", "compose", "--project-name", project, "--file", "compose.yaml",
                   "port", "bugzilla", "80", cwd=fixture, env=env)
        require(port == address and resolve(state) == ids, "wrong project or journal")
        key = KeyStore(state).actor_key("rosa-marin")
        require(key, "missing actor")

        def read(*args):
            require(live.digest(binary) == checksum, "candidate changed")
            output = run(binary, "--json", "--server-url", f"http://{address}/",
                         "--server-api-key-env", "ROSA_KEY", "--server-email", ROSA,
                         "bug", *args, env=dict(env, ROSA_KEY=key))
            require(live.digest(binary) == checksum, "candidate changed")
            return json.loads(output)

        return read

    return restore, ids[canonical.REPORT]


def main(argv):
    args = options(argv)
    start = time.monotonic()
    print(f"focused check={args.check} boundary={args.checkpoint}")
    try:
        with tempfile.TemporaryDirectory() as tmp, exclusive(args.fixture):
            root = Path(tmp).resolve()
            with stage("candidate"):
                candidate = live.build(root, canonical=True)
                env = live.environment(root, candidate[0])
                del env["BZ_PORT"]
            with stage("fixture revision and private paths"):
                store = check_checkout(args.fixture, env)
            sys.path.insert(0, str(args.fixture / "src"))
            with stage("bundle and archived canonical journal"):
                restore, number = prepare(root, args.fixture, store, candidate, env)
            exercise(args.check, restore, number)
            require(not live.CANCELLED, "cancelled")
    except Exception as error:
        print(f"Focused failure ({type(error).__name__}). Stop writers. Check pin, "
              "port and permissions. Retry restore or prepare a fresh dedicated "
              "checkout per docs/demo-runbook.md.", file=sys.stderr)
        return 1
    finally:
        print(f"duration={time.monotonic() - start:.2f}s")
    print("focused only: passed")
    return 0


if __name__ == "__main__":
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, live.cancel)
    sys.exit(main(sys.argv[1:]))
```

4. Add `python3 -B tests/live/test_focused.py` beside the canonical test in
   `check-shell`. Run it and `python3 -B tests/live/test_canonical.py` for OK.
   Extend controls for missing results, failed readback, cancellation, private
   diagnostics and invalid fixture inputs. With a successful bundle validation
   and a failing archived journal resolver, require no restore command. Move
   resolution after restore to see this test fail. Combine a malformed update
   reply and missing fields on cleanup. Require both failure labels on stderr
   and no raw data. Check restore both on normal return
   and after failure. Apply the mutations above. Run `make lint && make test`
   and `make functional-test` for zero failures before delivery.

5. Document explicit replacement and both preparation paths in the guide.
   Use a fresh private checkout at the pin in `live_test.py`. Run the pinned
   `docs/demo-runbook.md` manual sequence through Intake acceptance and save
   with an unused loopback port and private HOME. Alternatively run its
   `demo prepare` to produce four verified bundles from the same journal.
   Keep the running stack unchanged. Set FIXTURE to its physical root.

```sh
(
set -e
cargo build --locked
export BZR_LIVE_BZR="$PWD/target/debug/bzr"
for check in intake-search intake-update intake-search intake-update; do
  uv run --no-project --python 3.11 python -B tests/live/focused.py \
    --fixture "$FIXTURE" --checkpoint intake-closed --check "$check" --replace
done
)
```

6. Run the same search command with `--checkpoint active-triage-closed`.
   Expect selection failure. With no other writers, append a blank line to
   the disposable .env after saving a private copy, repeat search and expect
   preflight refusal. Restore the copy. Wrap the binary in a private executable
   forwarding to the same candidate and returning failure after a successful
   update. Repeat update and expect failure plus restored baseline. Use the
   runbook cleanup on the disposable project only. Commit the verified changes.

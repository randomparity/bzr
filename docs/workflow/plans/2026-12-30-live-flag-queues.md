# Verify both sides of a request on the release candidate

Protect Bugzilla users from a false work queue (#1529, epic #1514).
Use the existing Python triage launcher to run one new unittest inside
the pinned fixture. The common canonical runner owns admission and invokes
the case before starting its separate release story.

Expected implementation size: 370–650 changed lines (M) — 150–230 probe, 50–110 gate and guidance, 170–310 controls.

## Global Constraints

Use the selected bzr, pinned bzr-live, existing uv Python 3.11 triage and
3.13 canonical environments and local Docker Compose on macOS and Linux.
Keep Rust 1.89.0, the packaged x86_64 Linux executable and both 180-minute
job limits. Add no dependencies or public options.

## File map

Within `tests/live/`, create `flag_queues.py` and `test_flag_queues.py` for
the new proof and controls. Reuse `triage.py` for candidate selection and
isolation, `triage_profile.py` for homes and keys, and the existing
`release_checks.check_writes` for the private checkpoint. Extend `live_test.py`
at selection and `packaged.py` at evidence consumption with `test_packaged.py`.
No ownership migration. Register controls in Makefile check-shell and explain
results in `tests/functional/README.md`. Standalone #1522 stays callable.

## Task 1. Prove the two queues before admitting the recurring replay

One end-to-end case covers the four success criteria of the
[spec](../specs/2026-12-30-live-flag-queues-design.md). A passing command
alone cannot show that a user can act on its answer. Require the correct
open subset to survive both changes on the same binary #1514 will ship.

**Interfaces** — `triage.check(binary, root, *, selected=None, stage=live.stage)` receives
the existing selected tuple (path, version, SHA-256) for this case only.
`flag_queues.exercise(candidate, fixture, env, ids, restore)` runs inside
`release_checks.check_writes(binary, ids, probe, *additional)`. The callable
restores the current project's pre-attachment snapshot or raises.

### Verification

Green command for the focused entries below (run in the checkout) is
`uv run --no-project --python 3.11 python -B tests/live/test_flag_queues.py`
plus `python3 -B tests/live/test_packaged.py` for the last one.

- Mode: focused-test. Queue and transition controls initially lack the probe.
  Observations: #1522 identity, groups, root, clear, blocker and denial,
  notes before and after feedback, raw root and attachment flags, each
  user's default, outgoing and both, then repeat after each write.
  Agreement: compare identities and IDs to fixture constants and aliases.
  Compare queue rows with the observed states, matching timestamps across
  directions and actors. Keep review's timestamp across both trials and
  feedback's timestamp until restoration. Refuse a consistent, later review
  on the second trial alone and a parseable date with a space in place of T.
  Invalidated by: missing, duplicate, unrelated, wrong, malformed, partial or
  reversed rows, missing control, no-op and wrong transition. Flag array order
  has no meaning. Refusal: vary each later view, direction or actor response
  alone, including the second iteration. Use #1522's existing denial and
  missing write controls and #1506's real server contract.
- Mode: focused-test. Rollback controls initially lack the new exercise.
  Observations: initial journal, IDs and baseline, checkpoint save and
  port, then restore, port, journal and baseline after each trial.
  Agreement: preserve bytes, resolved identities, readers and initial flags.
  Invalidated by: changed journal or baseline, failed operation or wrong
  project. Refusal: independently fail save, restore, restored state, or
  a later project mapping. A failed check followed by successful rollback
  still fails. A second error must disclose failed rollback.
- Mode: focused-test. Runner and package controls initially allow a replay
  without queue evidence. Observations: selected build and digest, launcher
  identity and digest, fixture pin, acceptance and completion markers, digest
  after the probe, cleanup, final replay and package result. Agreement:
  use one candidate in separate workspaces with matching evidence.
  Invalidated by: changed executable, wrong pin or boundary, missing or
  repeated evidence, failed exit or cleanup. Refusal: change each later
  observation independently, exercise both build and selected paths, keep
  private noise out of errors, reject absent queue marker even with the
  final package success line. Extend the existing launch and package tests.
- Mode: task-test-not-applicable. No executable consumes operator prose.
  Follow the documented invocation during validation.

### Steps

1. Run the focused commands after adding the controls above. Exercise
   the queue contract with recorded fixture-shaped replies. Start with
   these independently specified good rows. Change one field or reply
   at a time and expect rejection. For the package include the new line
   in good output and omit or duplicate only that line in two failures.

```python
review = dict(flag="review", direction="outgoing", other_party="nonmember@example.test",
              bug_id=4, attachment_id=None, modification_date="2026-12-01T02:00:01Z")
feedback = dict(review, flag="feedback", direction="incoming", attachment_id=8,
                modification_date="2026-12-01T02:00:02Z")
```

2. In `flag_queues.py` compare exact projections and verify the grant or
   clear separately. The probe needs strictly separated instants to test
   order. Capture original dates from the two single-direction queues.

```python
import os
import re
import sys
import unittest
from pathlib import Path

from collision import decode, instant
from live_test import require, run
from release_checks import check_writes
from triage import BOUNDARY as EVENT, DIGEST

MEMBER = "member@example.test"
NONMEMBER = "nonmember@example.test"
SIGNOFF = ("signoff", "?", "operator@example.test", "observer@example.test")


def queues(clients, root, notes, pending, dates):
    for index, client in enumerate(clients):
        other = MEMBER if index else NONMEMBER
        rows = []
        for direction in ("incoming", "outgoing", "both"):
            args = ["bug", "requests"]
            if direction != "incoming":
                args += ["--direction", direction]
            reply = decode(client.read_bytes(args))
            require("error" not in reply and isinstance(reply["schema_version"], str), "invalid envelope")
            require(reply.get("meta", {}).get("truncated", False) is False, "partial")
            data = reply["data"]
            if direction != "both":
                review = (direction == "incoming") == bool(index)
                if review and not pending:
                    require(data == [], "unexpected pending review")
                    continue
                name = "review" if review else "feedback"
                stamp = data[0]["modification_date"]
                require(re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z",
                                     stamp), "wrong UTC time")
                require(dates.setdefault(name, stamp) == stamp, "changed time")
                rows.append(dict(flag=name, direction=direction, other_party=other,
                                 bug_id=root, attachment_id=None if review else notes,
                                 modification_date=stamp))
                expected = rows[-1:]
            else:
                expected = sorted(rows, key=lambda row: instant(row["modification_date"]))
            require(data == expected, "wrong requests")
            for row in data:
                require(type(row["bug_id"]) is int and
                        type(row["attachment_id"]) in (int, type(None)), "invalid ID")
        require(instant(dates["review"]) < instant(dates["feedback"]), "dates not distinct")


def observe(reader, root, notes, transition):
    bug = reader.bug(root, ["id", "flags"])
    require(bug["id"] == root, "wrong bug")
    flags = [(f["name"], f["status"], f["setter"], f.get("requestee")) for f in bug["flags"]]
    expected = [SIGNOFF]
    if transition == "?":
        expected.append(("review", "?", MEMBER, NONMEMBER))
    elif transition == "+":
        expected.append(("review", "+", NONMEMBER, None))
    require(sorted(flags) == sorted(expected), "wrong bug flags")
    attachment, = reader.attachments(root)
    require((attachment["id"], attachment["bug_id"]) == (notes, root), "wrong target")
    return [(f["name"], f["status"], f["setter"], f["requestee"])
            for f in attachment["flags"]]
```

3. Use the fixture's original methods and the existing save/restore helper.
   Rebuild the context on restore. Capture exceptions inside the fixture
   subprocess and report only fixed assertion stages to the parent.

```python
def exercise(candidate, fixture, env, ids, restore):
    from tests.triage_live import TriageLive, ReplayContext, KeyStore, Reference, ServerReader
    from bzr_live.scenario import load_scenario

    state = fixture / "state"
    case = TriageLive()
    root, notes = ids["bug:root"], ids["attachment:notes"]
    url = "http://127.0.0.1:" + env["BZ_PORT"] + "/"
    roles = [Reference("actor", role) for role in ("member", "nonmember")]

    def journal():
        return {p.name: p.read_bytes() for p in (state / "journal/triage").iterdir()}

    def baseline():
        context = ReplayContext(load_scenario("scenarios/triage"), KeyStore(state),
                                bzr_path=env["BZR_LIVE_BZR"], base_url=url, workspace=state)
        case.check_readers(context, ids)
        reader = ServerReader(context, roles[0])
        require(observe(reader, root, notes, "?") == [], "baseline flags")
        return context, reader

    original = journal()
    dates = {}
    for action in ("+", "X"):
        context, reader = baseline()
        clients = [context.client(role) for role in roles]
        dates.pop("feedback", None)
        try:
            case.check_attachment(context, ids)
            for transition in ("?", action):
                if transition != "?":
                    clients[1].write(["bug", "update", "--flag=review" + action], [str(root)])
                require(observe(reader, root, notes, transition) ==
                        [("feedback", "?", NONMEMBER, MEMBER)], "feedback lost")
                queues(clients, root, notes, transition == "?", dates)
        finally:
            restore()
            require(journal() == original, "wrong journal")
            baseline()


class FlagQueues(unittest.TestCase):
    def test_queues(self):
        from tests.triage_live import provision, replay, load_scenario, JournalStore, resolve_ids
        directory = "scenarios/triage"
        scenario = load_scenario(directory)
        self.assertEqual((scenario.digest, scenario.events[-1].name), (DIGEST, EVENT))
        path = Path("state")
        path.mkdir(mode=0o700)
        launcher = Path(os.environ["BZR_LIVE_BZR"])
        binary = Path(os.environ["TRIAGE_BINARY"])
        url = "http://127.0.0.1:" + os.environ["BZ_PORT"] + "/"
        args = [directory, "--bzr", str(launcher), "--base-url", url, "--state-root", str(path)]
        print(run("git", "rev-parse", "HEAD", cwd=Path.cwd()))
        print(run(launcher, "--version", cwd=Path.cwd()))
        self.assertEqual(provision(args), 0)
        self.assertEqual(replay(["replay", *args]), 0)
        self.assertEqual(replay(["verify", "--acceptance", *args]), 0)
        with JournalStore(path / "journal/triage") as store:
            ids = resolve_ids(scenario, store)
        check_writes(binary, ids, sys.modules[__name__])
        print("checked flag queues and rollback")


if __name__ == "__main__":
    sys.path.insert(0, str(Path.cwd()))
    unittest.main()
```

4. Extend `triage.exercise(fixture, env, version, *, queues=False)` and
   `triage.check(binary, root, *, selected=None, stage=live.stage)`. When selected, require
   `selected == (binary, version, checksum)` after version validation and
   pass `queues=selected is not None` to exercise. Use the supplied stage
   callable throughout check so cancellation is shared when invoked as a
   script. Simulate cancellation during startup and require cleanup without
   starting a new probe. Retain digest checks,
   first-use isolation, captured streams, pin, version, acceptance, OK and
   cleanup. Use this command in subprocess.run and add the marker check
   after reading stdout. For the new case expose only fixed labels for
   queue, state and rollback failures. Print such a label to the captured
   stderr before each corresponding operation. On failure attribute the
   stage by matching those exact labels and preserving an earlier failure
   through the restore in finally.

```python
command = ["uv", "run", "--locked", "--python", "3.11", "python", "-B"]
if queues:
    command.append(str(LAUNCHER.with_name("flag_queues.py")))
else:
    command.extend(["-m", "unittest", case])
```

```python
if queues:
    live.require(lines.count("checked flag queues and rollback") == 1, "missing queues")
```

5. In `live_test.live` after build and before fixture setup run the new
   proof in a sibling directory. Keep the original candidate for walkthrough.

```python
if canonical:
    import triage

    with stage("flag queues"):
        isolated = root / "triage"
        isolated.mkdir(mode=0o700)
        triage.check(candidate[0], isolated, selected=candidate, stage=stage)
        require(digest(candidate[0]) == candidate[2], "candidate changed")
    print("flag queues passed and restored", flush=True)
```

6. In `packaged.replay` initialize `queues = 0` before iterating stdout,
   count `queues += last == "flag queues passed and restored"` and require
   `queues == 1` alongside the existing matched digest and final marker.
   Under Makefile check-shell add `python3 -B tests/live/test_flag_queues.py`
   after the existing live tests. check-release-workflow runs the package suite.
   In the canonical replay guide explain that uv also needs Python 3.11,
   and to expect the queue marker after the separate triage cleanup.
7. Run the two focused commands and expect OK. Change one response at a time
   to let an unrelated flag or broken rollback through and confirm the controls
   fail before restoring the correct implementation. Run
   `uv run --no-project --python 3.11 python -B tests/live/test_triage.py`
   and the other affected offline suites. Require OK.
8. Review the diff and run `make lint && make test` before committing.
   Run `make functional-test` with the verified 5.0 image and require no
   failures. After `cargo build --locked --release`, set `binary` to the
   resulting executable's absolute path (default native layout uses
   `binary="$PWD/target/release/bzr"`). Run
   `python3 -B tests/live/test_triage.py "$binary"` for the two
   detected controls, and inject an incorrect queue in a disposable launch.
   Confirm failure, rollback and cleanup. Verify
   `BZR_LIVE_BZR="$binary" make live-canonical` passes both
   triage and the four canonical boundaries before `live-canonical passed`.
   Retain only safe results and inspect cleanup of run-owned projects.

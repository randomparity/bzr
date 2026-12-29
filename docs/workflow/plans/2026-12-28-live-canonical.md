# Run the canonical replay

Prove #1518 on the selected executable. The Python runner owns isolation and
acceptance sequencing. A Python helper in the pinned fixture checks live replies.
Make and GitHub Actions invoke that same runner.

Expected implementation size: 370–565 changed lines (M) — runner 105–150, probes 105–160, tests 105–175, wiring and guide 55–80

## Global Constraints

Use the existing local macOS or Linux Docker setup from ADR 0293, uv with
Python 3.13 for fixture reads, Rust 1.89.0 for builds and Ubuntu 24.04 for CI.
Retain the CLI, functional matrix, advisory smoke and publication workflows.
Use the same full fixture commit as smoke. Keep fixture state and keys private.

## File map

Extend `tests/live/live_test.py` for binary selection and stage orchestration.
Add `tests/live/release_checks.py` to read the verified journal, query the CLI
and call `tests/live/payments.py`. Add `tests/live/test_canonical.py` for
offline controls, register it and the target in `Makefile`, and document the
command in `tests/functional/README.md`. Add `.github/workflows/live-canonical.yml`.
Keep the smoke entry and its caller intact. No migration or retired paths.

## Task 1. Prove one uninterrupted release

### Interfaces

The Make target runs `live_test.py canonical`. Its `walkthrough(fixture, env, candidate)`
uses the existing private project and runs the helper with the event and prior
payments IDs. The job consumes the same exit status.

### Verification

- Mode: focused-test. `python3 -B tests/live/test_canonical.py` initially lacks
  the runner and probes. Expect OK after adding them. Remove one boundary or
  accept a wrong marker, a short report, truncated rows or reversed sign-off
  evidence in turn. The corresponding case must fail. Restore each change.
- Mode: focused-test. `make live-canonical` initially lacks a target. Expect four
  strict results, six observed grants, 301 bugs, 1,396 events, payment checks,
  cleanup and success. Test a matching absolute executable and a failing intake
  search using the controls below. Expect safe failure before triage. Run
  `make live-test` for both smoke checks. Observe no surviving run resources.
- Mode: focused-test. `python3 -B tests/live/test_canonical.py` checks workflow
  schedule, manual trigger, timeout and target. Expect failure without the
  workflow and OK after adding it. Run `make check-actionlint check-zizmor`.
- Mode: task-test-not-applicable. Human recovery guidance has no parser.
  Execute the documented commands above.

### Steps

1. Write the offline controls in `tests/live/test_canonical.py`. Observe red.

```python
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import live_test as live
from release_checks import checked_rows, signed, resolved

DIGEST = "c" * 64


class CanonicalTest(unittest.TestCase):
    def test_runner(self):
        expected = [
            ("intake-closed", 722),
            ("active-triage-closed", 998),
            ("release-blocker-analysis-closed", 1130),
            ("post-release-cleanup-closed", 1174),
        ]
        self.assertEqual(list(live.STOPS.items()), expected)
        for event, minimum in expected:
            report = f"verify: {minimum} checks, 0 divergences, 0 unverifiable"
            marker = f"acceptance passed: canonical {event} {DIGEST}"
            good = report + "\n" + marker
            live.accepted(good, event, DIGEST)
            for bad in (
                marker, report, good + "\n" + marker, good + "x",
                good.replace(str(minimum), str(minimum - 1)),
                good.replace("0 divergences", "1 divergences"),
                good.replace("0 unverifiable", "1 unverifiable"),
            ):
                with self.assertRaises(RuntimeError):
                    live.accepted(bad, event, DIGEST)

    def test_reads(self):
        item = {"id": 1}
        good = {"meta": {"truncated": False}, "data": [item]}
        self.assertEqual(checked_rows(good), {1: item})
        for bad in (dict(good, data=[item, item]), dict(good, meta={"truncated": True}),
                    dict(good, data=[{"id": True}])):
            with self.assertRaises(RuntimeError):
                checked_rows(bad)
        bug = {"status": "CONFIRMED", "flags": [{"name": "signoff", "status": "+"}]}
        signed(bug)
        for bad in (dict(bug, status="RESOLVED"), dict(bug, flags=[])):
            with self.assertRaises(RuntimeError):
                signed(bad)
        history = [
            {"field": "flagtypes.name", "new_value": "signoff+", "when": "2026-12-25T00:00:01Z"},
            {"field": "resolution", "new_value": "FIXED", "when": "2026-12-25T00:00:02Z"},
        ]
        resolved(history)
        with self.assertRaises(RuntimeError):
            resolved(history[:1])
        history[0]["when"] = "2026-12-25T00:00:03Z"
        with self.assertRaises(RuntimeError):
            resolved(history)

        history[0]["when"] = "2026-12-25T00:00:01-05:00"
        with self.assertRaises(RuntimeError):
            resolved(history)
        with self.assertRaises(ValueError):
            resolved([dict(row, when="?") for row in history])
        with self.assertRaises(RuntimeError):
            checked_rows(dict(good, data=[dict(item, depth=True)]))

    def test_privacy(self):
        for label in ("payments", "links"):
            response = subprocess.CompletedProcess([], 1, b"private", label.encode()+b"\nsecret")
            with patch("subprocess.run", return_value=response):
                with self.assertRaisesRegex(RuntimeError, "^" + label + "$"):
                    live.run("uv", probe=True)
                with self.assertRaisesRegex(RuntimeError, "^candidate exited 1$"):
                    live.run(Path("private\nname"), "--version")

    def test_stop(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / "bzr"
            binary.touch()
            answers = [DIGEST, "", "", "verify: 722 checks, 0 divergences, 0 unverifiable\nwrong"]
            with patch("live_test.run", side_effect=answers) as commands:
                with self.assertRaisesRegex(RuntimeError, "marker"):
                    live.walkthrough(Path(folder), {"BZ_PORT": "1234"},
                                     (binary, "", live.digest(binary)))
                calls = [c.args for c in commands.call_args_list]
                self.assertEqual(len(calls), 4)
                self.assertIn("replay", calls[2])
                self.assertIn("--acceptance", calls[3])

    def test_package(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "bzr"
            path.write_bytes(b"sample")
            with patch.dict(os.environ, BZR_LIVE_BZR=str(path)):
                with patch("live_test.run", side_effect=["a"*40, "bzr 1-dev (aaaaaaaa)", "a"*8]):
                    self.assertEqual(live.build(Path(directory), True)[0], path)
                with self.assertRaises(RuntimeError):
                    live.build(Path(directory))

    def test_job(self):
        job = (live.ROOT / ".github/workflows/live-canonical.yml").read_text()
        for line in ("  workflow_dispatch:", "    - cron: '17 5 * * 0'",
                     "    timeout-minutes: 180", "          make live-canonical 2>&1 | tee -a \"$GITHUB_STEP_SUMMARY\""):
            self.assertIn(line, job.splitlines())
        self.assertNotIn("pull_request", job)
        self.assertNotIn("continue-on-error", job)


if __name__ == "__main__":
    unittest.main()
```

2. Extend `tests/live/live_test.py`. Move the existing install block from
   `install = root / "candidate"` through `binary = install / "bin/bzr"` into
   `def install_candidate(root):` with `return binary`. In `build(root, canonical=False)`
   replace the rejection and moved block with this selection, retaining identity checks.

```python
    if "BZR_LIVE_BZR" in os.environ:
        require(canonical, "unset BZR_LIVE_BZR to test this checkout")
        binary = Path(os.environ["BZR_LIVE_BZR"])
        require(binary.is_absolute(), "supply an absolute candidate path")
    else:
        binary = install_candidate(root)
```

Give `run` a final `probe=False` keyword and replace the return-code check.
Accept only a known marker from the private helper.

```python
    if result.returncode:
        if probe:
            for line in reversed(result.stderr.splitlines()):
                if line in PROBES:
                    raise RuntimeError(line.decode())
        name = "candidate" if isinstance(args[0], Path) else args[0]
        raise RuntimeError(f"{name} exited {result.returncode}")
```

Insert before `live`.

```python
PROBES = {b"intake", b"assignment", b"history", b"payments", b"links", b"tracker",
          b"moves", b"journal", *(f"open grant {i}".encode() for i in range(1, 7))}
STOPS = {
    "intake-closed": 722,
    "active-triage-closed": 998,
    "release-blocker-analysis-closed": 1130,
    "post-release-cleanup-closed": 1174,
}


def accepted(output, event, checksum):
    lines = output.splitlines()
    require(len(lines) == 2, "incomplete or ambiguous verification")
    report = re.fullmatch(r"verify: ([0-9]{1,8}) checks, 0 divergences, 0 unverifiable", lines[0])
    require(report and int(report[1]) >= STOPS[event], "coverage or verification failure")
    marker = f"acceptance passed: canonical {event} {checksum}"
    require(lines[1] == marker, "wrong acceptance marker")
    print(lines[0], marker, flush=True)


def walkthrough(fixture, env, candidate):
    binary, _, checksum = candidate
    base = "http://127.0.0.1:" + env["BZ_PORT"] + "/"
    args = ["scenarios/canonical", "--state-root", "state", "--base-url", base, "--bzr", binary]
    helper = ROOT / "tests/live/release_checks.py"

    def python(*parts):
        require(digest(binary) == checksum, "candidate changed")
        result = run("uv", "run", "--locked", "--python", "3.13", "python", "-B",
                     *parts, cwd=fixture, env=env, probe=parts[0] == helper)
        require(digest(binary) == checksum, "candidate changed")
        return result

    with stage("canonical scenario"):
        scenario_hash = python(helper, "scenario")
        require(re.fullmatch("[0-9a-f]{64}", scenario_hash), "invalid scenario")
        print(f"scenario_sha256={scenario_hash} bugs=301 events=1396", flush=True)
    with stage("provision"):
        python("-m", "bzr_live.provision", *args)
    before = ""
    completed = []
    for event in STOPS:
        through = [*args, "--through", event]
        with stage(event + " replay"):
            python("-m", "bzr_live.replay", "resume" if completed else "replay", *through)
        with stage(event + " strict acceptance"):
            output = python("-m", "bzr_live.replay", "verify", "--acceptance", *through)
            accepted(output, event, scenario_hash)
        checks = ("intake search", "triage assignment and history",
                  "links, payments and open sign-offs", "payments and tracker histories")
        with stage(event + " " + checks[len(completed)]):
            result = python(helper, event, scenario_hash, before)
            if event == "release-blocker-analysis-closed":
                require(re.fullmatch(r"checked( [1-9][0-9]*){37}", result), "missing analysis")
                before = result[8:]
                print("payments 37/0, six open sign-offs", flush=True)
            else:
                require(result == "checked", "missing checks")
            if event == "post-release-cleanup-closed":
                print("payments 27/10, six resolved trackers", flush=True)
            completed.append(event)
    require(len(completed) == 4 and before, "incomplete walkthrough")
```

Change signatures to `live(root, canonical=False)` and `main(canonical=False)`.
Pass `canonical` to `build(root, canonical)` and `live(root, canonical)`.
Replace the scenario and exercise block, final success print and exit respectively.

```python
        if canonical:
            walkthrough(fixture, env, candidate)
        else:
            with stage("scenario"):
                expected = scenario(fixture, env)
            exercise(make, candidate, expected)
```

```python
    print("live-canonical passed" if canonical else "live-test passed")
```

```python
    if sys.argv[1:] not in ([], ["canonical"]):
        sys.exit("expected no argument or canonical")
    sys.exit(main(sys.argv[1:] == ["canonical"]))
```

3. Add `tests/live/release_checks.py`. Only the parent publishes output.
   The pinned fixture owns the scenario fold and journal validation.

```python
from datetime import datetime
import json
import os
import subprocess
import sys
from pathlib import Path

from live_test import require


def checked_rows(reply):
    require(reply["meta"]["truncated"] is False, "partial result")
    rows = reply["data"]
    require(isinstance(rows, list), "expected records")
    by_id = {}
    for row in rows:
        number = row["id"]
        require(type(number) is int and number not in by_id, "invalid or duplicate ID")
        if "depth" in row:
            require(type(row["depth"]) is int, "invalid depth")
        by_id[number] = row
    return by_id


def signed(bug):
    require(bug["status"] in ("CONFIRMED", "IN_PROGRESS") and not bug.get("resolution"),
            "tracker already resolved")
    flags = [f["status"] for f in bug["flags"] if f["name"] == "signoff"]
    require(flags == ["+"], "missing sign-off")


def resolved(history):
    def time(field, value):
        matches = [row["when"] for row in history
                   if (row["field"], row["new_value"]) == (field, value)]
        require(len(matches) == 1, "missing or repeated history")
        require(isinstance(matches[0], str) and matches[0], "missing time")
        instant = datetime.fromisoformat(matches[0].replace("Z", "+00:00"))
        require(instant.tzinfo is not None, "time zone missing")
        return instant

    require(time("flagtypes.name", "signoff+") <= time("resolution", "FIXED"),
            "reversed sign-off")


def grants(scenario, trackers, read, base, binary):
    seen = set()
    for event in scenario.events:
        alias = event.name.removeprefix("grant-signoff-")
        if alias not in trackers or event.name == alias:
            continue
        print(f"open grant {len(seen)+1}", file=sys.stderr)
        subprocess.run([sys.executable, "-m", "bzr_live.replay", "resume", "scenarios/canonical",
                        "--base-url", base, "--state-root", "state", "--bzr", binary,
                        "--through", event.name], capture_output=True, check=True)
        bug = read("view", str(trackers[alias]))["data"]
        require(bug["id"] == trackers[alias], "wrong tracker")
        signed(bug)
        seen.add(alias)
    require(len(seen) == 6, "missing tracker")


def main():
    import payments
    from bzr_live.provision import KeyStore
    from bzr_live.scenario import JournalStore, load_scenario
    from bzr_live.verify import canonical
    from bzr_live.verify.expected import fold, link_edges, reachable
    from bzr_live.verify.runner import split_at

    scenario = load_scenario("scenarios/canonical")
    event = sys.argv[1]
    if event == "scenario":
        require(len(scenario.events) == 1396, "wrong event count")
        require(sum(e.action == "bug.create" for e in scenario.events) == 301, "wrong bug count")
        print(scenario.digest)
        return
    require(scenario.digest == sys.argv[2], "scenario changed")
    print("journal", file=sys.stderr)
    with JournalStore(Path("state/journal/canonical")) as store:
        ids = canonical.resolve(scenario, store, event)
    binary = Path(os.environ["BZR_LIVE_BZR"])
    port = int(os.environ["BZ_PORT"])
    base = f"http://127.0.0.1:{port}/"
    key = KeyStore("state").actor_key("rosa-marin")
    if not key:
        raise RuntimeError("missing actor")

    def read(*args):
        command = [binary, "--json", "--server-url", base, "--server-api-key-env", "ROSA_KEY",
                   "--server-email", payments.ROSA, "bug", *args]
        result = subprocess.run(command, capture_output=True, check=True,
                                env={**os.environ, "ROSA_KEY": key})
        return json.loads(result.stdout)

    if event == "intake-closed":
        print("intake", file=sys.stderr)
        rows = checked_rows(read("search", "shows the list price"))
        require(set(rows) == {ids[canonical.REPORT]}, "wrong report")
        require(rows[ids[canonical.REPORT]]["status"] == "CONFIRMED", "wrong status")
    elif event == "active-triage-closed":
        print("assignment", file=sys.stderr)
        number = ids[canonical.CART]
        bug = read("view", str(number))["data"]
        fields = {"assigned_to": "priya-raman@harborline.test", "status": "IN_PROGRESS",
                  "target_milestone": "store-m-4-0"}
        require(bug["id"] == number and fields.items() <= bug.items(), "wrong assignment")
        print("history", file=sys.stderr)
        changes = {(r["field"], r["new_value"]) for r in read("history", str(number))["data"]}
        require(fields.items() <= changes and ("keywords", "data-loss") in changes, "triage")
    else:
        trackers = {a: ids[a] for a in canonical.TRACKERS}
        print("payments", file=sys.stderr)
        groups = [{ids[a] for a in aliases} for aliases in canonical.PAYMENTS[event]]
        payments.query(binary, port, key, groups)
        four, next_release = groups
        if event == payments.ANALYSIS:
            require(len(four) == 37 and not next_release, "wrong payments baseline")
            print("links", file=sys.stderr)
            bugs = fold(split_at(scenario, event)[0]).bugs
            hops = reachable(link_edges(bugs), canonical.STOREFRONT)
            expected = {ids[a]: d for a, d in hops.items() if d <= 3}
            root = ids[canonical.STOREFRONT]
            rows = checked_rows(read("links", "--recursive", "--depth", "3", str(root)))
            require({i: r["depth"] for i, r in rows.items()} == expected, "wrong walk")
            require(expected[ids[canonical.EXPORT]] == 3, "missing export")
            grants(scenario, trackers, read, base, binary)
            print("checked", *sorted(four))
            return
        print("moves", file=sys.stderr)
        prior = set(map(int, sys.argv[3].split()))
        require(prior == {ids[a] for a in canonical.PAYMENTS[payments.ANALYSIS][0]}, "ID drift")
        payments.check_moves(prior, four, next_release)
        require(len(ids) == 301 and len(trackers) == 6, "incomplete journal")
        print("tracker", file=sys.stderr)
        for number in trackers.values():
            bug = read("view", str(number))["data"]
            require((bug["id"], bug["status"], bug["resolution"]) == (number, "RESOLVED", "FIXED"),
                    "tracker resolution")
            resolved(read("history", str(number))["data"])
    print("checked")


if __name__ == "__main__":
    main()
```

4. Add the test invocation to `check-shell` beside the other Python checks.
   Add this target beside `live-test`.

```make
.PHONY: live-canonical
live-canonical: ## Run the complete pinned release replay
	python3 -B tests/live/live_test.py canonical
```

5. Add `.github/workflows/live-canonical.yml`. Use the existing smoke pins,
   verified against latest releases for actions/checkout, astral-sh/setup-uv
   and astral-sh/uv. A failed command must fail the job.

```yaml
name: Canonical release replay
on:
  schedule:
    - cron: '17 5 * * 0'
  workflow_dispatch:

permissions:
  contents: read

jobs:
  replay:
    runs-on: ubuntu-24.04
    timeout-minutes: 180
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1  # v7.0.1
        with:
          persist-credentials: false
      - uses: astral-sh/setup-uv@36300bab3f61b84e19f32b6bd26b7897f3c7e951  # v10.4.2
        with:
          version: '0.14.0'
          checksum: 5ef099434875a9c9178db4c6d058b829f9b0619aaf9258ee38dec848acc216b9
          enable-cache: false
      - name: Install build prerequisites
        run: |
          set -euo pipefail
          sudo apt-get update
          sudo apt-get install -y libdbus-1-dev pkg-config
          rustup toolchain install
      - name: Replay and verify
        run: |
          set -euo pipefail
          make live-canonical 2>&1 | tee -a "$GITHUB_STEP_SUMMARY"
```

6. Extend the live guide with the commands, Python 3.13 prerequisite, success
   evidence, timeout and same-revision reproduction from a new project. Explain
   that no restore or resume of an interrupted test qualifies.
7. Format with `ruff format tests/live/live_test.py tests/live/release_checks.py tests/live/test_canonical.py`.
   Expect no findings from `ruff check tests/live`, `ty check --extra-search-path "$LIVE/src" tests/live`
   with LIVE set to the pinned bzr-live directory, the focused checks above
   and `make lint && make test`. Inspect the diff and commit.
8. Run `make functional-test`, `make live-test`, and `make live-canonical`.
   Exercise the explicit path on the same commit. For a failing intake run use
   a private executable control that substitutes empty data only for the
   list-price search. Set REAL to the absolute path produced by `cargo build --locked --release`
   when creating the control, embedding its quoted literal path because the
   test strips host variables. Do not commit the control.

```bash
#!/bin/bash
set -euo pipefail
case "$*" in
  *"bug search shows the list price"*) echo '{"data":[],"meta":{"truncated":false}}' ;;
  *) exec "$REAL" "$@" ;;
esac
```

Run `BZR_LIVE_BZR="$control" make live-canonical` and expect a failed intake
read and cleanup. Check that only safe summaries appear. For each run, verify
the printed project is absent from `docker compose ls --all`. Inspect leftovers
only by their recorded project name. Stop at failed verification and diagnose.

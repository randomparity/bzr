"""Check the verified boundary as Rosa in the private fixture environment."""

import json
import os
import subprocess
import sys
from datetime import datetime
from pathlib import Path

import blockers
import collision
import installed
import query_diff
import receipts
import reporting
import undo
from live_test import digest, require, run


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
    require(bug["status"] in ("CONFIRMED", "IN_PROGRESS"), "tracker already resolved")
    require("resolution" in bug and bug["resolution"] in (None, ""), "open resolution")
    flags = [f["status"] for f in bug["flags"] if f["name"] == "signoff"]
    require(flags == ["+"], "missing sign-off")


def resolved(history):
    def time(field, value):
        matches = [
            row["when"] for row in history if (row["field"], row["new_value"]) == (field, value)
        ]
        require(len(matches) == 1, "missing or repeated history")
        require(isinstance(matches[0], str) and matches[0], "missing time")
        instant = datetime.fromisoformat(matches[0].replace("Z", "+00:00"))
        require(instant.tzinfo is not None, "time zone missing")
        return instant

    require(
        time("flagtypes.name", "signoff+") <= time("resolution", "FIXED"),
        "reversed sign-off",
    )


def resume(base, binary, event):
    command = [sys.executable, "-m", "bzr_live.replay", "resume", "scenarios/canonical"]
    command.extend(["--base-url", base, "--bzr", binary, "--through", event])
    subprocess.run(command, capture_output=True, check=True)


def grants(scenario, trackers, read, base, binary):
    # Bugzilla can return tied history records in either order. Read each open
    # tracker while the journal ends at the grant, before the next event closes it.
    seen = set()
    for event in scenario.events:
        alias = event.name.removeprefix("grant-signoff-")
        if alias not in trackers or event.name == alias:
            continue
        print(f"open grant {len(seen) + 1}", file=sys.stderr)
        resume(base, binary, event.name)
        bug = read("view", str(trackers[alias]))["data"]
        require(bug["id"] == trackers[alias], "wrong tracker")
        signed(bug)
        seen.add(alias)
    require(len(seen) == 6, "missing tracker")


def intake(read, number):
    rows = checked_rows(read("search", "shows the list price"))
    require(set(rows) == {number}, "wrong report")
    require(rows[number]["status"] == "CONFIRMED", "wrong status")


def triage(read, number):
    print("assignment", file=sys.stderr)
    bug = read("view", str(number))["data"]
    fields = {
        "assigned_to": "priya-raman@harborline.test",
        "status": "IN_PROGRESS",
        "target_milestone": "store-m-4-0",
    }
    require(bug["id"] == number and fields.items() <= bug.items(), "wrong assignment")
    print("history", file=sys.stderr)
    changes = {(r["field"], r["new_value"]) for r in read("history", str(number))["data"]}
    require(fields.items() <= changes and ("keywords", "data-loss") in changes, "triage history")


def duplicates(candidate, fixture, env, ids):
    """Check the photo pair before the original reopens later in the replay."""
    source = ids["reviews-my-review-photo-is-sideways"]
    original = ids["reviews-photo-upload-rotates-portrait-pi"]
    require(
        all(type(i) is int and i > 0 for i in (source, original)) and source != original,
        "duplicates journal",
    )
    run_as_rosa = collision.actor(candidate, fixture / "state", env, "rosa-marin")
    expected = dict(
        id=original,
        summary="Photo upload rotates portrait pictures sideways",
        status="RESOLVED",
        resolution="FIXED",
    )
    for option, value in (("--summary", "My review photo is sideways"), ("--id", str(source))):
        reason = "duplicates " + option[2:]
        rows = run_as_rosa("bug", "possible-duplicates", option, value)
        require(isinstance(rows, list), reason)
        for row in rows:
            require(isinstance(row, dict) and expected.keys() <= row.keys(), reason)
            for field in ("summary", "status"):
                require(isinstance(row[field], str) and row[field], reason)
            require(isinstance(row["resolution"], str), reason)
        numbers = [row["id"] for row in rows]
        require(all(type(i) is int and i > 0 for i in numbers), reason)
        require(source not in numbers and len(numbers) == len(set(numbers)), reason)
        require(any(expected.items() <= row.items() for row in rows), reason)
    empty = run_as_rosa("bug", "possible-duplicates", "--summary", "bzrnomatchphotocontrol")
    require(empty == [], "duplicates empty control")
    return "duplicates"


def check_writes(binary, ids, probe, *additional):
    from bzr_live.demo import compose_project_name

    fixture = Path.cwd()
    store = fixture.with_name(fixture.name + "-checkpoints")
    project = compose_project_name(str(fixture))

    def checkpoint(action):
        run(
            Path(sys.executable),
            "-B",
            "scripts/checkpoint",
            action,
            probe.EVENT,
            "--store",
            store,
            "--runner-state",
            fixture / "state",
            cwd=fixture,
        )
        address = run(
            "docker", "compose", "--project-name", project, "port", "bugzilla", "80", cwd=fixture
        )
        require(address == "127.0.0.1:" + os.environ["BZ_PORT"], "wrong project")

    print(probe.__name__, "checkpoint", file=sys.stderr)
    store.mkdir(mode=0o700, exist_ok=True)
    checkpoint("save")
    candidate = (binary, "", digest(binary))

    def restore():
        checkpoint("restore")

    for check in (probe, *additional):
        print(check.__name__, "baseline", file=sys.stderr)
        check.exercise(candidate, fixture, os.environ, ids, restore)
    return restore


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
        require(
            sum(e.action == "bug.create" for e in scenario.events) == 301,
            "wrong bug count",
        )
        print(scenario.digest)
        return
    require(scenario.digest == sys.argv[2], "scenario changed")
    print("journal", file=sys.stderr)
    with JournalStore(Path("state/journal/canonical")) as store:
        boundary = collision.EVENT if event == "blockers" else event
        ids = canonical.resolve(scenario, store, boundary)
    binary = Path(os.environ["BZR_LIVE_BZR"])
    port = int(os.environ["BZ_PORT"])
    base = f"http://127.0.0.1:{port}/"
    if event == "blockers":
        candidate = (binary, "", digest(binary))
        reader = collision.actor(candidate, Path("state"), os.environ, "rosa-marin")
        blockers.traversal(reader, ids, lambda name: resume(base, binary, name))
        return
    key = KeyStore("state").actor_key("rosa-marin")
    if not key:
        raise RuntimeError("missing actor")

    env = {**os.environ, "ROSA_KEY": key}

    def read(*args):
        command = [binary, "--json", "--server-url", base, "--server-api-key-env", "ROSA_KEY"]
        command.extend(["--server-email", payments.ROSA, "bug", *args])
        result = subprocess.run(command, capture_output=True, check=True, env=env)
        return json.loads(result.stdout)

    if event == "intake-closed":
        print("intake", file=sys.stderr)
        intake(read, ids[canonical.REPORT])
    elif event == collision.EVENT:
        triage(read, ids[canonical.CART])
        print("duplicates", file=sys.stderr)
        candidate = (binary, "", digest(binary))
        result = duplicates(candidate, Path.cwd(), os.environ, ids)
        require(result == "duplicates", "missing duplicates check")
        check_writes(binary, ids, collision, undo)
        print("checked duplicates collision undo")
        return
    else:
        trackers = {a: ids[a] for a in canonical.TRACKERS}
        print("payments", file=sys.stderr)
        groups = [{ids[a] for a in aliases} for aliases in canonical.PAYMENTS[event]]
        payments.query(binary, port, key, groups)
        four, next_release = groups
        candidate = (binary, "", digest(binary))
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
            restore = check_writes(binary, ids, receipts)
            token, marker = query_diff.exercise(candidate, Path.cwd(), env, ids, restore)
            require(marker == "visibility", "query visibility")
            name = installed.exercise(binary, env, ids, scenario, event)
            baseline = reporting.exercise(binary, env, ids, scenario, event)
            grants(scenario, trackers, read, base, binary)
            print(
                "checked receipts snapshots", marker, name, "reports",
                baseline, token, *sorted(four)
            )
            return
        print("moves", file=sys.stderr)
        baseline, token, *before = sys.argv[3].split()
        prior = set(map(int, before))
        require(
            prior == {ids[a] for a in canonical.PAYMENTS[payments.ANALYSIS][0]},
            "ID drift",
        )
        payments.check_moves(prior, four, next_release)
        require(len(ids) == 301 and len(trackers) == 6, "incomplete journal")
        print("tracker", file=sys.stderr)
        histories = {}
        for number in trackers.values():
            bug = read("view", str(number))["data"]
            require(
                (bug["id"], bug["status"], bug["resolution"]) == (number, "RESOLVED", "FIXED"),
                "tracker resolution",
            )
            histories[number] = read("history", str(number))["data"]
            resolved(histories[number])
        name = installed.exercise(binary, env, ids, scenario, event, histories=histories)
        reports = reporting.exercise(binary, env, ids, scenario, event, prior=baseline)
        print("query comparisons", file=sys.stderr)
        result = query_diff.compare(candidate, Path.cwd(), env, ids, (scenario, token))
        print("checked", result, name, reports)
        return
    print("checked")


if __name__ == "__main__":
    try:
        main()
    except RuntimeError as error:
        sys.exit(str(error))

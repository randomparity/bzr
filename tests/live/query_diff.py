"""Check complete saved queries across one canonical cleanup and a private swap."""

import hashlib
import json
import re
import subprocess
import sys

import collision
import receipts
from live_test import require
from receipts import NEW, OLD, exact

COMMENT = "Rechecked the payment after the milestone swap."


def profile(candidate, fixture, env, *, baseline, reader=False):
    from payments import ROSA

    binary, _, _ = candidate
    login, email, variable = "rosa", ROSA, "ROSA_KEY"
    if reader:
        from bzr_live.provision import KeyStore

        key = KeyStore(fixture / "state").actor_key("chloe-martin")
        if not key:
            raise RuntimeError("missing actor")
        env = dict(env, CHLOE_KEY=key)
        del env["ROSA_KEY"]
        login, email, variable = "chloe", "chloe-martin@harborline.test", "CHLOE_KEY"
    home = fixture.parent / ("reader" if reader else "queries")
    config = home / "config.toml"
    server = f"http://127.0.0.1:{int(env['BZ_PORT'])}"

    def run(*args, invalid=False):
        result = subprocess.run(
            [binary, "--config", config, "--json", "--yes", "--no-input", *args],
            env=dict(env, HOME=str(home)),
            capture_output=True,
        )
        if invalid:
            require(result.returncode == 7 and not result.stdout, "expected refusal")
            try:
                reply = collision.decode(result.stderr.splitlines()[-1])
                require("data" not in reply and reply["error"]["type"] == "input", "wrong refusal")
                exact(reply["error"]["exit_code"], 7)
            except (ValueError, KeyError, IndexError, TypeError):
                raise RuntimeError("invalid refusal") from None
            return None
        require(result.returncode == 0, "command failed")
        reply = collision.decode(result.stdout)
        if reader and "--explain-left" in args:
            require(not result.stderr and reply.keys() == {"schema_version", "data"}, "disclosure")
            require(re.fullmatch(r"[0-9]+[.][0-9]+[.][0-9]+", reply["schema_version"]), "version")
        collision.lookup_success(reply, result.stderr)
        require(reply.get("meta", {}).get("truncated", False) is False, "partial reply")
        return reply["data"]

    if baseline is None:
        home.mkdir(mode=0o700)
        run(
            "config",
            "set-server",
            login,
            "--url",
            server,
            "--api-key-env",
            variable,
            "--email",
            email,
        )
    else:
        require(fingerprint(home) == baseline, "changed baseline")
    identity = run("whoami")
    require(identity["name"] == email and identity["auth_mode"] == "api_key", "wrong actor")
    return run, home, server


def fingerprint(home):
    files = (home / name for name in ("config.toml", OLD, NEW))
    return hashlib.sha256(
        b"".join(hashlib.sha256(p.read_bytes()).digest() for p in files)
    ).hexdigest()


def filters(name):
    return "--product", "payments", "--target-milestone", name


def direct(run, name, expected):
    rows = run(
        "bug",
        "list",
        *filters(name),
        "--paginate",
        "--limit",
        "5",
        "--fields",
        "id,last_change_time",
    )
    require(isinstance(rows, list), "missing rows")
    exact([row["id"] for row in rows], sorted(expected))
    for row in rows:
        stamp = row["last_change_time"]
        utc = collision.instant(stamp).isoformat(timespec="seconds").replace("+00:00", "Z")
        require(stamp.endswith("Z") and stamp == utc, "expected UTC seconds")
    return {row["id"]: row["last_change_time"] for row in rows}


def capture(profile_data, name, path, expected):
    run, _, server = profile_data
    times = direct(run, name, expected)
    exact(run("query", "snapshot", name, path), {"count": len(times)})
    snapshot = collision.decode(path.read_bytes())
    captured = snapshot["captured_at"]
    require(type(captured) is int and 0 <= captured < 2**64, "invalid capture time")
    rows = [dict(id=i, last_change_time=t) for i, t in times.items()]
    query = dict(kind="list", product=["payments"], limit=3, target_milestone=[name])
    exact(
        snapshot,
        dict(
            version=1,
            complete=True,
            name=name,
            server=server,
            query=query,
            captured_at=captured,
            count=len(rows),
            bugs=rows,
        ),
    )
    return times


def differences(before, after, targets):
    changes = []
    for i in sorted(before.keys() & after.keys()):
        if i in targets:
            require(collision.instant(after[i]) > collision.instant(before[i]), "stale time")
            changes.append(dict(id=i, before=before[i], after=after[i]))
        else:
            require(before[i] == after[i], "undeclared change")
    return dict(
        entered=sorted(after.keys() - before.keys()),
        left=sorted(before.keys() - after.keys()),
        changed=changes,
    )


def incomplete(run, home):
    original = collision.decode((home / OLD).read_bytes())
    for copy in (dict(original, complete=False), dict(original, bugs=original["bugs"][:-1])):
        path = home / "bad"
        path.write_text(json.dumps(copy))
        run("query", "compare", OLD, path, invalid=True)


def swap(profile_data, targets, original, observed):
    from payments import ROSA

    run, home, _ = profile_data
    entered, left, edited = targets
    run("bug", "update", str(entered), "--target-milestone", NEW)
    path = home / "control"
    before = capture(profile_data, OLD, path, original.keys() - {entered})
    run("bug", "update", str(entered), "--target-milestone", OLD)
    run("bug", "update", str(left), "--target-milestone", NEW)
    run("comment", "add", str(edited), "--body", COMMENT)
    after = direct(run, OLD, original.keys() - {left})
    old, history, comments = observed[edited]
    bug, current, notes = collision.observe(run, edited)
    exact(current, history)
    exact([old["last_change_time"], bug["last_change_time"]], [before[edited], after[edited]])
    note = collision.addition(comments, notes)
    exact([note["bug_id"], note["text"], note["creator"]], [edited, COMMENT, ROSA])
    expected = differences(before, after, {edited})
    exact(run("query", "compare", OLD, path), expected)


def restrict(run, read, path, number):
    target = str(number)
    group = "partner-restricted"
    run("bug", "update", target, "--groups-add", group)
    bug = run("bug", "view", target)
    exact([bug["id"], bug["groups"], bug["target_milestone"]], [number, [group], OLD])
    error = dict(type="inaccessible", api_code=102)
    denied = dict(bugs=[], requests=[dict(requested=target, error=error)])
    exact(read("bug", "adjacency", target), denied)
    expected = dict(
        entered=[],
        left=[number],
        changed=[],
        departure_limit_reached=False,
        departures=[dict(id=number, outcome="inaccessible")],
    )
    exact(read("query", "compare", OLD, path, "--explain-left"), expected)


def visibility(session, reader, ids, original, restore):
    run, _, _ = session
    read, home, _ = reader
    target = ids["gateway-currency-with-no-minor-unit-is-c"]
    # The canonical scenario has three restricted payments reports before cleanup.
    hidden = {
        ids["gateway-gateway-credentials-are-written"],
        ids["gateway-partner-acquirer-drops-the-refer"],
        ids["ledger-payout-file-sends-partner-balance"],
    }
    visible = original.keys() - hidden
    path = home / OLD
    read("query", "save", OLD, *filters(OLD), "--limit", "3")
    times = capture(reader, OLD, path, visible)
    exact(times, {i: original[i] for i in visible})

    def observations():
        return receipts.observe(run, target), receipts.observe(read, target)

    member, ordinary = observations()
    exact(ordinary[1], member[1])
    for bug, _ in (member, ordinary):
        exact(
            [bug["groups"], bug["target_milestone"], bug["last_change_time"]],
            [[], OLD, times[target]],
        )
    config = home / "config.toml"
    saved = path.read_bytes(), config.read_bytes()
    stage = "query visibility"
    try:
        restrict(run, read, path, target)
        stage = ""
    except (Exception, KeyboardInterrupt):
        raise RuntimeError(stage) from None
    finally:
        try:
            restore()
            exact(observations(), (member, ordinary))
            exact(direct(read, OLD, visible), times)
            require((path.read_bytes(), config.read_bytes()) == saved, "changed reader files")
        except (Exception, KeyboardInterrupt):
            message = "query visibility and rollback" if stage else "query visibility rollback"
            raise RuntimeError(message) from None
    return "visibility"


def exercise(candidate, fixture, env, ids, restore):
    """Save both originals, isolate controlled writes and restore before the first grant."""
    from bzr_live.verify import canonical
    from payments import ANALYSIS, CLEANUP

    analysis = {ids[a] for a in canonical.PAYMENTS[ANALYSIS][0]}
    targets = sorted(ids[a] for a in canonical.PAYMENTS[CLEANUP][1])[:3]
    directory = fixture / "state/journal/canonical"

    def journal():
        return {p.name: p.read_bytes() for p in directory.iterdir()}

    print("query snapshots", file=sys.stderr)
    session = profile(candidate, fixture, env, baseline=None)
    run, home, _ = session
    for name in (OLD, NEW):
        run("query", "save", name, *filters(name), "--limit", "3")
    original = capture(session, OLD, home / OLD, analysis)
    first = (home / OLD).read_bytes()
    capture(session, NEW, home / NEW, set())
    require((home / OLD).read_bytes() == first, "changed baseline")
    token = fingerprint(home)
    incomplete(run, home)
    baseline = journal()

    def observe():
        return {n: collision.observe(run, n) for n in targets}

    observed = observe()

    def reset():
        restore()
        require(journal() == baseline, "changed journal")
        exact(observe(), observed)
        exact(direct(run, OLD, analysis), original)
        direct(run, NEW, set())
        require(fingerprint(home) == token, "changed baseline")

    stage = "query control"
    try:
        swap(session, targets, original, observed)
        stage = ""
    except (Exception, KeyboardInterrupt):
        raise RuntimeError(stage) from None
    finally:
        try:
            reset()
        except (Exception, KeyboardInterrupt):
            raise RuntimeError(f"{stage} and rollback" if stage else "query rollback") from None
    print("query visibility", file=sys.stderr)
    try:
        reader = profile(candidate, fixture, env, baseline=None, reader=True)
        return token, visibility(session, reader, ids, original, reset)
    except (KeyError, TypeError, ValueError, OSError):
        raise RuntimeError("query visibility") from None


def departure(run, number, saved, arrival):
    from payments import ROSA

    bug, history = receipts.observe(run, number)
    exact([bug["target_milestone"], bug["last_change_time"]], [NEW, arrival])
    changes = [row for row in history if collision.instant(row["when"]) > collision.instant(saved)]
    require(len(changes) == 1, "expected a single move")
    row = changes[0]
    exact(
        [row["field"], row["old_value"], row["new_value"], row["who"], row["when"]],
        ["target_milestone", OLD, NEW, ROSA, arrival],
    )
    edit = dict(field_name="target_milestone", removed=OLD, added=NEW, attachment_id=None)
    record = dict(who=ROSA, when=arrival, changes=[edit])
    current = {
        k: bug[k] for k in ("product", "status", "resolution", "version", "target_milestone")
    }
    if current["resolution"] == "":
        current["resolution"] = None
    return dict(id=number, outcome="visible", current=current, history=dict(recorded=[record]))


def compare(candidate, fixture, env, ids, scenario_and_digest):
    """Require the exact declared changes, including repeats collapsed to one row."""
    from bzr_live.scenario import Reference
    from bzr_live.verify import canonical
    from bzr_live.verify.runner import split_at
    from payments import ANALYSIS, CLEANUP

    scenario, token = scenario_and_digest
    run, home, _ = profile(candidate, fixture, env, baseline=token)
    later = split_at(scenario, ANALYSIS)[1]
    touched = {
        ref.name for event in later if isinstance(ref := event.payload.get("bug"), Reference)
    }

    def compare_saved(name, aliases):
        path = home / name
        before = {
            row["id"]: row["last_change_time"]
            for row in collision.decode(path.read_bytes())["bugs"]
        }
        after = direct(run, name, {ids[a] for a in aliases})
        expected = differences(before, after, {ids[a] for a in touched & aliases})
        exact(run("query", "compare", name, path), expected)
        return before, after, expected

    kept, moved = canonical.PAYMENTS[CLEANUP]
    before, _, expected = compare_saved(OLD, kept)
    _, arrivals, _ = compare_saved(NEW, moved)
    print("query history", file=sys.stderr)
    require(len(arrivals) == 10 and expected["left"] == sorted(arrivals), "wrong departures")
    rows = [departure(run, n, before[n], arrivals[n]) for n in expected["left"]]
    explained = run("query", "compare", OLD, home / OLD, "--explain-left")
    exact(explained, dict(expected, departures=rows, departure_limit_reached=False))
    require(fingerprint(home) == token, "changed baseline")
    return "comparisons history"

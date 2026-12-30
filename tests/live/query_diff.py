"""Check complete saved queries across one canonical cleanup and a private swap."""

import hashlib
import json
import subprocess
import sys

import collision
from live_test import require
from receipts import NEW, OLD, exact

COMMENT = "Rechecked the payment after the milestone swap."


def profile(candidate, fixture, env, *, baseline):
    from payments import ROSA

    binary, _, _ = candidate
    home = fixture.parent / "queries"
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
        collision.lookup_success(reply, result.stderr)
        require(reply.get("meta", {}).get("truncated", False) is False, "partial reply")
        return reply["data"]

    if baseline is None:
        home.mkdir(mode=0o700)
        run(
            "config",
            "set-server",
            "rosa",
            "--url",
            server,
            "--api-key-env",
            "ROSA_KEY",
            "--email",
            ROSA,
        )
    else:
        require(fingerprint(home) == baseline, "changed baseline")
    identity = run("whoami")
    require(identity["name"] == ROSA and identity["auth_mode"] == "api_key", "wrong actor")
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
    stage = "query control"
    try:
        swap(session, targets, original, observed)
        stage = ""
    except (Exception, KeyboardInterrupt):
        raise RuntimeError(stage) from None
    finally:
        try:
            restore()
            require(journal() == baseline, "changed journal")
            exact(observe(), observed)
            exact(direct(run, OLD, analysis), original)
            direct(run, NEW, set())
            require(fingerprint(home) == token, "changed baseline")
        except (Exception, KeyboardInterrupt):
            raise RuntimeError(f"{stage} and rollback" if stage else "query rollback") from None
    return token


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
    for name, aliases in zip((OLD, NEW), canonical.PAYMENTS[CLEANUP]):
        path = home / name
        before = {
            row["id"]: row["last_change_time"]
            for row in collision.decode(path.read_bytes())["bugs"]
        }
        after = direct(run, name, {ids[a] for a in aliases})
        expected = differences(before, after, {ids[a] for a in touched & aliases})
        exact(run("query", "compare", name, path), expected)
    require(fingerprint(home) == token, "changed baseline")
    return "comparisons"

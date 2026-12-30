"""Reconcile one mixed payments batch before rolling the analysis boundary back."""

import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory

import collision
import live_test as live
from live_test import require

EVENT = "release-blocker-analysis-closed"
OLD, NEW = "pay-m-4-0", "pay-m-4-1"

# Project the pinned Apache combined log inside the container. Paths and
# authentication parameters must stay there even when a request is unexpected.
PROJECT = r"""
BEGIN { split(ids, targets, ",") }
$6 ~ /^"(POST|PATCH|DELETE)$/ { print "other" }
$6 == "\"PUT" {
    split($7, parts, /[?]/)
    position = 0
    for (i in targets)
        if (parts[1] == "/rest/bug/" targets[i]) position = i
    status = "unknown"
    if ($9 == 200) status = "ok"
    if ($9 ~ /^4[0-9][0-9]$/ && $9 != 408 && $9 != 429) status = "client-error"
    print position, status
}
"""


def writes(fixture, env, targets):
    from bzr_live.demo import compose_project_name

    return live.run(
        "docker",
        "compose",
        "--project-name",
        compose_project_name(str(fixture)),
        "exec",
        "-T",
        "bugzilla",
        "awk",
        "-v",
        "ids=" + ",".join(map(str, targets)),
        PROJECT,
        "/var/log/apache2/access.log",
        cwd=fixture,
        env=env,
    ).splitlines()


def exact(actual, expected):
    # Python considers True, 1 and 1.0 equal. The JSON contracts distinguish them.
    require(
        json.dumps(actual, sort_keys=True) == json.dumps(expected, sort_keys=True),
        "different records",
    )


def observe(read, number):
    bug = read("bug", "view", str(number))
    exact(bug["id"], number)
    require(bug["product"] == "payments", "wrong product")
    history = read("bug", "history", str(number))
    require(isinstance(history, list), "missing history")
    return bug, sorted(history, key=lambda row: json.dumps(row, sort_keys=True))


def confirmed(before, after):
    from payments import ROSA

    bug, history = after
    stamp = bug["last_change_time"]
    require(bug["target_milestone"] == NEW, "wrong move")
    require(collision.instant(stamp) > collision.instant(before[0]["last_change_time"]), "old time")
    row = collision.addition(before[1], history)
    require(row["field"] == "target_milestone" and row["who"] == ROSA, "wrong history")
    require(collision.instant(row["when"]) == collision.instant(stamp), "wrong time")
    require(row["old_value"] == OLD and row["new_value"] == NEW, "wrong values")
    changes = {"target_milestone": dict(removed=OLD, added=NEW)}
    receipt = dict(last_change_time=stamp, changes=changes)
    return dict(id=bug["id"], outcome="confirmed", receipt=receipt)


def reconcile(result, path, server, before, after):
    targets = list(before)
    peer = targets[-1]
    exact(after[peer], before[peer])
    expected = [confirmed(before[n], after[n]) for n in targets[:-1]]
    expected.append(dict(id=peer, outcome="failed", receipt=None))
    (failure,) = result["failed"]
    message = failure["error"]
    require(isinstance(message, str), "missing error string")
    refusal = dict(id=peer, error_type="api", exit_code=4, error=message)
    batch = dict(resource="bug", action="updated", succeeded=targets[:-1], failed=[refusal])
    exact(result, dict(batch, updates=expected))
    check_file(path, server, targets, expected)


def check_file(path, server, targets, expected):
    data = path.read_bytes()
    require(data.endswith(b"\n"), "incomplete receipt")
    header, *records = [collision.decode(line) for line in data[:-1].split(b"\n")]
    exact(header, dict(version=1, server=server, ids=targets))
    exact(records, expected)


def exercise(candidate, fixture, env, ids, restore):
    """Require ordered server traffic, matching records and a clean restored baseline."""
    from bzr_live.verify import canonical
    from payments import CLEANUP

    state = fixture / "state"
    targets = [ids[name] for name in sorted(canonical.PAYMENTS[CLEANUP][1])[:3]]
    require(
        len(set(targets)) == 3 and all(type(n) is int and n > 0 for n in targets), "wrong targets"
    )
    read = collision.actor(candidate, state, env, "rosa-marin")

    def snapshot():
        return {n: observe(read, n) for n in targets}

    def journal():
        return {p.name: p.read_bytes() for p in (state / "journal/canonical").iterdir()}

    original = journal()
    before = snapshot()
    require(all(bug["target_milestone"] == OLD for bug, _ in before.values()), "wrong milestone")
    requests = writes(fixture, env, targets)
    batch = [dict(id=n, target_milestone=m) for n, m in zip(targets, (NEW, NEW, "pay-invalid"))]
    stage = "receipts preview"
    try:
        with TemporaryDirectory() as private:
            path = Path(private) / "results.jsonl"
            args = ("bug", "update", "--from-json", "-", "--receipt-file", path)
            require(not live.CANCELLED, "cancelled")
            preview = read(*args, "--dry-run", batch=batch)
            exact(preview, dict(resource="bug", action="dry-run", ids=targets, changes=batch))
            require(not os.path.lexists(path), "preview receipt")
            exact(snapshot(), before)
            exact(writes(fixture, env, targets), requests)
            stage = "receipts batch"
            require(not live.CANCELLED, "cancelled")
            result = read(*args, code=11, batch=batch)
            after = snapshot()
            stage = "receipts requests"
            *prior, last = writes(fixture, env, targets)
            exact(prior, [*requests, "1 ok", "2 ok"])
            # The pinned 5.2 server can return a Bugzilla fault over HTTP 200.
            require(last in ("3 ok", "3 client-error"), "unexpected response")
            stage = "receipts evidence"
            reconcile(result, path, f"http://127.0.0.1:{env['BZ_PORT']}", before, after)
        stage = ""
    except (Exception, KeyboardInterrupt):
        raise RuntimeError(stage) from None
    finally:
        try:
            restore()
            require(journal() == original, "journal changed")
            exact(snapshot(), before)
        except (Exception, KeyboardInterrupt):
            raise RuntimeError(f"{stage} and rollback" if stage else "receipts rollback") from None

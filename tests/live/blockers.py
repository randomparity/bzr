"""Check the selected binary's blocker reports against the two live scenarios."""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

import collision
from live_test import require
from receipts import exact

LINKED = "link-2-warehouse-priority-orders-wait-behind-st"
FIXED = "resolve-inventory-overselling-during-flash-sales"
CHAIN = (
    "shipping-carrier-outage-blocks-order-con",
    "warehouse-priority-orders-wait-behind-st",
    "cart-cart-page-times-out-with-more-than",
    "inventory-overselling-during-flash-sales",
)
SUMMARIES = (
    "Priority orders wait behind standard orders",
    "Cart page times out with more than a hundred lines",
    "Overselling during flash sales",
)


def check(data, path, summaries, issue=None):
    rows = []
    for depth, summary in enumerate(summaries, 1):
        children = True if depth < len(summaries) else (None if issue else False)
        rows.append(
            dict(
                id=path[depth],
                path=path[: depth + 1],
                summary=summary,
                status="CONFIRMED",
                has_open_blockers=children,
            )
        )
    issues = []
    if issue:
        kind, detail = issue
        issues.append(dict(kind=kind, detail=detail, path=path))
    exact(data, dict(root=path[0], complete=not issues, blockers=rows, issues=issues))


def payload(raw):
    reply = collision.decode(raw)
    require(reply.keys() == {"data", "schema_version"}, "unexpected envelope")
    require(isinstance(reply["schema_version"], str), "missing version")
    return reply["data"]


def unproven(binary, key, root):
    require(key, "missing actor")
    with tempfile.TemporaryDirectory() as home:
        url = f"http://127.0.0.1:{int(os.environ['BZ_PORT'])}/"
        env = dict(HOME=home, PATH=os.environ["PATH"], READER_KEY=key, TMPDIR=home)
        command = [binary, "--config", Path(home) / "config.toml", "--json", "--no-input"]
        subprocess.run(
            [
                *command,
                "config",
                "set-server",
                "reader",
                "--url",
                url,
                "--api-key-env",
                "READER_KEY",
                "--auth-method",
                "query_param",
            ],
            env=env,
            capture_output=True,
            check=True,
        )
        result = subprocess.run(
            [*command, "--server", "reader", "--api", "rest", "bug", "blockers", str(root)],
            env=env,
            capture_output=True,
            check=True,
        )
        return payload(result.stdout)


def visibility(context, roles, ids, binary):
    member, other = [context.client(role) for role in roles]
    root, hidden, clear = [ids["bug:" + name] for name in ("root", "blocker", "clear")]
    path = [root, hidden]

    def report(client, number):
        return payload(client.read_bytes(["bug", "blockers", str(number)]))

    check(report(member, root), path, ["Inspect failed upload logs"])
    check(report(other, root), path, [], ("inaccessible", "Bugzilla 102"))
    data = unproven(binary, context.actor_key(roles[1]), root)
    check(data, path, [], ("undetermined", "Bugzilla 102, credential proof failed (auth)"))
    check(report(other, clear), [clear], [])
    print("checked blocker visibility")


def traversal(read, ids, resume):
    path = [ids[name] for name in CHAIN]

    def report(depth):
        return read("bug", "blockers", str(path[0]), "--depth", str(depth))

    print("open blockers", file=sys.stderr)
    resume(LINKED)
    check(report(2), path, SUMMARIES[:2], ("depth_limit", "Stopped at 2 hops"))
    check(report(3), path, SUMMARIES)
    print("resolved blocker", file=sys.stderr)
    resume(FIXED)
    leaf = read("bug", "view", str(path[-1]))
    exact([leaf["id"], leaf["resolution"]], [path[-1], "FIXED"])
    check(report(3), path, SUMMARIES[:2])
    print("checked blocker traversal")

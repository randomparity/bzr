"""Verify real inverses and stale refusal before restoring active triage."""

import time
from pathlib import Path
from tempfile import TemporaryDirectory

import collision
import live_test as live
from live_test import require
from receipts import check_file, exact

TRIAGER = "devon-pryce@harborline.test"
NOTICE = "History and comments remain. Sent mail cannot be recalled. Updates may send new mail."
SAFE = ["op_sys", "platform", "priority", "severity", "summary", "url", "whiteboard"]
SKIPPED = {"alias": "no verified independent inverse"}


def prepare(read, targets):
    originals = {}
    for number, choices in zip(
        targets, (("Normal", "normal", "PC", "Linux"), ("Low", "minor", "Macintosh", "Windows"))
    ):
        priority, severity, platform, system = choices
        fields = dict(
            summary=f"Before, {number}",
            whiteboard=f"Triage, {number}",
            url=f"https://example.com/{number}",
            priority=priority,
            severity=severity,
            platform=platform,
        )
        args = [part for key, value in fields.items() for part in ("--" + key, value)]
        require(not live.CANCELLED, "cancelled")
        read("bug", "update", str(number), *args, "--field", "op_sys=" + system)
        originals[number] = dict(fields, op_sys=system)
    return originals


def activity(history):
    # ADR 0274: the inferred comment link can change within the same second.
    return [
        (row["who"], row["when"], row["field"], row["old_value"], row["new_value"])
        for row in history
    ]


def verify_changes(before, after, expected):
    old, history, _ = before
    bug, current, _ = after
    stamp = bug["last_change_time"]
    require(collision.instant(stamp) >= collision.instant(old["last_change_time"]), "old time")
    exact({k: bug[k] for k in expected}, expected)
    changes = {}
    additions = []
    for key, new in expected.items():
        previous = old[key]
        if key == "alias":
            (previous,) = previous
            (new,) = new
        require(isinstance(previous, str) and previous != new, "unchanged field")
        changes[key] = dict(removed=previous, added=new)
        additions.append((TRIAGER, stamp, key, previous, new))
    exact(sorted(activity(current)), sorted(activity(history) + additions))
    return dict(last_change_time=stamp, changes=changes)


def forward(read, snapshot, before, path, server, *, full):
    batch = []
    for n in before:
        item = dict(id=n, summary=f"Revised, {n}")
        if full:
            item.update(
                whiteboard="Ready, verified",
                url="https://example.com/ready",
                priority="High",
                severity="major",
                platform="All",
                alias=f"kept-{n}",
                comment=f"Retain this triage note for {n}",
            )
        batch.append(item)
    overlay = ("--field", "op_sys=All") if full else ()
    require(not live.CANCELLED, "cancelled")
    result = read(
        "bug", "update", "--from-json", "-", "--receipt-file", path, *overlay, batch=batch
    )
    after = snapshot()
    records = []
    for item in batch:
        n = item.pop("id")
        if full:
            item.update(op_sys="All", alias=[item["alias"]])
            comment = item.pop("comment")
            note = collision.addition(before[n][2], after[n][2])
            exact(note["bug_id"], n)
            require(note["creator"] == TRIAGER and note["text"] == comment, "wrong comment")
            require(
                note["is_private"] is False and type(note["id"]) is int and note["id"] > 0,
                "invalid comment",
            )
            require(all(c["id"] != note["id"] for c in before[n][2]), "repeated comment")
            exact(note["creation_time"], after[n][0]["last_change_time"])
        else:
            exact(after[n][2], before[n][2])
        receipt = verify_changes(before[n], after[n], item)
        records.append(dict(id=n, outcome="confirmed", receipt=receipt))
    targets = list(before)
    exact(
        result,
        dict(resource="bug", action="updated", succeeded=targets, failed=[], updates=records),
    )
    check_file(path, server, targets, records)
    return after


def round_trip(read, snapshot, before, path, server):
    written = forward(read, snapshot, before, path, server, full=True)
    require(not live.CANCELLED, "cancelled")
    result = read("bug", "undo", path)
    rows = [dict(id=n, status="confirmed", fields=SAFE, skipped=SKIPPED) for n in before]
    exact(result, dict(dry_run=False, notice=NOTICE, rows=rows))
    restored = snapshot()
    for n in before:
        verify_changes(written[n], restored[n], {key: before[n][0][key] for key in SAFE})
        exact(restored[n][0]["alias"], written[n][0]["alias"])
        exact(restored[n][2], written[n][2])
    return restored


def refusal(result, peer, cart, evidence):
    message = result["rows"][1]["failure"]["error"]
    require(isinstance(message, str) and message, "missing collision")
    failure = dict(id=cart, error_type="collision", exit_code=14, error=message, evidence=evidence)
    rows = [
        dict(id=peer, status="unattempted", fields=["summary"], skipped={}),
        dict(
            id=cart,
            status="refused",
            fields=[],
            skipped={"summary": "preflight failed"},
            failure=failure,
        ),
    ]
    exact(result, dict(dry_run=False, notice=NOTICE, rows=rows))


def exercise(candidate, fixture, env, ids, restore):
    """Check two receipts under a single rollback of the verified project."""
    from bzr_live.verify import canonical

    targets = [ids[canonical.REPORT], ids[canonical.CART]]
    require(
        len(set(targets)) == 2 and all(type(n) is int and n > 0 for n in targets), "wrong targets"
    )
    peer, cart = targets
    state = fixture / "state"
    server = f"http://127.0.0.1:{env['BZ_PORT']}"
    read = collision.actor(candidate, state, env, "devon-pryce")
    edit = collision.actor(candidate, state, env, "priya-raman")

    def snapshot():
        return {n: collision.observe(read, n) for n in targets}

    def journal():
        return {p.name: p.read_bytes() for p in (state / "journal/canonical").iterdir()}

    original = journal()
    baseline = snapshot()
    stage = "undo setup"
    try:
        with TemporaryDirectory() as private:
            originals = prepare(read, targets)
            before = snapshot()
            for n in targets:
                exact({k: before[n][0][k] for k in SAFE}, originals[n])
            stage = "undo round trip"
            restored = round_trip(read, snapshot, before, Path(private) / "full.jsonl", server)
            stage = "undo stale setup"
            path = Path(private) / "stale.jsonl"
            written = forward(read, snapshot, restored, path, server, full=False)
            time.sleep(1.1)
            require(not live.CANCELLED, "cancelled")
            edit(
                "bug",
                "update",
                str(cart),
                "--summary",
                collision.SUMMARY,
                "--comment",
                collision.COMMENT,
            )
            changed = snapshot()
            exact(changed[peer], written[peer])
            evidence = collision.evidence(cart, written[cart], changed[cart])
            stage = "undo stale refusal"
            require(not live.CANCELLED, "cancelled")
            refusal(read("bug", "undo", path, code=11), peer, cart, evidence)
            exact(snapshot(), changed)
        stage = ""
    except (Exception, KeyboardInterrupt):
        raise RuntimeError(stage) from None
    finally:
        try:
            restore()
            require(journal() == original, "journal changed")
            exact(snapshot(), baseline)
        except (Exception, KeyboardInterrupt):
            raise RuntimeError(f"{stage} and rollback" if stage else "undo rollback") from None

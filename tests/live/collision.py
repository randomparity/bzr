"""Check both guarded writes on one private active-triage boundary."""

import json
import subprocess
import time
from datetime import datetime

import live_test as live
from live_test import require

EVENT = "active-triage-closed"
DEV = "priya-raman@harborline.test"
SUMMARY = "Guest cart drops quantities after sign-in"
COMMENT = "Reproduced while merging a guest cart."


def decode(raw):
    def unique(pairs):
        value = dict(pairs)
        require(len(value) == len(pairs), "duplicate member")
        return value

    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique)


def unsupported_lookup(result, option):
    methods = (
        ("Bug.possible_duplicates", "Bug.get") if option == "--id" else ("Bug.possible_duplicates",)
    )
    try:
        reply = decode(result.stderr.splitlines()[-1])
        error = reply["error"]
        valid = (
            not result.stdout
            and "data" not in reply
            and error["type"] == "unsupported_server_capability"
            and type(error["exit_code"]) is int
            and error["exit_code"] == 15
            and error["capability_status"] == "absent"
            and error["capability"] in methods
        )
    except (KeyError, IndexError, TypeError, ValueError, RuntimeError):
        valid = False
    raise RuntimeError("duplicates unsupported" if valid else "invalid duplicate error")


def lookup_success(reply, stderr):
    require("error" not in reply, "invalid duplicate error")
    # Ordinary diagnostics can precede the final compact JSON error.
    last = stderr.rstrip().rpartition(b"\n")[2].lstrip()
    if last.startswith(b"{"):
        require("error" not in decode(last), "invalid duplicate error")


def actor(candidate, state, env, login):
    from bzr_live.provision import KeyStore

    binary, _, checksum = candidate
    email = login + "@harborline.test"
    key = KeyStore(state).actor_key(login)
    if not key:
        raise RuntimeError("missing actor")
    url = f"http://127.0.0.1:{int(env['BZ_PORT'])}/"
    command = [
        binary,
        "--json",
        "--yes",
        "--no-input",
        "--server-url",
        url,
        "--server-api-key-env",
        "ACTOR_KEY",
        "--server-email",
        email,
    ]

    def run(*args, code=0, batch=None):
        require(live.digest(binary) == checksum, "candidate changed")
        result = subprocess.run(
            [*command, *args],
            env=dict(env, ACTOR_KEY=key),
            capture_output=True,
            input=json.dumps(batch).encode() if batch else None,
        )
        require(live.digest(binary) == checksum, "candidate changed")
        lookup = args[:2] == ("bug", "possible-duplicates")
        if lookup and result.returncode == 15:
            unsupported_lookup(result, args[2])
        require(result.returncode == code, "wrong exit")
        if code == 14:
            # HTTP tracing can precede the compact error (tests/functional/lib.sh).
            return json.loads(result.stderr.splitlines()[-1])["error"]
        reply = decode(result.stdout)
        if lookup:
            lookup_success(reply, result.stderr)
        if code == 11 and ("--receipt-file" in args or args[:2] == ("bug", "undo")):
            error = decode(result.stderr.splitlines()[-1])["error"]
            require(
                error["type"] == "batch_partial_failure" and error["exit_code"] == 11,
                "wrong batch error",
            )
            counts = (
                {"succeeded": 0, "failed": 1}
                if args[:2] == ("bug", "undo")
                else {name: len(reply["data"][name]) for name in ("succeeded", "failed")}
            )
            for name, expected in counts.items():
                require(
                    type(error[name]) is int and error[name] == expected,
                    "wrong batch counts",
                )
        require(reply.get("meta", {}).get("truncated", False) is False, "partial result")
        return reply["data"]

    identity = run("whoami")
    require(identity["name"] == email and identity["auth_mode"] == "api_key", "wrong actor")
    return run


def observe(read, number):
    bug = read("bug", "view", str(number))
    require(type(bug["id"]) is int and bug["id"] == number, "wrong view")
    history = read("bug", "history", str(number))
    comments = read("comment", "list", str(number))
    require(isinstance(history, list) and isinstance(comments, list), "missing rows")
    return bug, sorted(history, key=lambda row: json.dumps(row, sort_keys=True)), comments


def addition(before, after):
    remaining = after.copy()
    for row in before:
        remaining.remove(row)
    (added,) = remaining
    return added


def instant(stamp):
    value = datetime.fromisoformat(stamp.replace("Z", "+00:00"))
    require(value.tzinfo is not None, "missing time zone")
    return value


def evidence(number, before, after):
    bug, history, comments = after
    old = before[0]
    stamp = instant(old["last_change_time"])
    require(bug["summary"] == SUMMARY != old["summary"], "wrong summary")
    require(instant(bug["last_change_time"]) > stamp, "time did not advance")
    change = addition(before[1], history)
    require(change["who"] == DEV and change["field"] == "summary", "wrong history")
    require(
        change["old_value"] == old["summary"] and change["new_value"] == SUMMARY, "wrong values"
    )
    note = addition(before[2], comments)
    require(note["bug_id"] == number and note["creator"] == DEV, "wrong comment author")
    require(note["is_private"] is False and note["text"] == COMMENT, "wrong comment")
    require(type(note["id"]) is int and note["id"] > 0, "invalid comment ID")
    require(all(row["id"] != note["id"] for row in before[2]), "repeated comment ID")
    require(
        instant(change["when"]) > stamp and instant(note["creation_time"]) > stamp, "old activity"
    )
    field = dict(
        who=DEV, when=change["when"], field="summary", removed=old["summary"], added=SUMMARY
    )
    comment = dict(who=DEV, when=note["creation_time"], id=note["id"])
    return {
        "fields": {"status": "available", "entries": [field]},
        "comments": {"status": "available", "entries": [comment]},
    }


def single(read, cart, stamp, actual, expected):
    error = read(
        "bug",
        "update",
        str(cart),
        "--summary",
        "Stale triage",
        "--expect-unchanged-since",
        stamp,
        code=14,
    )
    require(error["type"] == "collision" and error["bug_id"] == cart, "wrong single")
    require(
        error["if_match_token"] == stamp and error["last_change_time"] == actual, "wrong tokens"
    )
    require(error["evidence"] == expected, "wrong single evidence")


def batch(read, bugs, expected):
    items = [
        dict(id=bug["id"], summary="Stale triage", expect_unchanged_since=bug["last_change_time"])
        for bug in bugs
    ]
    require(items[0]["summary"] != bugs[0]["summary"], "unchanged peer proposal")
    result = read("bug", "update", "--from-json", "-", code=11, batch=items)
    require(result["succeeded"] == [] and "updates" not in result, "attempted batch")
    (row,) = result["failed"]
    require(
        row["id"] == bugs[1]["id"] and row["error_type"] == "collision" and row["exit_code"] == 14,
        "wrong batch",
    )
    require(row["evidence"] == expected, "wrong batch evidence")


def exercise(candidate, fixture, env, ids, restore):
    """Reject both stale writes, then return to the original journal and observations."""
    from bzr_live.verify import canonical

    state = fixture / "state"
    cart, report = ids[canonical.CART], ids[canonical.REPORT]

    def journal():
        return {p.name: p.read_bytes() for p in (state / "journal/canonical").iterdir()}

    def snapshot():
        return observe(read, cart), observe(read, report)

    read = actor(candidate, state, env, "devon-pryce")
    edit = actor(candidate, state, env, "priya-raman")
    original = journal()
    before, peer = snapshot()
    bug = before[0]
    require(bug["assigned_to"] == DEV and bug["status"] == "IN_PROGRESS", "wrong assignment")
    stage = "collision edit"
    try:
        time.sleep(1.1)
        require(not live.CANCELLED, "cancelled")
        edit("bug", "update", str(cart), "--summary", SUMMARY, "--comment", COMMENT)
        changed = observe(read, cart)
        expected = evidence(cart, before, changed)
        stage = "collision single"
        single(read, cart, bug["last_change_time"], changed[0]["last_change_time"], expected)
        require(snapshot() == (changed, peer), "single wrote")
        stage = "collision batch"
        batch(read, (peer[0], bug), expected)
        require(snapshot() == (changed, peer), "batch wrote")
        stage = ""
    except (Exception, KeyboardInterrupt):
        raise RuntimeError(stage) from None
    finally:
        try:
            restore()
            require(journal() == original and snapshot() == (before, peer), "restore mismatch")
        except (Exception, KeyboardInterrupt):
            raise RuntimeError(f"{stage} and rollback" if stage else "collision rollback") from None

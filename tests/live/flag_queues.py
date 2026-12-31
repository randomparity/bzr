"""Check open requests and two independent transitions on a private triage fixture."""

import os
import re
import sys
import unittest
from pathlib import Path

import blockers
from collision import decode, instant
from live_test import require, run
from release_checks import check_writes
from triage import BOUNDARY as EVENT, DIGEST

MEMBER = "member@example.test"
NONMEMBER = "nonmember@example.test"
SIGNOFF = ("signoff", "?", "operator@example.test", "observer@example.test")
FEEDBACK = ("feedback", "?", NONMEMBER, MEMBER)
UTC = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")


def requests(client, direction):
    args = ["bug", "requests"]
    if direction != "incoming":
        args += ["--direction", direction]
    reply = decode(client.read_bytes(args))
    require("error" not in reply and isinstance(reply["schema_version"], str), "bad envelope")
    require(reply.get("meta", {}).get("truncated", False) is False, "partial queue")
    rows = reply["data"]
    require(isinstance(rows, list), "missing rows")
    for row in rows:
        require(
            type(row["bug_id"]) is int and type(row["attachment_id"]) in (int, type(None)),
            "invalid target",
        )
    return rows


def queues(clients, root, notes, pending, dates):
    for client, other, incoming, outgoing in (
        (clients[0], NONMEMBER, "feedback", "review"),
        (clients[1], MEMBER, "review", "feedback"),
    ):
        expected = []
        for direction, name in (("incoming", incoming), ("outgoing", outgoing)):
            rows = requests(client, direction)
            if name == "review" and not pending:
                require(rows == [], "unexpected pending review")
                continue
            require(len(rows) == 1, "wrong queue length")
            stamp = rows[0]["modification_date"]
            require(UTC.fullmatch(stamp), "invalid UTC date")
            require(dates.setdefault(name, stamp) == stamp, "changed modification date")
            row = dict(
                flag=name,
                direction=direction,
                other_party=other,
                bug_id=root,
                attachment_id=notes if name == "feedback" else None,
                modification_date=stamp,
            )
            require(rows == [row], "wrong request")
            expected.append(row)
        require(instant(dates["review"]) < instant(dates["feedback"]), "wrong request ages")
        expected.sort(key=lambda row: row["modification_date"])
        require(requests(client, "both") == expected, "wrong combined queue")


def observe(reader, root, notes, transition):
    bug = reader.bug(root, ["id", "flags"])
    require(type(bug["id"]) is int and bug["id"] == root, "wrong bug")
    flags = [(f["name"], f["status"], f["setter"], f.get("requestee")) for f in bug["flags"]]
    expected: list[tuple[str, str, str, str | None]] = [SIGNOFF]
    if transition == "?":
        expected.append(("review", "?", MEMBER, NONMEMBER))
    elif transition == "+":
        expected.append(("review", "+", NONMEMBER, None))
    require(sorted(flags) == sorted(expected), "wrong bug flags")
    (attachment,) = reader.attachments(root)
    require(attachment["is_private"] is False, "private notes")
    require(isinstance(attachment["flags"], list), "invalid attachment flags")
    target = attachment["id"], attachment["bug_id"]
    require(target == (notes, root) and all(type(i) is int for i in target), "wrong target")
    return [(f["name"], f["status"], f["setter"], f["requestee"]) for f in attachment["flags"]]


def exercise(candidate, fixture, env, ids, restore):
    """Start both trials from the saved review, signoff and unflagged attachment."""
    from tests.triage_live import KeyStore, Reference, ReplayContext, ServerReader, TriageLive
    from bzr_live.scenario import load_scenario

    state = fixture / "state"
    case = TriageLive()
    root, notes = ids["bug:root"], ids["attachment:notes"]
    url = "http://127.0.0.1:" + env["BZ_PORT"] + "/"
    roles = [Reference("actor", role) for role in ("member", "nonmember")]

    def journal():
        return {p.name: p.read_bytes() for p in (state / "journal/triage").iterdir()}

    def baseline():
        context = ReplayContext(
            load_scenario("scenarios/triage"),
            KeyStore(state),
            bzr_path=env["BZR_LIVE_BZR"],
            base_url=url,
            workspace=state,
        )
        case.check_readers(context, ids)
        reader = ServerReader(context, roles[0])
        require(observe(reader, root, notes, "?") == [], "baseline flags")
        return context, reader

    original = journal()
    require(original, "missing journal")
    context, reader = baseline()
    try:
        blockers.visibility(context, roles, ids, candidate[0])
    except (Exception, KeyboardInterrupt):
        raise RuntimeError("blocker visibility") from None
    dates = {}
    for action, label in (("+", "grant"), ("X", "clear")):
        clients = [context.client(role) for role in roles]
        dates.pop("feedback", None)
        phase = "attachment"
        try:
            case.check_attachment(context, ids)
            for transition in ("?", action):
                if transition != "?":
                    phase = label
                    clients[1].write(["bug", "update", "--flag=review" + action], [str(root)])
                require(observe(reader, root, notes, transition) == [FEEDBACK], "feedback lost")
                phase = "pending queues" if transition == "?" else label + " queues"
                queues(clients, root, notes, transition == "?", dates)
            phase = ""
        except (Exception, KeyboardInterrupt):
            raise RuntimeError(phase) from None
        finally:
            try:
                restore()
                require(journal() == original, "wrong journal")
                context, reader = baseline()
            except (Exception, KeyboardInterrupt):
                raise RuntimeError(phase + " and rollback" if phase else "rollback") from None


class FlagQueues(unittest.TestCase):
    def test_queues(self):
        from tests.triage_live import JournalStore, load_scenario, provision, replay, resolve_ids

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
